// SPDX-License-Identifier: GPL-3.0-or-later
//! The website's smoothing: a penalised spline on log frequency, stronger in the bass.

use crate::curve::Curve;
use crate::grid::{GRID_LEN, grid};

pub const DEFAULT_LEVEL: f64 = 5.0;

/// Everything that can be computed once per smoothing setting.
#[derive(Debug, Clone)]
pub struct Smoother {
    parts: Option<Parts>,
}

#[derive(Debug, Clone)]
struct Parts {
    /// Second-derivative operator, by diagonal.
    g: [Vec<f64>; 3],
    /// LDL decomposition: the diagonal and two lower diagonals.
    diagonal: Vec<f64>,
    lower1: Vec<f64>,
    lower2: Vec<f64>,
    /// Squared penalty weights.
    weight: Vec<f64>,
}

impl Smoother {
    /// `level` is the user's setting (0 turns smoothing off), `scale` comes from the repo.
    pub fn new(level: f64, scale: f64) -> Self {
        let strength = level * 0.01 * scale;
        let parts = (strength > 0.0 && strength.is_finite()).then(|| Parts::new(strength));
        Self { parts }
    }

    pub fn apply(&self, curve: &Curve) -> Curve {
        match &self.parts {
            Some(parts) => Curve::new(parts.solve(curve.levels())),
            None => curve.clone(),
        }
    }
}

impl Parts {
    fn new(strength: f64) -> Self {
        let x: Vec<f64> = grid().iter().map(|f| f.ln()).collect();
        let h: Vec<f64> = x.windows(2).map(|w| w[1] - w[0]).collect();
        let inverse: Vec<f64> = h.iter().map(|d| 1.0 / d).collect();
        let n = GRID_LEN - 2;

        let g = [
            inverse[..n].to_vec(),
            inverse.windows(2).map(|w| -(w[0] + w[1])).collect(),
            inverse[1..].to_vec(),
        ];
        let weight_root: Vec<f64> = (0..GRID_LEN)
            .map(|i| strength * (1.0 / 80f64).powf((i as f64 / GRID_LEN as f64).powi(2)))
            .collect();
        let weighted: Vec<Vec<f64>> = g
            .iter()
            .enumerate()
            .map(|(j, row)| {
                row.iter()
                    .enumerate()
                    .map(|(i, e)| e * weight_root[i + j])
                    .collect()
            })
            .collect();

        // The banded matrix to decompose: its diagonal and two diagonals below.
        let mut m = [
            h.windows(2)
                .map(|w| 2.0 * (w[0] / 6.0 + w[1] / 6.0))
                .collect::<Vec<_>>(),
            h[1..n].iter().map(|d| d / 6.0).collect(),
            vec![0.0; n - 2],
        ];
        for k in 0..3 {
            for i in 0..3 - k {
                for j in 0..n - k {
                    m[k][j] += weighted[i][k + j] * weighted[i + k][j];
                }
            }
        }

        let (mut diagonal, mut lower1, mut lower2) = (
            Vec::with_capacity(n),
            Vec::with_capacity(n),
            Vec::with_capacity(n),
        );
        for j in 0..n {
            let mut d = m[0][j];
            let mut l1 = m[1].get(j).copied().unwrap_or(0.0);
            if j >= 1 {
                let p: f64 = diagonal[j - 1] * lower1[j - 1];
                d -= p * lower1[j - 1];
                l1 -= p * lower2[j - 1];
            }
            if j >= 2 {
                d -= diagonal[j - 2] * lower2[j - 2] * lower2[j - 2];
            }
            diagonal.push(d);
            lower1.push(l1 / d);
            lower2.push(m[2].get(j).copied().unwrap_or(0.0) / d);
        }
        let weight = weight_root.iter().map(|w| w * w).collect();
        Self {
            g,
            diagonal,
            lower1,
            lower2,
            weight,
        }
    }

    fn solve(&self, y: &[f64]) -> Vec<f64> {
        let n = GRID_LEN - 2;
        let mut z: Vec<f64> = (0..n)
            .map(|i| (0..3).map(|j| self.g[j][i] * y[i + j]).sum())
            .collect();
        for i in 0..n {
            let value = z[i];
            if i + 1 < n {
                z[i + 1] -= self.lower1[i] * value;
            }
            if i + 2 < n {
                z[i + 2] -= self.lower2[i] * value;
            }
            z[i] /= self.diagonal[i];
        }
        for i in (0..n).rev() {
            let value = z[i];
            if i >= 1 {
                z[i - 1] -= self.lower1[i - 1] * value;
            }
            if i >= 2 {
                z[i - 2] -= self.lower2[i - 2] * value;
            }
        }
        let mut result = y.to_vec();
        for (j, row) in self.g.iter().enumerate() {
            for (i, e) in row.iter().enumerate() {
                result[i + j] -= e * self.weight[i + j] * z[i];
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_zero_changes_nothing() {
        let curve = Curve::flat(1.0).map(|f, _| (f / 100.0).sin());
        assert_eq!(Smoother::new(0.0, 1.0).apply(&curve), curve);
    }

    #[test]
    fn keeps_straight_lines() {
        let line = Curve::flat(0.0).map(|f, _| 3.0 * f.ln() - 7.0);
        let smooth = Smoother::new(DEFAULT_LEVEL, 1.0).apply(&line);
        for (a, b) in line.levels().iter().zip(smooth.levels()) {
            assert!((a - b).abs() < 1e-6);
        }
    }

    #[test]
    fn removes_ripple() {
        let ripple = Curve::new(
            (0..GRID_LEN)
                .map(|i| if i % 2 == 0 { 1.0 } else { -1.0 })
                .collect(),
        );
        let smooth = Smoother::new(DEFAULT_LEVEL, 1.0).apply(&ripple);
        assert!(smooth.levels()[10..200].iter().all(|v| v.abs() < 0.1));
    }
}
