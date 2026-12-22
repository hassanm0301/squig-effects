// SPDX-License-Identifier: GPL-3.0-or-later
//! Finds a free place next to each curve for its name, as the website does. Unlike there, names never cover each
//! other.

use crate::grid::grid;
use crate::plot::Plot;

/// One name to place. `curves` holds every line it stands for, as drawn.
#[derive(Debug, Clone, Default)]
pub struct Label {
    pub curves: Vec<Vec<f64>>,
    pub width: f64,
    pub height: f64,
}

/// Top left corner for each label.
pub fn place(plot: &Plot, labels: &[Label]) -> Vec<(f64, f64)> {
    let first = grid().partition_point(|&f| f < plot.freq.0);
    let last = (grid().partition_point(|&f| f < plot.freq.1) + 1).min(grid().len());
    if let [label] = labels {
        return vec![place_alone(plot, label, first)];
    }

    // Lowest and highest level of each label's lines within any window that is as wide as `width`.
    let window = |width: f64| {
        let points = (width / plot.width.max(1.0) * (last - first) as f64).ceil() as usize;
        points.clamp(1, last - first)
    };
    let extremes: Vec<[Vec<f64>; 2]> = labels
        .iter()
        .map(|label| {
            [f64::min, f64::max].map(|pick| {
                let start = label
                    .curves
                    .first()
                    .map_or_else(|| vec![0.0; last - first], |c| c[first..last].to_vec());
                label.curves.iter().skip(1).fold(start, |merged, c| {
                    merged
                        .iter()
                        .zip(&c[first..last])
                        .map(|(a, b)| pick(*a, *b))
                        .collect()
                })
            })
        })
        .collect();

    let mut places: Vec<(f64, f64)> = Vec::new();
    for (own, label) in labels.iter().enumerate() {
        let is_free = |(x, y): (f64, f64)| {
            places.iter().zip(labels).all(|(place, other)| {
                x >= place.0 + other.width
                    || place.0 >= x + label.width
                    || y >= place.1 + other.height
                    || place.1 >= y + label.height
            })
        };
        let points = window(label.width);
        let height = label.height / plot.pixels_per_db();
        let ranges: Vec<[Vec<f64>; 2]> = extremes
            .iter()
            .map(|[low, high]| {
                [
                    sliding(low, points, f64::min),
                    sliding(high, points, f64::max),
                ]
            })
            .collect();
        let at = |i: usize, level: f64| (plot.x(grid()[first + i]), plot.y(level));
        let place = match best_spot(plot, &ranges, own, height, |i, level| is_free(at(i, level))) {
            Some((i, level)) => at(i, level),
            None => anywhere(plot, label, is_free),
        };
        places.push(place);
    }
    places
}

/// The first free place in the plot, column by column from the top left. The corner if the plot is full.
fn anywhere(plot: &Plot, label: &Label, is_free: impl Fn((f64, f64)) -> bool) -> (f64, f64) {
    let steps = |start: f64, end: f64, step: f64| {
        let count = ((end - start) / step).max(0.0) as usize;
        (0..=count).map(move |i| start + step * i as f64)
    };
    let corner = (plot.left + 45.0, plot.top + 10.0);
    let right = plot.left + plot.width - label.width;
    let bottom = plot.top + plot.height - label.height;
    steps(corner.0, right, 40.0)
        .flat_map(|x| steps(corner.1, bottom, label.height.max(1.0) / 2.0).map(move |y| (x, y)))
        .find(|place| is_free(*place))
        .unwrap_or(corner)
}

/// With a single curve the label goes to the top left, moved down if the curve is in the way.
fn place_alone(plot: &Plot, label: &Label, first: usize) -> (f64, f64) {
    let (x, y) = (plot.left + 35.0, plot.top);
    let covered = |f: f64| (x..=x + label.width).contains(&plot.x(f));
    let ys = label.curves.iter().flat_map(|curve| {
        grid()[first..]
            .iter()
            .zip(&curve[first..])
            .filter(|(f, _)| covered(**f))
            .map(|(_, level)| plot.y(*level))
    });
    let (top, bottom) = ys.fold((f64::INFINITY, y), |(lo, hi), v| (lo.min(v), hi.max(v)));
    if y + label.height >= top {
        (x, bottom)
    } else {
        (x, y)
    }
}

/// Minimum or maximum over every window of `size` neighbouring values.
fn sliding(values: &[f64], size: usize, pick: fn(f64, f64) -> f64) -> Vec<f64> {
    let mut result = values.to_vec();
    let mut done = 1;
    while done < size {
        let step = (2 * done).min(size) - done;
        for i in 0..result.len() - step {
            result[i] = pick(result[i], result[i + step]);
        }
        done += step;
    }
    result.truncate(values.len() + 1 - size);
    result
}

