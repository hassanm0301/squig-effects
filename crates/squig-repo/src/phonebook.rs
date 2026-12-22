// SPDX-License-Identifier: GPL-3.0-or-later
//! The list of models in a database.

use crate::error::RepoError;
use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PhoneBook {
    pub brands: Vec<Brand>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Brand {
    pub name: String,
    pub phones: Vec<Phone>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Phone {
    /// Includes the partner of a collaboration.
    pub brand: String,
    pub name: String,
    /// Never empty.
    pub variants: Vec<Variant>,
    pub review_score: Option<String>,
    pub review_link: Option<String>,
    pub shop_link: Option<String>,
    pub price: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Variant {
    /// Name of the model with what sets this variant apart.
    pub label: String,
    /// Name of the measurement file without channel and extension.
    pub file: String,
    pub samples: Samples,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Samples {
    /// As the site's configuration says.
    #[default]
    Default,
    /// Numbered files.
    Count(u32),
    /// Files with names of their own.
    Files(Vec<String>),
    /// The file is not in the repo but on this computer. No repo can ask for this.
    Own,
}

impl Phone {
    pub fn full_name(&self) -> String {
        format!("{} {}", self.brand, self.name).trim().to_owned()
    }
}

impl PhoneBook {
    /// Reads `phone_book.json`. Entries that make no sense are skipped.
    pub fn parse(json: &[u8]) -> Result<Self, RepoError> {
        let json = json.strip_prefix(b"\xef\xbb\xbf").unwrap_or(json);
        let brands: Vec<Value> =
            serde_json::from_slice(json).map_err(|e| RepoError::BadPhoneBook(e.to_string()))?;
        let brands = brands
            .iter()
            .filter_map(|brand| {
                let name = text(brand.get("name")?)?;
                let phones = brand.get("phones")?.as_array()?;
                let full_name = match brand.get("suffix").and_then(text) {
                    Some(suffix) => format!("{name} {suffix}"),
                    None => name.clone(),
                };
                let phones = phones
                    .iter()
                    .filter_map(|phone| parse_phone(&name, phone))
                    .collect();
                Some(Brand {
                    name: full_name,
                    phones,
                })
            })
            .collect();
        Ok(Self { brands })
    }

    pub fn phones(&self) -> impl Iterator<Item = &Phone> {
        self.brands.iter().flat_map(|b| &b.phones)
    }

    /// Finds a model by the name of one of its files.
    pub fn find_file(&self, file: &str) -> Option<(&Phone, usize)> {
        self.phones()
            .find_map(|p| Some((p, p.variants.iter().position(|v| v.file == file)?)))
    }
}

/// A string or number as text. Empty strings count as missing.
fn text(value: &Value) -> Option<String> {
    let text = match value {
        Value::String(text) => text.trim().to_owned(),
        Value::Number(number) => number.to_string(),
        Value::Array(items) => return items.first().and_then(text),
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}

fn parse_phone(brand: &str, value: &Value) -> Option<Phone> {
    if let Value::String(name) = value {
        let variant = Variant {
            label: name.clone(),
            file: name.clone(),
            ..Variant::default()
        };
        return (!name.trim().is_empty()).then(|| Phone {
            brand: brand.to_owned(),
            name: name.clone(),
            variants: vec![variant],
            ..Phone::default()
        });
    }
    let name = text(value.get("name")?)?;
    let get = |key: &str| value.get(key).and_then(text);
    let brand = match get("collab") {
        Some(partner) => format!("{brand} x {partner}"),
        None => brand.to_owned(),
    };
    let variants = merge(file_variants(&name, value), explicit_variants(&name, value));
    let variants = if variants.is_empty() {
        vec![Variant {
            label: name.clone(),
            file: name.clone(),
            samples: samples(value),
        }]
    } else {
        variants
    };
    Some(Phone {
        brand,
        name,
        variants,
        review_score: get("reviewScore"),
        review_link: get("reviewLink").filter(|l| is_web_link(l)),
        shop_link: get("shopLink").filter(|l| is_web_link(l)),
        price: get("price"),
    })
}

fn is_web_link(link: &str) -> bool {
    link.starts_with("https://") || link.starts_with("http://")
}

fn with_suffix(name: &str, suffix: &str) -> String {
    let suffix = suffix.trim();
    if suffix.is_empty() {
        name.to_owned()
    } else {
        format!("{name} {suffix}")
    }
}

/// The original form: `file` with `suffix` or `prefix`.
fn file_variants(name: &str, phone: &Value) -> Vec<Variant> {
    let samples = samples(phone);
    let files = match phone.get("file") {
        Some(Value::String(file)) if !file.is_empty() => {
            return vec![Variant {
                label: name.to_owned(),
                file: file.clone(),
                samples,
            }];
        }
        Some(Value::Array(files)) => files,
        _ => return Vec::new(),
    };
    let suffixes = phone.get("suffix").and_then(Value::as_array);
    let prefix = phone.get("prefix").and_then(Value::as_str);
    files
        .iter()
        .enumerate()
        .filter_map(|(i, file)| Some((i, file.as_str().filter(|f| !f.is_empty())?)))
        .map(|(i, file)| {
            let label = if let Some(suffixes) = suffixes {
                with_suffix(
                    name,
                    suffixes.get(i).and_then(Value::as_str).unwrap_or_default(),
                )
            } else if let Some(prefix) = prefix {
                with_suffix(name, cut_prefix(file, prefix))
            } else {
                file.to_owned()
            };
            Variant {
                label,
                file: file.to_owned(),
                samples: samples.clone(),
            }
        })
        .collect()
}

fn cut_prefix<'a>(file: &'a str, prefix: &str) -> &'a str {
    match file.get(..prefix.len()) {
        Some(start) if start.eq_ignore_ascii_case(prefix) => &file[prefix.len()..],
        _ => file,
    }
}

/// modernGraphTool's own form: a list of objects under `variants`.
fn explicit_variants(name: &str, phone: &Value) -> Vec<Variant> {
    let Some(Value::Array(entries)) = phone.get("variants") else {
        return Vec::new();
    };
    entries
        .iter()
        .filter(|entry| entry.is_object())
        .map(|entry| {
            let samples = samples(entry);
            let first = match &samples {
                Samples::Files(files) => files.first().cloned(),
                _ => None,
            };
            let file = entry.get("file").and_then(text).or(first);
            Variant {
                label: with_suffix(
                    name,
                    entry.get("suffix").and_then(Value::as_str).unwrap_or(""),
                ),
                file: file.unwrap_or_else(|| name.to_owned()),
                samples,
            }
        })
        .collect()
}

/// Explicit entries replace plain ones for the same file. If they cover all of them, their order counts.
fn merge(plain: Vec<Variant>, explicit: Vec<Variant>) -> Vec<Variant> {
    if plain
        .iter()
        .all(|p| explicit.iter().any(|e| e.file == p.file))
        && !explicit.is_empty()
    {
        return explicit;
    }
    let mut merged = plain;
    for variant in explicit {
        match merged.iter_mut().find(|v| v.file == variant.file) {
            Some(existing) => *existing = variant,
            None => merged.push(variant),
        }
    }
    merged
}

fn samples(entry: &Value) -> Samples {
    let count = |value: &Value| {
        value
            .as_u64()
            .filter(|n| *n > 0)
            .map_or(Samples::Default, |n| Samples::Count(n.min(50) as u32))
    };
    match entry.get("samples") {
        Some(Value::Object(set)) => match set.get("files").and_then(Value::as_array) {
            Some(files) => Samples::Files(
                files
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect(),
            ),
            None => set.get("count").map_or(Samples::Default, count),
        },
        Some(value) => count(value),
        None => Samples::Default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn phones(json: &str) -> Vec<Phone> {
        let json = format!(r#"[{{"name":"Brand","phones":[{json}]}}]"#);
        PhoneBook::parse(json.as_bytes())
            .unwrap()
            .brands
            .remove(0)
            .phones
    }

    fn labels(phone: &Phone) -> Vec<(&str, &str)> {
        phone
            .variants
            .iter()
            .map(|v| (v.label.as_str(), v.file.as_str()))
            .collect()
    }

    #[test]
    fn reads_plain_names() {
        let phones = phones(r#""One", {"name":"Two"}, {"name":"Three","file":"Brand Three"}"#);
        assert_eq!(labels(&phones[0]), [("One", "One")]);
        assert_eq!(labels(&phones[1]), [("Two", "Two")]);
        assert_eq!(labels(&phones[2]), [("Three", "Brand Three")]);
        assert_eq!(phones[2].full_name(), "Brand Three");
    }

    #[test]
    fn labels_variants() {
        let phones = phones(
            r#"{"name":"X","file":["Brand X","Brand X foam"],"suffix":["","(foam)"]},
               {"name":"X","file":["Brand X","Brand X foam"],"prefix":"brand X"},
               {"name":"X","file":["Brand X","Brand X foam"],"Sufix":["a","b"]},
               {"name":"X","file":["Brand X","Brand X foam"],"suffix":["(a)"]}"#,
        );
        assert_eq!(
            labels(&phones[0]),
            [("X", "Brand X"), ("X (foam)", "Brand X foam")]
        );
        assert_eq!(
            labels(&phones[1]),
            labels(&phones[0].clone())
                .iter()
                .map(|(l, f)| { (if *l == "X (foam)" { "X foam" } else { *l }, *f) })
                .collect::<Vec<_>>()
        );
        assert_eq!(
            labels(&phones[2]),
            [("Brand X", "Brand X"), ("Brand X foam", "Brand X foam")]
        );
        assert_eq!(labels(&phones[3])[1], ("X", "Brand X foam"));
    }

    #[test]
    fn reads_extras() {
        let phones = phones(
            r#"{"name":"Y","collab":"Other","reviewScore":"5","price":99,"reviewLink":"https://a.org/r",
                "shopLink":"javascript:alert(1)","reivaiewScore":3}"#,
        );
        let phone = &phones[0];
        assert_eq!(phone.brand, "Brand x Other");
        assert_eq!(phone.review_score.as_deref(), Some("5"));
        assert_eq!(phone.price.as_deref(), Some("99"));
        assert_eq!(phone.review_link.as_deref(), Some("https://a.org/r"));
        assert_eq!(phone.shop_link, None);
    }

    #[test]
    fn reads_modern_variants() {
        let phones = phones(
            r#"{"name":["Max"],"file":["B Max (A)","B Max (B)"],"suffix":["(A)","(B)"],"variants":[
                {"suffix":"(B)","file":"B Max (B)","samples":3},{"suffix":"(A)","file":"B Max (A)","samples":1}]},
               {"name":"Min","file":"B Min","variants":[{"suffix":"set","samples":{"files":["B Min 1","B Min 2"]}}]}"#,
        );
        assert_eq!(
            labels(&phones[0]),
            [("Max (B)", "B Max (B)"), ("Max (A)", "B Max (A)")]
        );
        assert_eq!(phones[0].variants[0].samples, Samples::Count(3));
        assert_eq!(
            labels(&phones[1]),
            [("Min", "B Min"), ("Min set", "B Min 1")]
        );
        assert_eq!(
            phones[1].variants[1].samples,
            Samples::Files(vec!["B Min 1".into(), "B Min 2".into()])
        );
    }

    #[test]
    fn skips_broken_entries() {
        let book = PhoneBook::parse(
            "\u{feff}[{\"name\":\"A\",\"suffix\":\"Audio\",\"phones\":[null,5,{},{\"name\":7},\"ok\"]},{\"x\":1},\"text\"]"
                .as_bytes(),
        )
        .unwrap();
        assert_eq!(book.brands.len(), 1);
        assert_eq!(book.brands[0].name, "A Audio");
        let names: Vec<&str> = book.phones().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["7", "ok"]);
        assert!(book.find_file("ok").is_some());
        assert!(PhoneBook::parse(b"<html>").is_err());
    }

    proptest! {
        #[test]
        fn never_panics(json in r#"[\[\]{}",:a-z0-9 ]{0,120}"#) {
            let _ = PhoneBook::parse(json.as_bytes());
            let _ = PhoneBook::parse(format!(r#"[{{"name":"a","phones":[{json}]}}]"#).as_bytes());
        }
    }
}
