// SPDX-License-Identifier: GPL-3.0-or-later
//! Targets that can be adjusted, usually a diffuse field with a tilt and a few filters.

use crate::curve::Curve;
use crate::filter::{Band, DEFAULT_SAMPLE_RATE, FilterKind};
use std::collections::BTreeMap;

pub const TILT: &str = "tilt";
pub const BASS: &str = "bass";
pub const EAR: &str = "ear";
pub const TREBLE: &str = "treble";

/// Gain of each control by its ID. Controls without an entry are at 0.
pub type Values = BTreeMap<String, f64>;

/// One adjustment that a site offers.
#[derive(Debug, Clone, PartialEq)]
pub struct Control {
    pub id: String,
    pub name: String,
    pub shape: Shape,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    /// The gain counts per octave.
    Tilt,
    Filter {
        kind: FilterKind,
        freq: f64,
        q: f64,
    },
}

/// Values with a name.
#[derive(Debug, Clone, PartialEq)]
pub struct Preset {
    pub name: String,
    pub values: Values,
}

/// What can be adjusted, and how.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Customizer {
    /// Names of the targets that can be adjusted, and the values they start with.
    pub targets: Vec<(String, Values)>,
    pub controls: Vec<Control>,
    pub presets: Vec<Preset>,
    /// All targets have the same values.
    pub shared: bool,
}

pub fn values(list: &[(&str, f64)]) -> Values {
    let set = list.iter().filter(|(_, gain)| *gain != 0.0);
    set.map(|&(id, gain)| (id.to_owned(), gain)).collect()
}

fn control(id: &str, name: &str, shape: Shape) -> Control {
    Control {
        id: id.to_owned(),
        name: name.to_owned(),
        shape,
    }
}

/// The controls of PublicGraphTool.
pub fn classic_controls() -> Vec<Control> {
    let filter = |kind, freq, q| Shape::Filter { kind, freq, q };
    vec![
        control(TILT, "Tilt", Shape::Tilt),
        control(BASS, "Bass", filter(FilterKind::LowShelf, 164.0, 0.4)),
        control(EAR, "Ear", filter(FilterKind::Peak, 3000.0, 2.0)),
        control(
            TREBLE,
            "Treble",
            filter(FilterKind::HighShelf, 4304.0, 0.41),
        ),
    ]
}

/// The presets of PublicGraphTool.
pub fn classic_presets() -> Vec<Preset> {
    [
        ("Harman 2025 MoA Average Filters", 5.5, -1.8, 0.1),
        ("Harman 2025 MoA C1 Filters", 4.2, -3.4, 0.2),
        ("Harman 2025 MoA C2 Filters", 2.0, 0.1, -0.1),
        ("Harman 2025 MoA C3 Filters", 8.6, 2.0, -0.2),
        ("Harman 2025 MoA C4 Filters", 9.0, -4.8, 1.0),
    ]
    .map(|(name, bass, treble, ear)| Preset {
        name: name.to_owned(),
        values: values(&[(BASS, bass), (TREBLE, treble), (EAR, ear)]),
    })
    .into()
}

/// The controls of modernGraphTool, for sites that do not define their own.
pub fn modern_controls() -> Vec<Control> {
    let filter = |kind, freq, q| Shape::Filter { kind, freq, q };
    vec![
        control(TILT, "Tilt", Shape::Tilt),
        control(BASS, "Bass", filter(FilterKind::LowShelf, 105.0, 0.707)),
        control(
            TREBLE,
            "Treble",
            filter(FilterKind::HighShelf, 2500.0, 0.42),
        ),
        control(EAR, "Ear", filter(FilterKind::Peak, 2750.0, 1.0)),
    ]
}

/// The presets of modernGraphTool, for sites that do not define their own.
pub fn modern_presets() -> Vec<Preset> {
    [
        ("Harman 2013", 6.6, -1.4, 0.0),
        ("Harman 2015", 6.6, -3.0, -1.8),
        ("Harman 2018", 4.8, -4.4, 0.0),
    ]
    .map(|(name, bass, treble, ear)| Preset {
        name: name.to_owned(),
        values: values(&[(BASS, bass), (TREBLE, treble), (EAR, ear)]),
    })
    .into()
}

impl Customizer {
    /// The values a target starts with, or `None` if it cannot be adjusted.
    pub fn start(&self, target: &str) -> Option<&Values> {
        let mut targets = self.targets.iter();
        targets.find(|(name, _)| name == target).map(|(_, v)| v)
    }

    /// Adjusts a raw curve.
    pub fn apply(&self, base: &Curve, values: &Values) -> Curve {
        let mut tilt = 0.0;
        let mut bands = Vec::new();
        for control in &self.controls {
            let gain = values.get(&control.id).copied().unwrap_or(0.0);
            match control.shape {
                Shape::Tilt => tilt += gain,
                Shape::Filter { kind, freq, q } => bands.push(Band::new(kind, freq, gain, q)),
            }
        }
        base.with_eq(&bands, DEFAULT_SAMPLE_RATE)
            .map(|f, level| level + tilt * f.log2())
    }

    /// The values in words, empty when nothing is adjusted.
    pub fn describe(&self, values: &Values) -> String {
        let parts: Vec<String> = self
            .controls
            .iter()
            .filter_map(|control| {
                let gain = values.get(&control.id).filter(|gain| **gain != 0.0)?;
                let unit = match control.shape {
                    Shape::Tilt => "dB/oct",
                    Shape::Filter { .. } => "dB",
                };
                Some(format!("{}: {gain} {unit}", control.name))
            })
            .collect();
        parts.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::nearest_index;

    fn classic() -> Customizer {
        Customizer {
            targets: vec![("DF".into(), values(&[(TILT, -1.0)]))],
            controls: classic_controls(),
            presets: classic_presets(),
            shared: true,
        }
    }

    #[test]
    fn tilts_per_octave() {
        let target = classic().apply(&Curve::flat(0.0), &values(&[(TILT, -1.0)]));
        let at = |f: f64| target.levels()[nearest_index(f)];
        assert!((at(320.0) - at(640.0) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn shelves_change_their_side() {
        let target = classic().apply(&Curve::flat(0.0), &values(&[(BASS, 6.0)]));
        assert!(target.levels()[0] > 5.5);
        assert!(target.levels()[nearest_index(10000.0)].abs() < 0.1);
    }

    #[test]
    fn describes_the_values() {
        let customizer = classic();
        let describe = |list: &[(&str, f64)]| customizer.describe(&values(list));
        assert_eq!(
            describe(&[(TREBLE, 1.5), (TILT, -0.8), (BASS, 6.0), (EAR, 0.0)]),
            "Tilt: -0.8 dB/oct, Bass: 6 dB, Treble: 1.5 dB"
        );
        assert_eq!(describe(&[]), "");
        assert_eq!(customizer.start("DF"), Some(&values(&[(TILT, -1.0)])));
        assert_eq!(customizer.start("Harman"), None);
    }
}
