// SPDX-License-Identifier: GPL-3.0-or-later
//! A stand-in for EasyEffects that behaves like its socket. For tests.
#![allow(clippy::unwrap_used)]

use crate::paths::Paths;
use crate::plugin::{Channel, PluginId};
use crate::table::{self, Kind, Property};
use serde_json::Value;
use squig_library::folders::Folders;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard};

type Key = (PluginId, Option<Channel>);

pub struct Fake {
    inner: Arc<Mutex<Inner>>,
    paths: Paths,
}

pub struct Inner {
    paths: Paths,
    pub preset: String,
    pub bypassed: bool,
    pub window_open: bool,
    pub chain: Vec<PluginId>,
    pub blocklist: Vec<String>,
    values: BTreeMap<Key, BTreeMap<String, String>>,
    /// Stops after this many more commands, like a crash.
    pub quit_after: Option<usize>,
    /// Never takes over this setting, which stays 0.
    pub stubborn: Option<String>,
    /// Every command that changed something.
    pub log: Vec<String>,
}

impl Fake {
    pub fn start(folders: &Folders) -> Self {
        let paths = Paths::new(folders);
        for folder in [
            &folders.runtime,
            &paths.db,
            &paths.easyeffects.join("output"),
            &paths.easyeffects.join("autoload/output"),
        ] {
            fs::create_dir_all(folder).unwrap();
        }
        let inner = Arc::new(Mutex::new(Inner {
            paths: paths.clone(),
            preset: String::new(),
            bypassed: false,
            window_open: false,
            chain: Vec::new(),
            blocklist: Vec::new(),
            values: BTreeMap::new(),
            quit_after: None,
            stubborn: None,
            log: Vec::new(),
        }));
        let listener = UnixListener::bind(&paths.socket).unwrap();
        let shared = Arc::clone(&inner);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if serve(&stream.unwrap(), &shared).is_none() {
                    break;
                }
            }
        });
        Self { inner, paths }
    }

    pub fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap()
    }

    /// A program that prints a version, in place of the real one.
    pub fn program(&self, version: &str) -> PathBuf {
        let path = self.paths.socket.with_file_name("easyeffects");
        write_program(&path, &format!("easyeffects {version}"));
        path
    }

    /// Writes a preset and loads it.
    pub fn load(&self, name: &str, preset: &Value) {
        fs::write(self.paths.preset(name), preset.to_string()).unwrap();
        self.lock().load(name);
    }
}

