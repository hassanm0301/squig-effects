// SPDX-License-Identifier: GPL-3.0-or-later
//! The website's automatic EQ: find where two curves differ, place peak filters there, then nudge
//! every filter as long as the result gets closer.
//!
//! The order of the steps decides the result, so this follows the original line by line. It is faster
//! because the frequency part of each filter is computed once, and a candidate is dropped as soon as
//! it cannot win any more.

use crate::curve::Curve;
use crate::filter::{Band, DEFAULT_SAMPLE_RATE, FilterKind, coefficients, gain_at, phi};
use crate::grid::{GRID_LEN, grid};
use crate::measurement::interpolate;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// Most bands the app and the website offer.
pub const MAX_BANDS: usize = 20;

/// The first round leaves everything above this to the second.
const TREBLE_START: f64 = 7000.0;

/// Range and step of frequency, Q and gain tried in each round.
const ROUNDS: [Round; 3] = [
    Round {
        freq_step: 5.0,
        q_step: 0.1,
        gain_step: 0.5,
    },
    Round {
        freq_step: 2.0,
        q_step: 0.1,
        gain_step: 0.2,
    },
    Round {
        freq_step: 1.0,
        q_step: 0.1,
        gain_step: 0.1,
    },
];
const TRIES: i32 = 10;

#[derive(Clone, Copy)]
struct Round {
    freq_step: f64,
    q_step: f64,
    gain_step: f64,
}

/// Limits for the search, and the number of bands.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub bands: usize,
    pub freq: (f64, f64),
    pub q: (f64, f64),
    pub gain: (f64, f64),
}

impl Default for Options {
    fn default() -> Self {
        Self {
            bands: 10,
            freq: (20.0, 15000.0),
            q: (0.5, 2.0),
            gain: (-12.0, 12.0),
        }
    }
}

impl Options {
    /// Puts every value inside the limits that the website allows, and swaps reversed ranges.
    pub fn clamped(self) -> Self {
        let range = |(a, b): (f64, f64), low: f64, high: f64| {
            let (a, b) = (a.clamp(low, high), b.clamp(low, high));
            (a.min(b), a.max(b))
        };
        Self {
            bands: self.bands.clamp(1, MAX_BANDS),
            freq: range(self.freq, 20.0, 20000.0),
            q: range(self.q, 0.1, 5.0),
            gain: range(self.gain, -20.0, 20.0),
        }
    }
}

/// The search was stopped by the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the search was cancelled")]
pub struct Cancelled;

/// Finds bands that bring `from` close to `to`. Both must already be normalised.
///
/// `cancelled` is asked often enough to stop within a few milliseconds.
pub fn search(
    from: &Curve,
    to: &Curve,
    options: &Options,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<Band>, Cancelled> {
    let search = Search {
        target: to.levels(),
        options,
        cancelled,
    };
    let from = from.levels();
    let first_size = (options.bands / 2).saturating_sub(1).max(1);

    let mut first = search.candidates(from, 1.0);
    first.retain(|c| c.freq <= TREBLE_START);
    let first = search.refine(from, widest(first, first_size))?;

    let improved = with_filters(from, &first);
    let second = search.candidates(&improved, 0.5);
    let second = search.refine(
        &improved,
        widest(second, options.bands.saturating_sub(first.len())),
    )?;

    let all = search.refine(from, [first, second].concat())?;
    Ok(search
        .tidy(&all)
        .iter()
        .map(|f| Band::new(FilterKind::Peak, f.freq, f.gain, f.q))
        .collect())
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Filter {
    freq: f64,
    q: f64,
    gain: f64,
}

/// Keeps the `count` widest filters, in order of frequency.
fn widest(mut filters: Vec<Filter>, count: usize) -> Vec<Filter> {
    filters.sort_by(|a, b| a.q.total_cmp(&b.q));
    filters.truncate(count);
    filters.sort_by(|a, b| a.freq.total_cmp(&b.freq));
    filters
}

static PHIS: LazyLock<Vec<f64>> = LazyLock::new(|| {
    grid()
        .iter()
        .map(|&f| phi(f, DEFAULT_SAMPLE_RATE))
        .collect()
});

fn filter_coefficients(f: &Filter) -> Option<[f64; 6]> {
    let band = Band::new(FilterKind::Peak, f.freq, f.gain, f.q);
    band.is_active()
        .then(|| coefficients(&band, DEFAULT_SAMPLE_RATE))
}

fn with_filters(levels: &[f64], filters: &[Filter]) -> Vec<f64> {
    let mut gains = [0.0; GRID_LEN];
    for c in filters.iter().filter_map(filter_coefficients) {
        for (gain, &phi) in gains.iter_mut().zip(PHIS.iter()) {
            *gain += gain_at(phi, &c);
        }
    }
    levels.iter().zip(gains).map(|(v, g)| v + g).collect()
}

fn without(filters: &[Filter], skip: usize) -> Vec<Filter> {
    filters
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != skip)
        .map(|(_, f)| *f)
        .collect()
}

/// Rounding step that keeps frequencies tidy.
fn freq_unit(freq: f64) -> f64 {
    match freq {
        f if f < 100.0 => 1.0,
        f if f < 1000.0 => 10.0,
        f if f < 10000.0 => 100.0,
        _ => 1000.0,
    }
}

/// Differences below 0.1 dB count as none.
fn audible(difference: f64) -> f64 {
    let d = difference.abs();
    if d >= 0.1 { d } else { 0.0 }
}

struct Search<'a> {
    target: &'a [f64],
    options: &'a Options,
    cancelled: &'a dyn Fn() -> bool,
}

