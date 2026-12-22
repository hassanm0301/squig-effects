// SPDX-License-Identifier: GPL-3.0-or-later
//! Moving curves to a common level so that they can be compared.

mod tables;

use crate::curve::{Curve, amplitude};
use crate::grid::{GRID_LEN, grid, index_above};
use serde::{Deserialize, Serialize};
use std::f64::consts::LN_10;
use std::sync::LazyLock;
use tables::{EXPONENT, FREE_FIELD, FREQ, THRESHOLD, TRANSFER};

/// How curves are lined up.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", content = "value", rename_all = "lowercase")]
pub enum Normalization {
    /// Equal loudness, in phon.
    Db(f64),
    /// 60 dB at one frequency in Hz.
    Hz(f64),
}

impl Default for Normalization {
    fn default() -> Self {
        Self::Db(60.0)
    }
}

impl Normalization {
    /// The offset in dB for a headphone with these smoothed channels.
    pub fn offset(self, channels: &[Curve]) -> f64 {
        let Some(average) = Curve::average(channels) else {
            return 0.0;
        };
        match self {
            Self::Db(phon) => loudness_offset(&average, phon),
            Self::Hz(freq) => {
                let i = index_above(freq);
                let sum: f64 = channels.iter().map(|c| amplitude(c.levels()[i])).sum();
                60.0 - 20.0 * (sum / channels.len() as f64).log10()
            }
        }
    }
}

/// Loudness parameters for one grid point.
struct Point {
    a: f64,
    k: f64,
    c: f64,
    free_field: f64,
}

static POINTS: LazyLock<Vec<Point>> = LazyLock::new(|| {
    let mut i = 0;
    grid()
        .iter()
        .map(|&f| {
            if FREQ.get(i).is_some_and(|&limit| f >= limit) {
                i += 1;
            }
            let (i0, i1) = (i.saturating_sub(1), i.min(FREQ.len() - 1));
            let value = |table: &[f64; FREQ.len()]| {
                if i0 == i1 {
                    return table[i0];
                }
                let l = (f.ln() - FREQ[i0].ln()) / (FREQ[i1].ln() - FREQ[i0].ln());
                table[i0] + l * (table[i1] - table[i0])
            };
            let a = value(&EXPONENT);
            let m = a * (4f64.log10() - 10.0 + value(&TRANSFER) / 10.0);
            let step = (0.5 + 48.0 * (f / 19.4806).log2())
                .floor()
                .clamp(0.0, 479.0);
            Point {
                a,
                k: 0.005076 / 10f64.powf(m) - 10f64.powf(a * value(&THRESHOLD) / 10.0),
                c: 10f64.powf(9.4 + 4.0 * m) / GRID_LEN as f64,
                free_field: FREE_FIELD[step as usize],
            }
        })
        .collect()
});

/// Solves for the offset that gives the curve a total loudness of `phon`.
fn loudness_offset(curve: &Curve, phon: f64) -> f64 {
    const L10: f64 = LN_10 / 10.0;
    // Newton's method settles in a handful of steps. The limit only guards against absurd input.
    const MAX_STEPS: usize = 200;

    let mut offset = 0.0;
    for _ in 0..MAX_STEPS {
        let (mut value, mut slope) = (0.0, 0.0);
        for (p, level) in POINTS.iter().zip(curve.levels()) {
            let v0 = (L10 * (level + offset - p.free_field)).exp();
            let v1 = p.k + v0.powf(p.a);
            value += p.c * v1.powi(4);
            slope += L10 * v0 * p.a * v0.powf(p.a - 1.0) * p.c * 4.0 * v1.powi(3);
        }
        let step = (value.ln() - phon * L10) * (value / slope);
        if !step.is_finite() {
            return 0.0;
        }
        offset -= step;
        if step.abs() <= 0.01 {
            break;
        }
    }
    offset
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn louder_curves_get_lower_offsets() {
        let mode = Normalization::Db(60.0);
        let quiet = mode.offset(&[Curve::flat(60.0)]);
        let loud = mode.offset(&[Curve::flat(80.0)]);
        assert!((quiet - loud - 20.0).abs() < 0.05);
    }

    #[test]
    fn hz_mode_pins_one_frequency() {
        let curve = Curve::flat(80.0).map(|f, v| v + f / 1000.0);
        let offset = Normalization::Hz(1000.0).offset(std::slice::from_ref(&curve));
        assert!((curve.levels()[index_above(1000.0)] + offset - 60.0).abs() < 1e-9);
    }

    #[test]
    fn odd_input_gives_a_finite_offset() {
        for level in [-1e6, -300.0, 0.0, 300.0, 1e6] {
            assert!(
                Normalization::Db(60.0)
                    .offset(&[Curve::flat(level)])
                    .is_finite()
            );
        }
        assert_eq!(Normalization::Db(60.0).offset(&[]), 0.0);
    }

    #[test]
    fn serialises_as_mode_and_value() {
        let json = serde_json::to_string(&Normalization::Hz(500.0)).unwrap();
        assert_eq!(json, r#"{"mode":"hz","value":500.0}"#);
    }
}
