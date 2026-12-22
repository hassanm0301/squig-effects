// SPDX-License-Identifier: GPL-3.0-or-later
//! Share links: `https://name.squig.link/?share=Some_Target,Some_Model`.

use crate::config::{RepoConfig, without_target};
use crate::error::RepoError;
use crate::phonebook::PhoneBook;
use crate::site::{Repo, page_address};
use percent_encoding::{AsciiSet, CONTROLS, percent_decode_str, utf8_percent_encode};
use squig_core::customize::{BASS, EAR, TILT, TREBLE, Values};
use url::Url;

pub const CUSTOM_TILT: &str = "Custom Tilt";

/// Prefix of the compressed form used by modernGraphTool.
const PACKED: &str = "b62_";

#[derive(Debug, Clone, PartialEq)]
pub struct ShareLink {
    pub page: Url,
    /// Names as written, with spaces instead of underscores.
    names: Vec<String>,
    /// Adjustments of the target, if the link has any.
    pub adjustments: Option<Values>,
}

/// What a link refers to in an opened repo.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Resolved {
    /// File names from the phone book.
    pub files: Vec<String>,
    /// Target names without the word "Target".
    pub targets: Vec<String>,
    /// Adjustments of the target, if the link has any.
    pub adjustments: Option<Values>,
    pub unknown: Vec<String>,
}

impl ShareLink {
    pub fn parse(link: &str) -> Result<Self, RepoError> {
        let link = link.trim();
        let (page, query) = link.split_once('?').unwrap_or((link, ""));
        let page = page_address(page)?;
        let query = query.split('#').next().unwrap_or_default();
        let value = |name: &str| {
            query
                .split('&')
                .find_map(|part| part.split_once('=').filter(|(key, _)| *key == name))
                .map(|(_, value)| percent_decode_str(value).decode_utf8_lossy().into_owned())
        };
        let share = value("share").unwrap_or_default();
        let share = match share.strip_prefix(PACKED) {
            Some(packed) => unpack(packed).unwrap_or_default(),
            None => share,
        }
        .replace('_', " ");
        let names: Vec<String> = share
            .split(',')
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_owned)
            .collect();
        let number = |name: &str| {
            value(name)?
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())
        };
        let gains = [TILT, BASS, TREBLE, EAR].map(|id| (id.to_owned(), number(id)));
        let adjustments = gains.iter().any(|(_, gain)| gain.is_some()).then(|| {
            let set = gains.into_iter();
            set.filter_map(|(id, gain)| Some((id, gain.filter(|g| *g != 0.0)?)))
                .collect()
        });
        Ok(Self {
            page,
            names,
            adjustments,
        })
    }

    /// The names that a site shows first, as if they came from a link.
    pub fn initial(page: Url, config: &RepoConfig) -> Self {
        Self {
            page,
            names: config.initial.iter().map(|n| n.replace('_', " ")).collect(),
            adjustments: None,
        }
    }

    /// The repo the link points at: one from the list, or a new one.
    pub fn repo(&self, known: &[Repo]) -> Result<Repo, RepoError> {
        match known.iter().find(|r| r.is_at(&self.page)) {
            Some(repo) => Ok(repo.clone()),
            None => Repo::from_address(self.page.as_str()),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Looks the names up. Names that contain a comma are put back together.
    pub fn resolve(&self, config: &RepoConfig, book: &PhoneBook) -> Resolved {
        // Real names may contain underscores, so both sides are compared without them.
        let plain = |name: &str| name.replace('_', " ").trim().to_owned();
        let find_file = |name: &str| {
            book.phones()
                .flat_map(|p| &p.variants)
                .find(|v| plain(&v.file) == name)
                .map(|v| v.file.clone())
        };
        let find_target = |name: &str| {
            let name = plain(without_target(name));
            let mut all = config.targets.iter().flat_map(|g| &g.targets);
            all.find(|t| plain(without_target(t)) == name).cloned()
        };

        let mut resolved = Resolved {
            adjustments: self.adjustments.clone(),
            ..Resolved::default()
        };
        let mut rest = self.names.as_slice();
        while let Some(first) = rest.first() {
            if first == CUSTOM_TILT {
                rest = &rest[1..];
                continue;
            }
            let longest = rest.len().min(4);
            let found = (1..=longest).rev().find_map(|count| {
                [", ", ","].iter().find_map(|separator| {
                    let name = rest[..count].join(separator);
                    let is_target = without_target(&name) != name;
                    let target = if is_target { find_target(&name) } else { None };
                    if let Some(target) = target {
                        return Some((count, Err(target)));
                    }
                    find_file(&name).map(|file| (count, Ok(file)))
                })
            });
            let used = match found {
                Some((count, Ok(file))) => {
                    resolved.files.push(file);
                    count
                }
                Some((count, Err(target))) => {
                    resolved.targets.push(target);
                    count
                }
                None => {
                    resolved.unknown.push(first.clone());
                    1
                }
            };
            rest = &rest[used..];
        }
        // *Custom tilt* means the target next to it that can be adjusted. Alone it means the site's own one.
        let is_adjustable = |name: &String| config.customizer.start(name).is_some();
        if self.names.iter().any(|n| n == CUSTOM_TILT)
            && !resolved.targets.iter().any(is_adjustable)
            && let Some(base) = config.diffuse_field.as_ref().filter(|n| is_adjustable(n))
        {
            resolved.targets.insert(0, base.clone());
        }
        resolved
    }
}

/// Everything that JavaScript's `encodeURI` escapes, and the characters that would end the value.
const ESCAPED: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'<')
    .add(b'>')
    .add(b'\\')
    .add(b'^')
    .add(b'`')
    .add(b'{')
    .add(b'|')
    .add(b'}')
    .add(b'%')
    .add(b'&')
    .add(b'#')
    .add(b'?')
    .add(b'+');

