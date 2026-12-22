// SPDX-License-Identifier: GPL-3.0-or-later
//! Pink noise: every octave is equally loud.

use std::f64::consts::TAU;

/// The level of the noise. Its peaks are about four times as high.
const RMS: f64 = 0.2;
/// A pole at every `STEP`th multiple of `LOWEST`, with a zero in the middle, falls by 3 dB per octave.
/// From 20 Hz to 20 kHz it stays within 0.2 dB of that.
const LOWEST: f64 = 3.7;
const STEP: f64 = 3.0;
/// Takes back what digital filters add close to half the sample rate.
const TOP: f64 = 0.12;

/// One pole and one zero.
#[derive(Clone)]
struct Stage {
    pole: f64,
    zero: f64,
    input: f64,
    output: f64,
}

impl Stage {
    fn next(&mut self, input: f64) -> f64 {
        self.output = input - self.zero * self.input + self.pole * self.output;
        self.input = input;
        self.output
    }
}

pub struct PinkNoise {
    stages: Vec<Stage>,
    gain: f64,
    random: u64,
}

impl PinkNoise {
    pub fn new(rate: u32, seed: u64) -> Self {
        let rate = f64::from(rate);
        let place = |freq: f64| (-TAU * freq / rate).exp();
        let poles = std::iter::successors(Some(LOWEST), |freq| Some(freq * STEP));
        let mut stages: Vec<Stage> = poles
            .take_while(|freq| *freq < rate / 2.0)
            .map(|freq| Stage {
                pole: place(freq),
                zero: place(freq * STEP.sqrt()),
                input: 0.0,
                output: 0.0,
            })
            .collect();
        stages.push(Stage {
            pole: 0.0,
            zero: -TOP,
            input: 0.0,
            output: 0.0,
        });
        // White noise with a level of 1 comes out with the level of the filter's answer to a single click.
        let mut filter = stages.clone();
        let energy: f64 = (0..rate as usize)
            .map(|n| {
                let click = if n == 0 { 1.0 } else { 0.0 };
                run(&mut filter, click).powi(2)
            })
            .sum();
        Self {
            stages,
            gain: RMS / energy.sqrt(),
            random: seed | 1,
        }
    }

    pub fn next(&mut self) -> f64 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        // Evenly spread between -√3 and √3, which has a level of 1.
        let white = (self.random >> 11) as f64 / (1_u64 << 53) as f64;
        let white = (2.0 * white - 1.0) * 3_f64.sqrt();
        (self.gain * run(&mut self.stages, white)).clamp(-1.0, 1.0)
    }
}

fn run(stages: &mut [Stage], input: f64) -> f64 {
    stages.iter_mut().fold(input, |x, stage| stage.next(x))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RATE;

    /// Level around a frequency, measured by comparing with many tones in one octave.
    fn octave(samples: &[f64], rate: f64, center: f64) -> f64 {
        const TONES: i32 = 24;
        let part = 4096;
        let mut power = 0.0;
        for n in 0..TONES {
            let freq = center * 2_f64.powf(f64::from(n) / f64::from(TONES) - 0.5);
            // The density is weighted with the frequency, since octaves get wider.
            let density: f64 = samples
                .chunks_exact(part)
                .map(|chunk| {
                    let (mut re, mut im) = (0.0, 0.0);
                    for (i, x) in chunk.iter().enumerate() {
                        let window = 0.5 - 0.5 * (TAU * i as f64 / part as f64).cos();
                        let angle = TAU * freq * i as f64 / rate;
                        re += window * x * angle.cos();
                        im += window * x * angle.sin();
                    }
                    re * re + im * im
                })
                .sum();
            power += density * freq;
        }
        10.0 * power.log10()
    }

    #[test]
    fn all_octaves_are_equally_loud() {
        let mut noise = PinkNoise::new(RATE, 7);
        let samples: Vec<f64> = (0..RATE as usize * 8).map(|_| noise.next()).collect();
        let levels = [125.0, 500.0, 2000.0, 8000.0, 14000.0];
        let levels = levels.map(|center| octave(&samples, f64::from(RATE), center));
        for level in levels {
            assert!((level - levels[2]).abs() < 0.6, "{levels:?}");
        }
        let power = samples.iter().map(|x| x * x).sum::<f64>() / samples.len() as f64;
        assert!((power.sqrt() / RMS - 1.0).abs() < 0.15, "{}", power.sqrt());
    }
}
