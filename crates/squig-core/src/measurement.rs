// SPDX-License-Identifier: GPL-3.0-or-later
//! Reading measurement text files.

use crate::curve::Curve;
use crate::grid::grid;
use thiserror::Error;

/// Larger files are refused.
pub const MAX_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum MeasurementError {
    #[error("{name} is larger than 8 MB")]
    TooLarge { name: String },
    #[error("{name} has only {rows} usable rows")]
    TooFewRows { name: String, rows: usize },
}

/// Pairs of frequency and level, sorted by frequency.
#[derive(Debug, Clone, PartialEq)]
pub struct Measurement {
    points: Vec<(f64, f64)>,
}

impl Measurement {
    /// Parses a measurement file. `name` is only used in error messages.
    pub fn parse(name: &str, bytes: &[u8]) -> Result<Self, MeasurementError> {
        if bytes.len() > MAX_BYTES {
            return Err(MeasurementError::TooLarge {
                name: name.to_owned(),
            });
        }
        let text = String::from_utf8_lossy(bytes);
        let mut points: Vec<(f64, f64)> = text
            .trim_start_matches('\u{feff}')
            .split(['\r', '\n'])
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('*'))
            .filter_map(parse_row)
            .collect();
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        points.dedup_by(|b, a| a.0 == b.0);
        if points.len() < 2 {
            return Err(MeasurementError::TooFewRows {
                name: name.to_owned(),
                rows: points.len(),
            });
        }
        Ok(Self { points })
    }

    pub fn points(&self) -> &[(f64, f64)] {
        &self.points
    }

    /// Puts the measurement on the common grid. This is the *raw* curve.
    pub fn to_curve(&self) -> Curve {
        Curve::new(interpolate(grid(), &self.points))
    }
}

fn parse_row(line: &str) -> Option<(f64, f64)> {
    let mut cells = line
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .filter(|cell| !cell.is_empty())
        .map(|cell| cell.parse::<f64>().ok().filter(|v| v.is_finite()));
    Some((cells.next()??, cells.next()??))
}

/// Linear interpolation that holds the first and last value outside the measured range.
/// `freqs` must be ascending.
pub(crate) fn interpolate(freqs: &[f64], points: &[(f64, f64)]) -> Vec<f64> {
    let Some(&(_, last)) = points.last() else {
        return vec![0.0; freqs.len()];
    };
    let mut i = 0;
    freqs
        .iter()
        .map(|&f| {
            while i + 1 < points.len() {
                let ((f0, v0), (f1, v1)) = (points[i], points[i + 1]);
                if i == 0 && f < f0 {
                    return v0;
                }
                if f >= f0 && f < f1 {
                    return v0 + (v1 - v0) * (f - f0) / (f1 - f0);
                }
                i += 1;
            }
            last
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn points(text: &str) -> Vec<(f64, f64)> {
        Measurement::parse("test", text.as_bytes()).unwrap().points
    }

    #[test]
    fn reads_common_layouts() {
        let expected = vec![(20.0, 80.5), (30.0, -81.0)];
        assert_eq!(points("20 80.5\n30 -81"), expected);
        assert_eq!(points("20\t80.5\t0\r\n30\t-81\t12\r\n"), expected);
        assert_eq!(points("Freq,SPL\r20,80.5\r30,-81\r"), expected);
        assert_eq!(points("\u{feff}* REW\n\n 20; 80.5\n 30 ;-81 "), expected);
        assert_eq!(points("20, 80.5, 0\n30.000 , -8.1e1"), expected);
    }

    #[test]
    fn sorts_and_drops_duplicates() {
        assert_eq!(
            points("30 1\n20 2\n20 3\n10 4"),
            vec![(10.0, 4.0), (20.0, 2.0), (30.0, 1.0)]
        );
    }

    #[test]
    fn skips_rows_without_two_numbers() {
        assert_eq!(
            points("20 1\n30 NaN\n40\n50 x\n60 2"),
            vec![(20.0, 1.0), (60.0, 2.0)]
        );
    }

    #[test]
    fn survives_other_encodings() {
        let text = b"* caf\xe9\n20 1\n30 2".as_slice();
        assert_eq!(Measurement::parse("x", text).unwrap().points.len(), 2);
    }

    #[test]
    fn reports_unusable_files() {
        assert_eq!(
            Measurement::parse("A L", b"<html></html>"),
            Err(MeasurementError::TooFewRows {
                name: "A L".into(),
                rows: 0
            })
        );
        assert!(matches!(
            Measurement::parse("A L", &vec![b' '; MAX_BYTES + 1]),
            Err(MeasurementError::TooLarge { .. })
        ));
    }

    proptest! {
        #[test]
        fn never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
            let _ = Measurement::parse("fuzz", &bytes);
        }

        #[test]
        fn stays_within_the_measured_levels(
            rows in proptest::collection::vec((1.0f64..30000.0, -100.0f64..150.0), 2..80)
        ) {
            let text: String = rows.iter().map(|(f, v)| format!("{f} {v}\n")).collect();
            if let Ok(m) = Measurement::parse("p", text.as_bytes()) {
                let low = m.points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
                let high = m.points.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
                for v in m.to_curve().levels() {
                    prop_assert!(*v >= low - 1e-9 && *v <= high + 1e-9);
                }
            }
        }
    }
}