/// Makes a link that the website understands. `names` are file names, targets with " Target".
pub fn create(page: &Url, names: &[String], adjustments: Option<&Values>) -> String {
    let mut names = names.to_vec();
    if adjustments.is_some() {
        names.push(CUSTOM_TILT.to_owned());
    }
    if names.is_empty() {
        return page.to_string();
    }
    let share = names.join(",").replace(' ', "_");
    let mut link = format!("{page}?share={}", utf8_percent_encode(&share, ESCAPED));
    if let Some(values) = adjustments {
        // The website expects all four in this order.
        for id in [BASS, TILT, TREBLE, EAR] {
            let gain = values.get(id).copied().unwrap_or(0.0);
            link.push_str(&format!("&{id}={gain}"));
        }
    }
    link
}

/// Base 62 with the whole text as one big number.
fn unpack(text: &str) -> Option<String> {
    const LONGEST: usize = 8192;
    if text.len() > LONGEST {
        return None;
    }
    let mut bytes: Vec<u8> = Vec::new();
    for c in text.bytes() {
        let digit = match c {
            b'0'..=b'9' => c - b'0',
            b'A'..=b'Z' => c - b'A' + 10,
            b'a'..=b'z' => c - b'a' + 36,
            _ => return None,
        };
        // Multiplies the number, stored with its lowest byte first, by 62 and adds the digit.
        let mut carry = u32::from(digit);
        for byte in &mut bytes {
            let value = u32::from(*byte) * 62 + carry;
            *byte = (value & 0xff) as u8;
            carry = value >> 8;
        }
        while carry > 0 {
            bytes.push((carry & 0xff) as u8);
            carry >>= 8;
        }
    }
    bytes.reverse();
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::TargetGroup;
    use proptest::prelude::*;
    use squig_core::customize::{Customizer, values};

    fn config() -> RepoConfig {
        let targets = vec![TargetGroup {
            name: "N".into(),
            targets: vec!["5128 DF".into(), "∆ JM_1".into()],
        }];
        let adjustable = ["5128 DF", "∆ JM_1"].map(|name| (name.to_owned(), Values::new()));
        RepoConfig {
            targets,
            customizer: Customizer {
                targets: adjustable.into(),
                ..Customizer::default()
            },
            diffuse_field: Some("5128 DF".into()),
            ..RepoConfig::default()
        }
    }

    fn book() -> PhoneBook {
        PhoneBook::parse(
            r#"[{"name":"Sennheiser","phones":[
                {"name":"HD490 Pro","file":["Sennheiser HD490 Pro (Mixing Pads) (center)","Sennheiser HD490 Pro, worn"]},
                "Under_score", "Super Target Practice"]}]"#
                .as_bytes(),
        )
        .unwrap()
    }

    fn resolve(link: &str) -> Resolved {
        ShareLink::parse(link).unwrap().resolve(&config(), &book())
    }

    const EXAMPLE: &str = "https://earphonesarchive.squig.link/headphones/?share=5128_DF_Target,\
                           Sennheiser_HD490_Pro_(Mixing_Pads)_(center)";

    #[test]
    fn opens_the_example() {
        let link = ShareLink::parse(EXAMPLE).unwrap();
        assert_eq!(
            link.page.as_str(),
            "https://earphonesarchive.squig.link/headphones/"
        );
        assert_eq!(link.repo(&[]).unwrap().id, "earphonesarchive-headphones");
        let resolved = resolve(EXAMPLE);
        assert_eq!(resolved.targets, ["5128 DF"]);
        assert_eq!(
            resolved.files,
            ["Sennheiser HD490 Pro (Mixing Pads) (center)"]
        );
        assert!(resolved.unknown.is_empty());
    }

    #[test]
    fn copes_with_awkward_names() {
        let resolved = resolve(
            "https://a.org/?share=Under_score,Sennheiser_HD490_Pro,_worn,%E2%88%86_JM_1_Target,Nope",
        );
        assert_eq!(
            resolved.files,
            ["Under_score", "Sennheiser HD490 Pro, worn"]
        );
        assert_eq!(resolved.targets, ["∆ JM_1"]);
        assert_eq!(resolved.unknown, ["Nope"]);
    }

    #[test]
    fn reads_custom_tilt() {
        let link = "https://a.org/?share=Under_score,Custom_Tilt&bass=6&tilt=-0.8&treble=1&ear=-2";
        let resolved = resolve(link);
        assert_eq!(
            resolved.adjustments,
            Some(values(&[
                (TILT, -0.8),
                (BASS, 6.0),
                (EAR, -2.0),
                (TREBLE, 1.0)
            ]))
        );
        assert!(resolved.unknown.is_empty());
        assert_eq!(resolved.targets, ["5128 DF"]);
    }

    #[test]
    fn links_without_names_are_fine() {
        assert!(
            ShareLink::parse("https://a.squig.link/headphones")
                .unwrap()
                .is_empty()
        );
        assert!(ShareLink::parse("nonsense").is_err());
    }

    #[test]
    fn creates_the_same_link() {
        let page = Url::parse("https://earphonesarchive.squig.link/headphones/").unwrap();
        let names = [
            "5128 DF Target".to_owned(),
            "Sennheiser HD490 Pro (Mixing Pads) (center)".to_owned(),
        ];
        assert_eq!(create(&page, &names, None), EXAMPLE);
        assert_eq!(create(&page, &[], None), page.as_str());
    }

    #[test]
    fn created_links_can_be_read() {
        let page = Url::parse("https://a.org/").unwrap();
        let values = values(&[(TILT, -0.8), (BASS, 6.0)]);
        let names = ["Under_score".to_owned(), "∆ JM_1 Target".to_owned()];
        let resolved = resolve(&create(&page, &names, Some(&values)));
        assert_eq!(resolved.files.len(), 1);
        // The adjusted target is not mistaken for the site's own one.
        assert_eq!(resolved.targets, ["∆ JM_1"]);
        assert_eq!(resolved.adjustments, Some(values));
    }

    #[test]
    fn unpacks_compressed_links() {
        // Made with modernGraphTool's encoder from "5128 DF Target,Under_score".
        assert_eq!(unpack("0").as_deref(), Some(""));
        assert_eq!(unpack("15").as_deref(), Some("C"));
        assert_eq!(unpack("not/valid"), None);
        let packed = PACKED_EXAMPLE;
        let resolved = resolve(&format!("https://a.org/?share=b62_{packed}"));
        assert_eq!(resolved.files, ["Under_score"]);
        assert_eq!(resolved.targets, ["5128 DF"]);
    }

    const PACKED_EXAMPLE: &str = "9mcooXHMkc1fW9z44hAomeGfc5XSIOnYP25";

    proptest! {
        #[test]
        fn never_panics(text in ".{0,200}") {
            let _ = ShareLink::parse(&text);
            if let Ok(link) = ShareLink::parse(&format!("https://a.org/?share={text}")) {
                let _ = link.resolve(&config(), &book());
            }
        }
    }
}