/// Scores every free position below and above the curve. Returns a window index and the level of the
/// label's top edge.
fn best_spot(
    plot: &Plot,
    ranges: &[[Vec<f64>; 2]],
    own: usize,
    height: f64,
    is_free: impl Fn(usize, f64) -> bool,
) -> Option<(usize, f64)> {
    let soften = |x: f64| x / (1.0 + x * x).sqrt();
    let mut best = 0.0;
    let mut spot = None;
    for (side, edge) in ranges[own].iter().enumerate() {
        let (low, high) = if side == 0 {
            (-height, 0.0)
        } else {
            (0.0, height)
        };
        // Distance to the nearest other curve, negative when they overlap.
        let space: Vec<f64> = edge
            .iter()
            .enumerate()
            .map(|(i, level)| {
                ranges.iter().enumerate().filter(|(k, _)| *k != own).fold(
                    1e10_f64,
                    |space, (_, r)| {
                        space.min((level + low - r[1][i]).max(r[0][i] - (level + high)))
                    },
                )
            })
            .collect();
        let count = space.len();
        let mut next = 0;
        while next < count {
            let start = next;
            let mut score = space[start];
            // A flat stretch is judged as a whole.
            loop {
                next += 1;
                if next >= count || edge[next] != edge[start] {
                    break;
                }
                if space[next] < score && space[next] < 1.0 {
                    break;
                }
                score = score.max(space[next]);
            }
            score = 4.0 * soften(score / 4.0) + soften((next - start) as f64 / 3.0);
            let i = (start + next) / 2;
            let along = i as f64 / count as f64;
            score *= ((0.8 + along) * (1.0 - along).max(0.0).sqrt()).sqrt();
            let before = if i >= 15 { space[i - 15] } else { 0.0 };
            let after = space.get(i + 15).copied().unwrap_or(0.0);
            score *= soften(0.2 + (before + after).max(0.0));
            if score > best {
                let i = i.min(count - 1);
                let level = edge[i] + if side == 0 { 0.0 } else { height };
                let is_inside = plot.level.0 + height <= level && level <= plot.level.1;
                if is_inside && is_free(i, level) {
                    best = score;
                    spot = Some((i, level));
                }
            }
        }
    }
    spot
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::GRID_LEN;
    use crate::plot::{Scale, Zoom};

    fn plot() -> Plot {
        Plot {
            left: 15.0,
            top: 10.0,
            width: 770.0,
            height: 314.0,
            freq: Zoom::Full.range(),
            level: Scale::Db40.range(60.0),
        }
    }

    fn label(level: f64) -> Label {
        Label {
            curves: vec![vec![level; GRID_LEN]],
            width: 120.0,
            height: 18.0,
        }
    }

    #[test]
    fn nothing_to_place() {
        assert!(place(&plot(), &[]).is_empty());
    }

    #[test]
    fn single_label_avoids_its_curve() {
        assert_eq!(place(&plot(), &[label(50.0)]), vec![(50.0, 10.0)]);
        let p = plot();
        assert_eq!(place(&p, &[label(80.0)]), vec![(50.0, p.y(80.0))]);
    }

    #[test]
    fn labels_sit_next_to_their_own_curve() {
        let p = plot();
        let places = place(&p, &[label(50.0), label(70.0)]);
        for ((x, y), level) in places.iter().zip([50.0, 70.0]) {
            let line = p.y(level);
            assert!(
                (y - line).abs() < 0.01 || (y + 18.0 - line).abs() < 0.01,
                "{y} and {line}"
            );
            assert!(*x >= p.left && x + 120.0 <= p.left + p.width + 1.0);
        }
    }

    #[test]
    fn labels_do_not_cover_each_other() {
        let wave = |shift: f64| Label {
            curves: vec![
                (0..GRID_LEN)
                    .map(|i| 60.0 + shift + 3.0 * (i as f64 / 60.0).sin())
                    .collect(),
            ],
            width: 280.0,
            height: 18.0,
        };
        let labels: Vec<Label> = (0..8).map(|n| wave(f64::from(n) / 4.0)).collect();
        let low = Plot {
            height: 110.0,
            ..plot()
        };
        let places = [place(&plot(), &labels), place(&low, &labels)].concat();
        for (i, a) in places.iter().enumerate() {
            assert!(i < 8 || a.1 + 18.0 <= low.top + low.height, "{a:?}");
            for b in &places[i / 8 * 8..i] {
                let apart = (a.0 - b.0).abs() >= 280.0 || (a.1 - b.1).abs() >= 18.0;
                assert!(apart, "{a:?} covers {b:?}");
            }
        }
    }

    #[test]
    fn survives_odd_sizes() {
        let mut wide = label(60.0);
        wide.width = 5000.0;
        let mut empty = label(60.0);
        empty.curves.clear();
        for zoom in [Zoom::Full, Zoom::Bass, Zoom::Treble] {
            let p = Plot {
                freq: zoom.range(),
                ..plot()
            };
            assert_eq!(
                place(&p, &[wide.clone(), empty.clone(), label(60.0)]).len(),
                3
            );
        }
    }

    #[test]
    fn sliding_windows() {
        assert_eq!(sliding(&[3.0, 1.0, 2.0, 5.0], 3, f64::min), vec![1.0, 1.0]);
        assert_eq!(
            sliding(&[3.0, 1.0, 2.0, 5.0], 1, f64::max),
            vec![3.0, 1.0, 2.0, 5.0]
        );
    }
}
