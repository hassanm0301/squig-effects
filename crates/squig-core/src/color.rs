// SPDX-License-Identifier: GPL-3.0-or-later
//! Curve colours, computed as on the website so that a graph looks familiar.

use std::f64::consts::{PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }
}

/// Colour of a curve.
///
/// `id` counts headphones up from 0. Targets have negative numbers. `side` is -1 for left, 1 for right
/// and 0 for an average.
pub fn curve_color(id: i32, side: f64) -> Rgb {
    let p1 = 1.1673039782614187;
    let (p2, p3) = (p1 * p1, p1 * p1 * p1);
    let is_target = id < 0;
    let id = f64::from(id);
    let mut i = id / p3 + 0.76;
    if is_target {
        return hcl(360.0 * (1.0 - (-i) % 1.0), 5.0, 66.0);
    }
    let t = side / 32.0;
    let j = id / p2 + 0.79;
    let turn = TAU * i;
    i += (turn - 0.3).cos() / 24.0 + (6.0 * turn).cos() / 32.0;
    let s = (TAU * i).sin();
    hcl(
        360.0 * ((i + t / p2) % 1.0) + side * 30.0,
        88.0 + 30.0 * (j % 1.0 + 1.3 * s - t / p3),
        64.0,
    )
}

/// CIE LCh (D50) to sRGB.
fn hcl(hue: f64, chroma: f64, luminance: f64) -> Rgb {
    let hue = hue * PI / 180.0;
    let y = (luminance + 16.0) / 116.0;
    let cube = |t: f64| {
        const LIMIT: f64 = 6.0 / 29.0;
        if t > LIMIT {
            t * t * t
        } else {
            3.0 * LIMIT * LIMIT * (t - 4.0 / 29.0)
        }
    };
    let x = 0.96422 * cube(y + hue.cos() * chroma / 500.0);
    let z = 0.82521 * cube(y - hue.sin() * chroma / 200.0);
    let y = cube(y);
    let channel = |v: f64| {
        let v = if v <= 0.0031308 {
            12.92 * v
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        (255.0 * v).round().clamp(0.0, 255.0) as u8
    };
    Rgb(
        channel(3.1338561 * x - 1.6168667 * y - 0.4906146 * z),
        channel(-0.9787684 * x + 1.9161415 * y + 0.0334540 * z),
        channel(0.0719453 * x - 0.2289914 * y + 1.4052427 * z),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_are_grey() {
        let Rgb(r, g, b) = curve_color(-1, 0.0);
        assert!(r.abs_diff(g) < 20 && g.abs_diff(b) < 20);
    }
}
