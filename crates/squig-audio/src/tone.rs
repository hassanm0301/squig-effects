// SPDX-License-Identifier: GPL-3.0-or-later
//! A sine tone that glides between frequencies.

use crate::controls::Controls;
use std::f64::consts::TAU;

/// The tone gets this many seconds to come near a new frequency.
const GLIDE: f64 = 0.2;
/// Speed of a sweep: ten seconds for everything that people can hear.
const OCTAVES_PER_SECOND: f64 = 1.0;

pub struct Tone {
    rate: f64,
    phase: f64,
    /// Logarithm of the frequency, because that is how pitch is heard.
    pitch: f64,
    falling: bool,
    wanted: f64,
    sweep: Option<(f64, f64)>,
}

impl Tone {
    pub fn new(rate: u32, controls: &Controls) -> Self {
        let pitch = controls.wanted().log2();
        Self {
            rate: f64::from(rate),
            phase: 0.0,
            pitch,
            falling: false,
            wanted: pitch,
            sweep: None,
        }
    }

    pub fn follow(&mut self, controls: &Controls) {
        self.wanted = controls.wanted().log2();
        self.sweep = controls.sweep().map(|(a, b)| (a.log2(), b.log2()));
        controls.report_frequency(self.pitch.exp2());
    }

    pub fn next(&mut self) -> f64 {
        match self.sweep {
            Some((low, high)) => {
                let step = OCTAVES_PER_SECOND / self.rate;
                self.pitch += if self.falling { -step } else { step };
                if self.pitch >= high {
                    self.falling = true;
                } else if self.pitch <= low {
                    self.falling = false;
                }
            }
            None => self.pitch += (self.wanted - self.pitch) / (GLIDE * self.rate),
        }
        self.phase = (self.phase + self.pitch.exp2() / self.rate).fract();
        (TAU * self.phase).sin()
    }
}