/// Writes a program that prints a text.
pub(crate) fn write_program(path: &Path, answer: &str) {
    fs::write(path, format!("#!/bin/sh\necho '{answer}'\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    // A process that another test starts at this moment can hold the file open, and then it does not run.
    while Command::new(path)
        .output()
        .is_err_and(|error| error.kind() == ErrorKind::ExecutableFileBusy)
    {
        std::thread::yield_now();
    }
}

/// Answers one client. `None` if the program has stopped.
fn serve(stream: &UnixStream, inner: &Mutex<Inner>) -> Option<()> {
    let mut lines = BufReader::new(stream);
    let mut output = stream;
    loop {
        let mut line = String::new();
        if lines.read_line(&mut line).unwrap_or(0) == 0 {
            return Some(());
        }
        let mut inner = inner.lock().unwrap();
        if let Some(left) = &mut inner.quit_after {
            if *left == 0 {
                let _ = fs::remove_file(&inner.paths.socket);
                return None;
            }
            *left -= 1;
        }
        let answer = inner.handle(line.trim_end_matches('\n'));
        let _ = output.write_all(answer.as_bytes());
    }
}

impl Inner {
    fn handle(&mut self, line: &str) -> String {
        match line {
            "get_last_loaded_preset:output" => return format!("{}\n", self.preset),
            "get_global_bypass" => return if self.bypassed { "1" } else { "2" }.to_owned(),
            _ => {}
        }
        if let Some(address) = line.strip_prefix("get_property:output:") {
            let (key, property) = parse(address);
            return match self.values.get(&key) {
                None => "error_plugin_not_found\n".to_owned(),
                Some(values) => match values.get(property) {
                    None => "error_property_not_found\n".to_owned(),
                    Some(value) => format!("{value}\n"),
                },
            };
        }
        self.log.push(line.to_owned());
        if let Some(rest) = line.strip_prefix("set_property:output:") {
            let (address, value) = rest.rsplit_once(':').unwrap();
            self.set(address, value);
        } else if let Some(name) = line.strip_prefix("load_preset:output:") {
            self.load(name);
        } else {
            match line {
                "global_bypass:1" => self.bypassed = true,
                "global_bypass:0" => self.bypassed = false,
                "show_window" => self.window_open = true,
                "hide_window" => {
                    if self.window_open {
                        self.save();
                    }
                    self.window_open = false;
                }
                _ => panic!("unknown command: {line}"),
            }
        }
        String::new()
    }

    pub fn set(&mut self, address: &str, value: &str) {
        let (key, property) = parse(address);
        if self.stubborn.as_deref() == Some(property) {
            return;
        }
        if let Some(old) = self.values.get_mut(&key).and_then(|v| v.get_mut(property)) {
            value.clone_into(old);
        }
    }

    pub fn get(&self, address: &str) -> String {
        let (key, property) = parse(address);
        self.values[&key][property].clone()
    }

    fn load(&mut self, name: &str) {
        let Ok(text) = fs::read(self.paths.preset(name)) else {
            return;
        };
        let loaded = serde_json::from_slice(&text)
            .ok()
            .and_then(|preset| self.load_json(&preset));
        self.preset = loaded.map(|()| name.to_owned()).unwrap_or_default();
    }

    fn load_json(&mut self, preset: &Value) -> Option<()> {
        let output = preset.get("output")?;
        let chain: Vec<PluginId> =
            serde_json::from_value(output.get("plugins_order")?.clone()).ok()?;
        if chain != self.chain {
            self.bypassed = false;
        }
        self.chain = chain;
        self.blocklist = serde_json::from_value(output.get("blocklist")?.clone()).ok()?;
        for id in self.chain.clone() {
            let effect = output.get(id.to_string())?;
            let properties = table::properties(&id.effect).unwrap();
            let mut settings = defaults(properties);
            for (key, property) in [("input-gain", "inputGain"), ("num-bands", "numBands")] {
                if let Some(value) = effect.get(key) {
                    settings.insert(property.into(), value.to_string());
                }
            }
            let count: usize = settings.get("numBands").map_or(0, |n| n.parse().unwrap());
            self.values.insert((id.clone(), None), settings);
            let channels = match id.effect.as_str() {
                "equalizer" => [Channel::Left, Channel::Right],
                "midside_equalizer" => [Channel::Mid, Channel::Side],
                _ => continue,
            };
            for channel in channels {
                let mut settings = defaults(table::channel_properties());
                for n in 0..count {
                    let band = effect.get(channel.name())?.get(format!("band{n}"))?;
                    load_band(&mut settings, n, band);
                }
                if let Some(value) = self.stubborn.as_ref().and_then(|s| settings.get_mut(s)) {
                    "0".clone_into(value);
                }
                self.values.insert((id.clone(), Some(channel)), settings);
            }
        }
        Some(())
    }

    /// Writes the files that the real program writes, if they have changed.
    pub fn save(&self) {
        let chain: Vec<_> = self.chain.iter().map(PluginId::to_string).collect();
        let blocklist: Vec<_> = self
            .blocklist
            .iter()
            .map(|app| app.replace('\\', "\\\\\\\\").replace(',', "\\\\,"))
            .collect();
        let main = format!(
            "[Presets]\nlastLoadedOutputPreset={}\n\n[StreamOutputs]\nblocklist={}\nplugins={}\n",
            self.preset,
            blocklist.join(","),
            chain.join(",")
        );
        let mut files = BTreeMap::from([("easyeffectsrc".to_owned(), main)]);
        for ((id, channel), values) in &self.values {
            let (file, group, defaults) = match channel {
                Some(channel) => (
                    "equalizerrc".to_owned(),
                    format!("Equalizer#{}#{}", id.instance, channel.name()),
                    defaults(table::channel_properties()),
                ),
                None => (
                    format!("{}_rc", id.effect),
                    format!("Effect#{}", id.instance),
                    defaults(table::properties(&id.effect).unwrap()),
                ),
            };
            let text = files.entry(file).or_default();
            let _ = writeln!(text, "[soe][{group}]");
            for (property, value) in values.iter().filter(|(p, v)| defaults.get(*p) != Some(v)) {
                let _ = writeln!(text, "{property}={value}");
            }
        }
        for (name, contents) in files {
            let path = self.paths.db.join(name);
            if fs::read_to_string(&path).unwrap_or_default() != contents {
                fs::write(path, contents).unwrap();
            }
        }
    }
}

fn parse(address: &str) -> (Key, &str) {
    let parts: Vec<_> = address.split(':').collect();
    let (effect, instance, channel, property) = match parts[..] {
        [effect, instance, property] => (effect, instance, None, property),
        [effect, instance, "left", property] => (effect, instance, Some(Channel::Left), property),
        [effect, instance, "right", property] => (effect, instance, Some(Channel::Right), property),
        _ => panic!("bad address: {address}"),
    };
    let id = PluginId::new(effect, instance.parse().unwrap());
    ((id, channel), property)
}

fn defaults(properties: &[Property]) -> BTreeMap<String, String> {
    properties
        .iter()
        .map(|property| {
            let value = match (property.name, property.kind) {
                ("numBands", _) => "32",
                (_, Kind::Bool) => "false",
                (_, Kind::Int | Kind::Real) => "0",
                (_, Kind::Text) => "",
            };
            (property.name.to_owned(), value.to_owned())
        })
        .collect()
}

fn load_band(settings: &mut BTreeMap<String, String>, n: usize, band: &Value) {
    for (key, value) in band.as_object().unwrap() {
        let value = match (key.as_str(), value) {
            ("type", value) => match value.as_str().unwrap() {
                "Off" => "0",
                "Bell" => "1",
                "Hi-shelf" => "3",
                "Lo-shelf" => "5",
                other => panic!("unexpected type {other}"),
            }
            .to_owned(),
            ("mode", value) => match value.as_str().unwrap() {
                "APO (DR)" => "6",
                _ => "0",
            }
            .to_owned(),
            ("slope", _) => "0".to_owned(),
            (_, value) => value.to_string(),
        };
        let mut property = format!("band{n}{key}");
        let first = format!("band{n}").len();
        property[first..=first].make_ascii_uppercase();
        settings.insert(property, value);
    }
}