impl Search<'_> {
    fn distance(&self, levels: &[f64]) -> f64 {
        let sum: f64 = levels
            .iter()
            .zip(self.target)
            .map(|(a, b)| audible(a - b))
            .sum();
        sum / GRID_LEN as f64
    }

    /// Distance after adding one filter, or `None` if it is not below `best`.
    fn distance_below(&self, levels: &[f64], filter: &Filter, best: f64) -> Option<f64> {
        let Some(c) = filter_coefficients(filter) else {
            return Some(self.distance(levels)).filter(|d| *d < best);
        };
        let mut sum = 0.0;
        for (chunk, ((levels, targets), phis)) in levels
            .chunks(32)
            .zip(self.target.chunks(32))
            .zip(PHIS.chunks(32))
            .enumerate()
        {
            for ((level, target), phi) in levels.iter().zip(targets).zip(phis) {
                sum += audible((level + gain_at(*phi, &c)) - target);
            }
            // The sum only grows, so a candidate that is already too far away cannot recover.
            if chunk % 2 == 1 && sum / GRID_LEN as f64 >= best {
                return None;
            }
        }
        Some(sum / GRID_LEN as f64).filter(|d| *d < best)
    }

    /// One filter for every stretch where the curves differ by more than `threshold`.
    fn candidates(&self, levels: &[f64], threshold: f64) -> Vec<Filter> {
        let grid = grid();
        let (min_freq, max_freq) = self.options.freq;
        let mut candidates = Vec::new();
        let mut state = 0.0;
        let mut start: Option<usize> = None;
        for (i, (&level, &target)) in levels.iter().zip(self.target).enumerate() {
            let delta = level - target;
            let next = if delta.abs() < threshold {
                0.0
            } else {
                delta.signum()
            };
            if next == state {
                continue;
            }
            if let Some(from) = start.take() {
                if state != 0.0 {
                    let center = (grid[from] * grid[i]).sqrt();
                    let at_center = |values: &[f64]| {
                        let points: Vec<(f64, f64)> = grid[from..i]
                            .iter()
                            .copied()
                            .zip(values[from..i].iter().copied())
                            .collect();
                        interpolate(&[center], &points)[0]
                    };
                    let gain = at_center(self.target) - at_center(levels);
                    if center >= min_freq && center <= max_freq {
                        candidates.push(Filter {
                            freq: center,
                            q: center / (grid[i] - grid[from]),
                            gain,
                        });
                    }
                }
            } else {
                start = Some(i);
            }
            state = next;
        }
        candidates
    }

    /// Rounds values and puts them inside the limits.
    fn tidy(&self, filters: &[Filter]) -> Vec<Filter> {
        let ((min_q, max_q), (min_gain, max_gain)) = (self.options.q, self.options.gain);
        filters
            .iter()
            .map(|f| Filter {
                freq: (f.freq - f.freq % freq_unit(f.freq)).floor(),
                q: ((f.q * 10.0).floor() / 10.0).max(min_q).min(max_q),
                gain: ((f.gain * 10.0).floor() / 10.0).max(min_gain).min(max_gain),
            })
            .collect()
    }

    fn refine(&self, levels: &[f64], mut filters: Vec<Filter>) -> Result<Vec<Filter>, Cancelled> {
        for round in &ROUNDS {
            filters = self.tidy(&filters);
            for i in 0..filters.len() {
                filters[i] = self.nudge(levels, &filters, i, round)?;
            }
            filters = self.tidy(&filters);
            for i in (0..filters.len()).rev() {
                filters[i] = self.nudge(levels, &filters, i, round)?;
            }
            filters = self.simplify(levels, filters);
        }
        Ok(filters)
    }

    /// Tries the neighbourhood of one filter and returns the best version.
    fn nudge(
        &self,
        levels: &[f64],
        filters: &[Filter],
        index: usize,
        round: &Round,
    ) -> Result<Filter, Cancelled> {
        let options = self.options;
        let filter = filters[index];
        let others = with_filters(levels, &without(filters, index));
        let mut best = filter;
        let mut best_distance = self.distance(&with_filters(&others, &[filter]));
        let unit = freq_unit(filter.freq);

        for df in -TRIES..TRIES {
            if (self.cancelled)() {
                return Err(Cancelled);
            }
            let freq = filter.freq + f64::from(df) * unit * round.freq_step;
            for dq in (-TRIES..TRIES).rev() {
                let q = filter.q + f64::from(dq) * round.q_step;
                let mut improves = |dg: i32| {
                    let gain = filter.gain + f64::from(dg) * round.gain_step;
                    if freq < options.freq.0
                        || freq > options.freq.1
                        || q < options.q.0
                        || q > options.q.1
                        || gain < options.gain.0
                        || gain > options.gain.1
                    {
                        return false;
                    }
                    let candidate = Filter { freq, q, gain };
                    match self.distance_below(&others, &candidate, best_distance) {
                        Some(distance) => {
                            best = candidate;
                            best_distance = distance;
                            true
                        }
                        None => false,
                    }
                };
                // Stop in a direction as soon as it stops helping.
                let _ = (1..TRIES).all(&mut improves);
                let _ = (1..=TRIES).all(|dg| improves(-dg));
            }
        }
        Ok(best)
    }

    /// Merges filters that sit on top of each other and drops those that do not help.
    fn simplify(&self, levels: &[f64], mut filters: Vec<Filter>) -> Vec<Filter> {
        filters.sort_by(|a, b| a.freq.total_cmp(&b.freq));
        let mut i = 0;
        while i + 1 < filters.len() {
            let (a, b) = (filters[i], filters[i + 1]);
            if (a.freq - b.freq).abs() <= freq_unit(a.freq) && (a.q - b.q).abs() <= 0.1 {
                filters[i].gain += b.gain;
                filters.remove(i + 1);
            } else {
                i += 1;
            }
        }
        let mut best = self.distance(&with_filters(levels, &filters));
        let mut i = 0;
        while i < filters.len() {
            if filters[i].gain.abs() <= 0.1 {
                filters.remove(i);
                continue;
            }
            let distance = self.distance(&with_filters(levels, &without(&filters, i)));
            if distance < best {
                filters.remove(i);
                best = distance;
            } else {
                i += 1;
            }
        }
        filters
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_curves_need_no_filters() {
        let flat = Curve::flat(60.0);
        assert_eq!(
            search(&flat, &flat, &Options::default(), &|| false),
            Ok(vec![])
        );
    }

    #[test]
    fn can_be_cancelled() {
        let bumpy = Curve::flat(60.0).map(|f, v| v + 5.0 * f.ln().sin());
        let result = search(&bumpy, &Curve::flat(60.0), &Options::default(), &|| true);
        assert_eq!(result, Err(Cancelled));
    }

    #[test]
    fn options_stay_inside_the_limits() {
        let odd = Options {
            bands: 99,
            freq: (30000.0, 5.0),
            q: (9.0, 0.0),
            gain: (-99.0, 99.0),
        };
        assert_eq!(
            odd.clamped(),
            Options {
                bands: 20,
                freq: (20.0, 20000.0),
                q: (0.1, 5.0),
                gain: (-20.0, 20.0)
            }
        );
    }
}
