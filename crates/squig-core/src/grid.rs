// SPDX-License-Identifier: GPL-3.0-or-later
//! The frequency grid that every curve is drawn on: 48 points per octave from 20 Hz.

use std::sync::LazyLock;

/// Number of points on the grid.
pub const GRID_LEN: usize = 480;

static GRID: LazyLock<Vec<f64>> = LazyLock::new(|| {
    let step = 2f64.powf(1.0 / 48.0);
    let mut grid = vec![20.0];
    let mut last = 20.0;
    while last < 20000.0 {
        last *= step;
        grid.push(last);
    }
    grid
});

/// The grid's frequencies in Hz, ascending.
pub fn grid() -> &'static [f64] {
    &GRID
}

/// Index of the first grid point above `freq`, never past the last point.
pub fn index_above(freq: f64) -> usize {
    grid()[..GRID_LEN - 1].partition_point(|&f| f <= freq)
}

/// Index of the grid point closest to `freq` on a log scale.
pub fn nearest_index(freq: f64) -> usize {
    let steps = 48.0 * (freq.max(1.0) / 20.0).log2();
    (steps.round().max(0.0) as usize).min(GRID_LEN - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_the_audible_range() {
        assert_eq!(grid().len(), GRID_LEN);
        assert_eq!(grid()[0], 20.0);
        assert!(grid()[GRID_LEN - 1] >= 20000.0);
        assert!(grid()[GRID_LEN - 2] < 20000.0);
    }

    #[test]
    fn finds_indices() {
        assert_eq!(index_above(10.0), 0);
        assert_eq!(index_above(20.0), 1);
        assert_eq!(index_above(1e6), GRID_LEN - 1);
        assert_eq!(nearest_index(0.0), 0);
        assert_eq!(nearest_index(40.0), 48);
        assert_eq!(nearest_index(1e6), GRID_LEN - 1);
    }
}
