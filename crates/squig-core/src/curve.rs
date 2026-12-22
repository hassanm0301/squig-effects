// SPDX-License-Identifier: GPL-3.0-or-later
//! A level for every point of the grid, and the operations the graph needs.

use crate::filter::{Band, response};
use crate::grid::{GRID_LEN, grid};

/// Levels in dB on the common grid. Always exactly [`GRID_LEN`] values.
#[derive(Debug, Clone, PartialEq)]
pub struct Curve(Vec<f64>);

impl Curve {
    /// Pads with the last value or cuts, so the length is always right.
    pub fn new(mut levels: Vec<f64>) -> Self {
        let last = levels.last().copied().unwrap_or(0.0);
        levels.resize(GRID_LEN, last);
        Self(levels)
    }

    pub fn flat(level: f64) -> Self {
        Self(vec![level; GRID_LEN])
    }

    pub fn levels(&self) -> &[f64] {
        &self.0
    }

    pub fn map(&self, f: impl Fn(f64, f64) -> f64) -> Self {
        Self(
            grid()
                .iter()
                .zip(&self.0)
                .map(|(&freq, &v)| f(freq, v))
                .collect(),
        )
    }

    pub fn shifted(&self, offset: f64) -> Self {
        self.map(|_, v| v + offset)
    }

    pub fn plus(&self, other: &Curve) -> Self {
        Self(self.0.iter().zip(&other.0).map(|(a, b)| a + b).collect())
    }

    pub fn minus(&self, other: &Curve) -> Self {
        Self(self.0.iter().zip(&other.0).map(|(a, b)| a - b).collect())
    }

    /// Adds the response of an EQ.
    pub fn with_eq(&self, bands: &[Band], sample_rate: f64) -> Self {
        let gains = response(grid(), bands, sample_rate);
        Self(self.0.iter().zip(gains).map(|(v, g)| v + g).collect())
    }

    /// Averages as amplitude, as the website does. `None` without any curve.
    pub fn average<'a>(curves: impl IntoIterator<Item = &'a Curve>) -> Option<Self> {
        let mut curves = curves.into_iter();
        let mut sum: Vec<f64> = curves.next()?.0.iter().map(|v| amplitude(*v)).collect();
        let mut count = 1.0;
        for curve in curves {
            count += 1.0;
            for (total, v) in sum.iter_mut().zip(&curve.0) {
                *total += amplitude(*v);
            }
        }
        Some(Self(
            sum.into_iter()
                .map(|total| 20.0 * (total / count).log10())
                .collect(),
        ))
    }

    /// Lowest and highest level.
    pub fn range(&self) -> (f64, f64) {
        self.0
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &v| {
                (lo.min(v), hi.max(v))
            })
    }
}

pub(crate) fn amplitude(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

/// Whether two channels differ by more than `limit` over a wide enough range to look like a fault.
pub fn has_imbalance(left: &Curve, right: &Curve, limit: f64) -> bool {
    let (mut above, mut below) = (0f64, 0f64);
    grid()
        .iter()
        .zip(left.levels().iter().zip(right.levels()))
        .any(|(&f, (a, b))| {
            let d = (a - b) / (50.0 * (1.0 + (f / 1e4).powi(6)).sqrt());
            above = (above + d).max(0.0);
            below = (below - d).max(0.0);
            above.max(below) > limit
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn averages_as_amplitude() {
        let average = Curve::average([&Curve::flat(0.0), &Curve::flat(20.0)]).unwrap();
        // (1 + 10) / 2 is 5.5, which is 14.8 dB rather than 10.
        assert!((average.levels()[0] - 14.807).abs() < 0.001);
        assert!(Curve::average([]).is_none());
    }

    #[test]
    fn imbalance_needs_a_wide_difference() {
        let flat = Curve::flat(0.0);
        assert!(!has_imbalance(&flat, &Curve::flat(0.5), 5.0));
        assert!(has_imbalance(&flat, &Curve::flat(1.0), 5.0));
        assert!(has_imbalance(&Curve::flat(1.0), &flat, 5.0));
        assert!(!has_imbalance(&flat, &Curve::flat(1.0), 10.0));
    }

    #[test]
    fn always_has_the_grid_length() {
        assert_eq!(Curve::new(vec![]).levels().len(), GRID_LEN);
        assert_eq!(Curve::new(vec![1.0; 3]).levels().len(), GRID_LEN);
    }
}
