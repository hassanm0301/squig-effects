// SPDX-License-Identifier: GPL-3.0-or-later
//! Reading the files in which EasyEffects saves its state (KDE's configuration format).
//!
//! They hold only values that differ from the default.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Rc {
    groups: BTreeMap<String, BTreeMap<String, String>>,
}

impl Rc {
    /// Reads a file. A missing one has no values.
    pub fn read(path: &Path) -> io::Result<Self> {
        match fs::read(path) {
            Ok(bytes) => Ok(Self::parse(&String::from_utf8_lossy(&bytes))),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    fn parse(text: &str) -> Self {
        let mut groups: BTreeMap<String, BTreeMap<_, _>> = BTreeMap::new();
        let mut group = String::new();
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') && line.ends_with(']') {
                group = line.to_owned();
            } else if let Some((key, value)) =
                line.split_once('=').filter(|_| !line.starts_with('#'))
            {
                // A key can carry a flag, as in `name[$e]`.
                let key = key.split('[').next().unwrap_or_default().trim_end();
                groups
                    .entry(group.clone())
                    .or_default()
                    .insert(key.to_owned(), unescape(value.trim_start()));
            }
        }
        Self { groups }
    }

    pub fn group(&self, name: &str) -> BTreeMap<String, String> {
        self.groups.get(name).cloned().unwrap_or_default()
    }

    pub fn text(&self, group: &str, key: &str) -> &str {
        self.groups
            .get(group)
            .and_then(|g| g.get(key))
            .map_or("", String::as_str)
    }

    pub fn list(&self, group: &str, key: &str) -> Vec<String> {
        split_list(self.text(group, key))
    }
}

/// Undoes the escapes that the file format uses. `\,` belongs to lists and is kept.
fn unescape(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    let mut bytes = Vec::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            flush(&mut bytes, &mut result);
            result.push(c);
            continue;
        }
        let next = chars.next();
        if next == Some('x') {
            let mut code = chars.clone();
            let digits: String = code.by_ref().take(2).collect();
            if let Ok(byte) = u8::from_str_radix(&digits, 16) {
                bytes.push(byte);
                chars = code;
                continue;
            }
        }
        flush(&mut bytes, &mut result);
        match next {
            Some('s') => result.push(' '),
            Some('t') => result.push('\t'),
            Some('n') => result.push('\n'),
            Some('r') => result.push('\r'),
            Some('\\') => result.push('\\'),
            Some(other) => result.extend(['\\', other]),
            None => result.push('\\'),
        }
    }
    flush(&mut bytes, &mut result);
    result
}

/// Bytes written as `\xNN` form UTF-8 text together.
fn flush(bytes: &mut Vec<u8>, result: &mut String) {
    if !bytes.is_empty() {
        result.push_str(&String::from_utf8_lossy(bytes));
        bytes.clear();
    }
}

fn split_list(value: &str) -> Vec<String> {
    if value.is_empty() {
        return Vec::new();
    }
    if value == "\\0" {
        return vec![String::new()];
    }
    let mut items = vec![String::new()];
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        let c = match c {
            ',' => {
                items.push(String::new());
                continue;
            }
            '\\' => chars.next(),
            c => Some(c),
        };
        if let Some(item) = items.last_mut() {
            item.extend(c);
        }
    }
    items
}

/// The parts of the saved state that describe the output chain.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SavedChain {
    /// As written, because it may name effects that this app does not know.
    pub chain: Vec<String>,
    pub blocklist: Vec<String>,
    pub preset: String,
}

impl SavedChain {
    pub fn read(db: &Path) -> io::Result<Self> {
        let rc = Rc::read(&db.join("easyeffectsrc"))?;
        Ok(Self {
            chain: rc.list("[StreamOutputs]", "plugins"),
            blocklist: rc.list("[StreamOutputs]", "blocklist"),
            preset: rc.text("[Presets]", "lastLoadedOutputPreset").to_owned(),
        })
    }
}

/// The output device that EasyEffects uses. Empty if it never saved one.
pub(crate) fn output_device(db: &Path) -> io::Result<String> {
    let rc = Rc::read(&db.join("easyeffectsrc"))?;
    Ok(rc.text("[StreamOutputs]", "outputDevice").to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn reads_groups_and_lists() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("easyeffectsrc"),
            "[Presets]\nlastLoadedOutputPreset=My\\sPreset \n\n[StreamOutputs][Sub]\nplugins=no\n\n\
             [StreamOutputs]\nblocklist=appx,app\\\\, with comma,back\\\\\\\\slash\nplugins=equalizer#0,limiter#1\n\
             outputDevice[$e]=alsa\n",
        )
        .unwrap();
        let saved = SavedChain::read(dir.path()).unwrap();
        assert_eq!(saved.preset, "My Preset");
        assert_eq!(saved.blocklist, ["appx", "app, with comma", "back\\slash"]);
        assert_eq!(saved.chain, ["equalizer#0", "limiter#1"]);
        assert_eq!(output_device(dir.path()).unwrap(), "alsa");
    }

    #[test]
    fn a_missing_file_has_nothing() {
        let saved = SavedChain::read(Path::new("/nonexistent")).unwrap();
        assert!(saved.chain.is_empty() && saved.blocklist.is_empty() && saved.preset.is_empty());
    }

    #[test]
    fn understands_escapes() {
        assert_eq!(unescape(r"a\\b\tc\sd"), "a\\b\tc d");
        assert_eq!(unescape(r"\xe6\xb0\xb4!"), "水!");
        assert_eq!(unescape(r"\x"), r"\x");
        assert_eq!(unescape("水\\"), "水\\");
        assert_eq!(split_list("\\0"), [""]);
        assert_eq!(split_list("a,,b"), ["a", "", "b"]);
    }

    proptest! {
        #[test]
        fn never_panics(text in "(\\PC|[\\\\,x=\\[\\]\n]){0,60}") {
            let _ = Rc::parse(&text).list("", "a");
            let _ = split_list(&unescape(&text));
        }
    }
}
