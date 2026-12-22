// SPDX-License-Identifier: GPL-3.0-or-later
//! The *Custom tilt* target: a diffuse-field target with adjustable tilt and three filters.

use crate::curve::Curve;
use crate::filter::{Band, DEFAULT_SAMPLE_RATE, FilterKind};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Tilt {
    /// dB per octave.
    pub tilt: f64,
    pub bass: f64,
    pub ear: f64,
    pub treble: f64,
}

impl Tilt {
    /// Applies the settings to the raw diffuse-field curve.
    pub fn apply(&self, base: &Curve) -> Curve {
        let bands = [
            Band::new(FilterKind::LowShelf, 164.0, self.bass, 0.4),
            Band::new(FilterKind::Peak, 3000.0, self.ear, 2.0),
            Band::new(FilterKind::HighShelf, 4304.0, self.treble, 0.41),
        ];
        base.with_eq(&bands, DEFAULT_SAMPLE_RATE)
            .map(|f, v| v + self.tilt * f.log2())
    }

    /// The settings in words, empty when nothing is changed.
    pub fn describe(&self) -> String {
        let parts: Vec<String> = [
            ("Tilt", self.tilt, "dB/Oct"),
            ("Bass", self.bass, "dB"),
            ("Treble", self.treble, "dB"),
            ("3kHz", self.ear, "dB"),
        ]
        .iter()
        .filter(|(_, value, _)| *value != 0.0)
        .map(|(name, value, unit)| format!("{name}: {value}{unit}"))
        .collect();
        parts.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::nearest_index;

    #[test]
    fn tilts_per_octave() {
        let target = Tilt {
            tilt: -1.0,
            ..Tilt::default()
        }
        .apply(&Curve::flat(0.0));
        let at = |f: f64| target.levels()[nearest_index(f)];
        assert!((at(320.0) - at(640.0) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn shelves_change_their_side() {
        let target = Tilt {
            bass: 6.0,
            ..Tilt::default()
        }
        .apply(&Curve::flat(0.0));
        assert!(target.levels()[0] > 5.5);
        assert!(target.levels()[nearest_index(10000.0)].abs() < 0.1);
    }

    #[test]
    fn describes_itself() {
        let tilt = Tilt {
            tilt: -0.8,
            bass: 6.0,
            ear: 0.0,
            treble: 1.5,
        };
        assert_eq!(
            tilt.describe(),
            "Tilt: -0.8dB/Oct, Bass: 6dB, Treble: 1.5dB"
        );
        assert_eq!(Tilt::default().describe(), "");
    }
}
