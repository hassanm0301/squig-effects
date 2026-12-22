// SPDX-License-Identifier: GPL-3.0-or-later
//! Geometry of the graph: axes, ticks and the way between levels and pixels.

use crate::grid::grid;
use serde::{Deserialize, Serialize};

/// Vertical scales offered by the website.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Scale {
    #[serde(rename = "20")]
    Db20,
    #[serde(rename = "30")]
    Db30,
    #[default]
    #[serde(rename = "40")]
    Db40,
    #[serde(rename = "50")]
    Db50,
    #[serde(rename = "crin")]
    Crinacle,
}

impl Scale {
    pub const ALL: [Scale; 5] = [
        Self::Db20,
        Self::Db30,
        Self::Db40,
        Self::Db50,
        Self::Crinacle,
    ];

    /// Lowest and highest level around `center`.
    pub fn range(self, center: f64) -> (f64, f64) {
        let half = match self {
            Self::Db20 => 10.0,
            Self::Db30 => 15.0,
            Self::Db40 => 20.0,
            Self::Db50 => 25.0,
            Self::Crinacle => return (center - 30.5, center + 25.0),
        };
        (center - half, center + half)
    }

    /// The value used in a repo's configuration: a span in dB, or "crin".
    pub fn from_config(text: &str) -> Option<Self> {
        match text.trim().trim_end_matches("db").trim_end_matches("dB") {
            "20" => Some(Self::Db20),
            "30" => Some(Self::Db30),
            "40" => Some(Self::Db40),
            "50" => Some(Self::Db50),
            "crin" => Some(Self::Crinacle),
            _ => None,
        }
    }
}

/// Part of the frequency axis to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Zoom {
    #[default]
    Full,
    Bass,
    Mids,
    Treble,
}

impl Zoom {
    pub fn range(self) -> (f64, f64) {
        match self {
            Self::Full => (20.0, 20000.0),
            Self::Bass => (20.0, 400.0),
            Self::Mids => (100.0, 4000.0),
            Self::Treble => (1000.0, 20000.0),
        }
    }
}

/// A line of the background grid.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Tick {
    /// Pixel position along its axis.
    pub at: f64,
    /// Empty for minor lines.
    pub label: String,
    pub major: bool,
}

/// The rectangle that curves are drawn in, in pixels, and what it shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plot {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub freq: (f64, f64),
    pub level: (f64, f64),
}

/// Share of the height kept free above the highest level, as on the website.
const HEADROOM: f64 = 10.0 / 314.0;

const FREQUENCY_TICKS: [f64; 26] = [
    20.0, 30.0, 40.0, 50.0, 60.0, 80.0, 100.0, 150.0, 200.0, 250.0, 300.0, 400.0, 500.0, 600.0,
    800.0, 1000.0, 1500.0, 2000.0, 3000.0, 4000.0, 5000.0, 6000.0, 8000.0, 10000.0, 15000.0,
    20000.0,
];

impl Plot {
    pub fn x(&self, freq: f64) -> f64 {
        let (low, high) = self.freq;
        self.left + self.width * (freq.max(1e-3) / low).ln() / (high / low).ln()
    }

    pub fn freq_at(&self, x: f64) -> f64 {
        let (low, high) = self.freq;
        low * (high / low).powf((x - self.left) / self.width.max(1.0))
    }

    pub fn y(&self, level: f64) -> f64 {
        self.top + self.height - (level - self.level.0) * self.pixels_per_db()
    }

    pub fn level_at(&self, y: f64) -> f64 {
        self.level.0 + (self.top + self.height - y) / self.pixels_per_db()
    }

    pub fn pixels_per_db(&self) -> f64 {
        (self.height * (1.0 - HEADROOM)).max(1.0) / (self.level.1 - self.level.0)
    }

    /// Pixel positions of a curve. Points far outside the plot are pulled to just past its edge.
    pub fn line(&self, levels: &[f64]) -> Vec<(f64, f64)> {
        let (first, last) = self.visible_range();
        let (above, below) = (self.top - self.height, self.top + 2.0 * self.height);
        grid()[first..last]
            .iter()
            .zip(&levels[first..last])
            .map(|(&f, &v)| (self.x(f), self.y(v).clamp(above, below)))
            .collect()
    }

    /// Grid indices to draw, including one point past each edge.
    pub fn visible_range(&self) -> (usize, usize) {
        let first = grid().partition_point(|&f| f < self.freq.0);
        let last = grid().partition_point(|&f| f <= self.freq.1);
        (first.saturating_sub(1), (last + 1).min(grid().len()))
    }

    pub fn frequency_ticks(&self) -> Vec<Tick> {
        FREQUENCY_TICKS
            .iter()
            .filter(|&&f| f >= self.freq.0 && f <= self.freq.1)
            .map(|&f| Tick {
                at: self.x(f),
                label: if f < 1000.0 {
                    format!("{f}")
                } else {
                    format!("{}k", f / 1000.0)
                },
                major: matches!(f as u32, 20 | 100 | 1000 | 10000 | 20000),
            })
            .collect()
    }

    pub fn level_ticks(&self) -> Vec<Tick> {
        let (low, high) = self.level;
        // A single dB gets its own line only when there is room for it.
        let step = if high - low < 40.0 && self.pixels_per_db() >= 6.0 {
            1
        } else {
            5
        };
        let first = (low / f64::from(step)).ceil() as i32;
        let last = (high / f64::from(step)).floor() as i32;
        (first..=last)
            .map(|n| n * step)
            .map(|db| {
                let major = db % 5 == 0;
                let label = if major { db.to_string() } else { String::new() };
                Tick {
                    at: self.y(f64::from(db)),
                    label,
                    major,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::GRID_LEN;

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

    #[test]
    fn matches_the_website_geometry() {
        let p = plot();
        assert_eq!((p.y(40.0), p.y(80.0)), (324.0, 20.0));
        assert_eq!((p.x(20.0), p.x(20000.0)), (15.0, 785.0));
    }

    #[test]
    fn converts_both_ways() {
        let p = plot();
        assert!((p.freq_at(p.x(1234.0)) - 1234.0).abs() < 1e-6);
        assert!((p.level_at(p.y(57.3)) - 57.3).abs() < 1e-9);
    }

    #[test]
    fn draws_only_what_is_visible() {
        let mut p = plot();
        assert_eq!(p.line(&[60.0; GRID_LEN]).len(), GRID_LEN);
        p.freq = Zoom::Bass.range();
        let line = p.line(&[60.0; GRID_LEN]);
        assert!(line.len() < 220);
        assert!(line[line.len() - 1].0 >= p.left + p.width);
    }

    #[test]
    fn labels_ticks() {
        let p = plot();
        let labels: Vec<String> = p.frequency_ticks().into_iter().map(|t| t.label).collect();
        assert_eq!(labels.first().unwrap(), "20");
        assert!(labels.contains(&"1.5k".to_owned()));
        assert_eq!(p.level_ticks().len(), 9);
        let small = Plot {
            level: Scale::Db20.range(0.0),
            ..p
        };
        assert_eq!(small.level_ticks().len(), 21);
        assert_eq!(small.level_ticks()[0].label, "-10");
    }

    #[test]
    fn reads_scales_from_configs() {
        assert_eq!(Scale::from_config("40db"), Some(Scale::Db40));
        assert_eq!(Scale::from_config("crin"), Some(Scale::Crinacle));
        assert_eq!(Scale::from_config("big"), None);
    }
}
