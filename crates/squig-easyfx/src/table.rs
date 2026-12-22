// SPDX-License-Identifier: GPL-3.0-or-later
//! Every setting of every effect. EasyEffects has no command that lists them.

use std::collections::BTreeMap;
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bool,
    Int,
    Real,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Property {
    pub name: &'static str,
    pub kind: Kind,
    pub limits: Option<(f64, f64)>,
}

/// The section with the settings of one channel of an equalizer.
const CHANNEL: &str = "equalizer_channel";

static TABLE: LazyLock<BTreeMap<&'static str, Vec<Property>>> =
    LazyLock::new(|| parse(include_str!("properties.txt")));

fn parse(text: &'static str) -> BTreeMap<&'static str, Vec<Property>> {
    let mut table: BTreeMap<_, Vec<_>> = BTreeMap::new();
    let mut section = "";
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name;
            continue;
        }
        let mut parts = line.split_whitespace();
        let (Some(name), Some(kind)) = (parts.next(), parts.next()) else {
            continue;
        };
        let mut limit = || parts.next()?.parse().ok();
        table.entry(section).or_default().push(Property {
            name,
            kind: match kind {
                "bool" => Kind::Bool,
                "int" => Kind::Int,
                "real" => Kind::Real,
                _ => Kind::Text,
            },
            limits: limit().zip(limit()),
        });
    }
    table
}

/// Names of all effects.
pub fn effects() -> impl Iterator<Item = &'static str> {
    TABLE.keys().copied().filter(|name| *name != CHANNEL)
}

/// The settings of an effect, or `None` if it is not known.
pub fn properties(effect: &str) -> Option<&'static [Property]> {
    TABLE
        .get(effect)
        .filter(|_| effect != CHANNEL)
        .map(Vec::as_slice)
}

/// The settings of one channel of an equalizer.
pub fn channel_properties() -> &'static [Property] {
    TABLE.get(CHANNEL).map_or(&[], Vec::as_slice)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_every_effect() {
        assert_eq!(effects().count(), 33);
        for effect in effects() {
            let properties = properties(effect).unwrap();
            assert!(properties.iter().any(|p| p.name == "bypass"), "{effect}");
        }
        assert_eq!(properties("unknown"), None);
        assert_eq!(properties(CHANNEL), None);
        assert_eq!(channel_properties().len(), 32 * 9);
    }

    #[test]
    fn has_limits() {
        let gain = properties("equalizer")
            .unwrap()
            .iter()
            .find(|p| p.name == "inputGain")
            .unwrap();
        assert_eq!((gain.kind, gain.limits), (Kind::Real, Some((-36.0, 36.0))));
    }
}
