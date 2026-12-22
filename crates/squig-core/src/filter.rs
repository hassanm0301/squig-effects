// SPDX-License-Identifier: GPL-3.0-or-later
//! Parametric EQ bands and their frequency response (RBJ biquads, as used by the website).

use crate::grid::grid;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

pub const DEFAULT_SAMPLE_RATE: f64 = 48000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FilterKind {
    #[serde(rename = "PK")]
    Peak,
    #[serde(rename = "LSQ", alias = "LSC", alias = "LS")]
    LowShelf,
    #[serde(rename = "HSQ", alias = "HSC", alias = "HS")]
    HighShelf,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Band {
    pub enabled: bool,
    #[serde(rename = "type")]
    pub kind: FilterKind,
    pub freq: f64,
    pub gain: f64,
    pub q: f64,
}

impl Band {
    pub fn new(kind: FilterKind, freq: f64, gain: f64, q: f64) -> Self {
        Self {
            enabled: true,
            kind,
            freq,
            gain,
            q,
        }
    }

    /// A band that changes the sound at all.
    pub fn is_active(&self) -> bool {
        self.enabled && self.freq != 0.0 && self.gain != 0.0 && self.q != 0.0
    }
}

/// Biquad coefficients `[a0, a1, a2, b0, b1, b2]`, scaled so that `a0` is 1.
pub(crate) type Coefficients = [f64; 6];

pub(crate) fn coefficients(band: &Band, sample_rate: f64) -> Coefficients {
    let freq = (band.freq / sample_rate).clamp(1e-6, 1.0);
    let q = band.q.clamp(1e-4, 1000.0);
    let gain = band.gain.clamp(-40.0, 40.0);
    let (sin, cos) = (2.0 * PI * freq).sin_cos();
    let a = 10f64.powf(gain / 40.0);
    let alpha = sin / (2.0 * q);
    let shelf = 2.0 * a.sqrt() * alpha;

    let [a0, a1, a2, b0, b1, b2] = match band.kind {
        FilterKind::Peak => [
            1.0 + alpha / a,
            -2.0 * cos,
            1.0 - alpha / a,
            1.0 + alpha * a,
            -2.0 * cos,
            1.0 - alpha * a,
        ],
        FilterKind::LowShelf => [
            (a + 1.0) + (a - 1.0) * cos + shelf,
            -2.0 * ((a - 1.0) + (a + 1.0) * cos),
            (a + 1.0) + (a - 1.0) * cos - shelf,
            a * ((a + 1.0) - (a - 1.0) * cos + shelf),
            2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
            a * ((a + 1.0) - (a - 1.0) * cos - shelf),
        ],
        FilterKind::HighShelf => [
            (a + 1.0) - (a - 1.0) * cos + shelf,
            2.0 * ((a - 1.0) - (a + 1.0) * cos),
            (a + 1.0) - (a - 1.0) * cos - shelf,
            a * ((a + 1.0) + (a - 1.0) * cos + shelf),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
            a * ((a + 1.0) + (a - 1.0) * cos - shelf),
        ],
    };
    [1.0, a1 / a0, a2 / a0, b0 / a0, b1 / a0, b2 / a0]
}

/// The part of the response that depends only on the frequency.
pub(crate) fn phi(freq: f64, sample_rate: f64) -> f64 {
    let w = 2.0 * PI * freq / sample_rate;
    4.0 * (w / 2.0).sin().powi(2)
}

/// Gain in dB of one biquad at a frequency given by its [`phi`].
#[inline]
pub(crate) fn gain_at(phi: f64, [a0, a1, a2, b0, b1, b2]: &Coefficients) -> f64 {
    let part = |c0: f64, c1: f64, c2: f64| {
        10.0 * ((c0 + c1 + c2).powi(2) + (c0 * c2 * phi - (c1 * (c0 + c2) + 4.0 * c0 * c2)) * phi)
            .log10()
    };
    part(*b0, *b1, *b2) - part(*a0, *a1, *a2)
}

/// Summed response in dB of all active bands at each frequency.
pub fn response(freqs: &[f64], bands: &[Band], sample_rate: f64) -> Vec<f64> {
    let mut gains = vec![0.0; freqs.len()];
    let phis: Vec<f64> = freqs.iter().map(|&f| phi(f, sample_rate)).collect();
    for band in bands.iter().filter(|b| b.is_active()) {
        let c = coefficients(band, sample_rate);
        for (gain, &phi) in gains.iter_mut().zip(&phis) {
            *gain += gain_at(phi, &c);
        }
    }
    gains
}

/// Highest point of the summed response. Zero or below when nothing is boosted.
pub fn peak_gain(bands: &[Band], sample_rate: f64) -> f64 {
    response(grid(), bands, sample_rate)
        .into_iter()
        .fold(f64::NEG_INFINITY, f64::max)
}

/// Input gain that keeps the loudest frequency at its original level. Never positive, rounded down
/// to 0.1 dB.
pub fn auto_preamp(bands: &[Band], sample_rate: f64) -> f64 {
    let peak = peak_gain(bands, sample_rate).max(0.0);
    // The small allowance keeps rounding noise from costing a whole step. Adding zero avoids "-0".
    (-peak * 10.0 + 1e-6).floor().min(0.0) / 10.0 + 0.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn any_band() -> impl Strategy<Value = Band> {
        (0..3, 20.0f64..20000.0, -20.0f64..20.0, 0.1f64..10.0).prop_map(|(kind, freq, gain, q)| {
            let kind = [
                FilterKind::Peak,
                FilterKind::LowShelf,
                FilterKind::HighShelf,
            ][kind as usize];
            Band::new(kind, freq, gain, q)
        })
    }

    #[test]
    fn peak_reaches_its_gain() {
        let bands = [Band::new(FilterKind::Peak, 1000.0, 6.0, 1.0)];
        assert!((response(&[1000.0], &bands, 48000.0)[0] - 6.0).abs() < 1e-9);
        assert_eq!(auto_preamp(&bands, 48000.0), -6.0);
    }

    #[test]
    fn preamp_never_boosts() {
        let cut = [Band::new(FilterKind::Peak, 1000.0, -6.0, 1.0)];
        assert_eq!(auto_preamp(&cut, 48000.0), 0.0);
        assert!(auto_preamp(&cut, 48000.0).is_sign_positive());
        assert_eq!(auto_preamp(&[], 48000.0), 0.0);
    }

    #[test]
    fn preamp_rounds_down() {
        let shelf = |gain| [Band::new(FilterKind::LowShelf, 200.0, gain, 0.7)];
        assert_eq!(auto_preamp(&shelf(3.0), 48000.0), -3.0);
        assert_eq!(auto_preamp(&shelf(3.02), 48000.0), -3.1);
    }

    #[test]
    fn inactive_bands_do_nothing() {
        let mut band = Band::new(FilterKind::Peak, 1000.0, 6.0, 1.0);
        band.enabled = false;
        let zero = |b: Band| response(&[1000.0], &[b], 48000.0)[0];
        assert_eq!(zero(band), 0.0);
        assert_eq!(zero(Band::new(FilterKind::Peak, 0.0, 6.0, 1.0)), 0.0);
        assert_eq!(zero(Band::new(FilterKind::Peak, 1000.0, 6.0, 0.0)), 0.0);
    }

    proptest! {
        #[test]
        fn auto_preamp_prevents_clipping(bands in proptest::collection::vec(any_band(), 0..12)) {
            let preamp = auto_preamp(&bands, 48000.0);
            prop_assert!(preamp <= 0.0);
            prop_assert!(preamp + peak_gain(&bands, 48000.0) <= 1e-6);
            prop_assert!(preamp + peak_gain(&bands, 48000.0).max(0.0) > -0.1 - 1e-6);
        }
    }
}
