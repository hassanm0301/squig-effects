// SPDX-License-Identifier: GPL-3.0-or-later
//! Makes the samples of a sound, at the right level and without clicks.

use crate::controls::Controls;
use crate::file::Track;
use crate::noise::PinkNoise;
use crate::tone::Tone;
use crate::{AudioError, RATE};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// Seconds in which a sound comes in and goes away.
const FADE_IN: f64 = 0.2;
const FADE_OUT: f64 = 0.05;
/// Seconds in which a new volume is nearly reached.
const FOLLOW: f64 = 0.02;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sound {
    Tone,
    Noise,
    File(PathBuf),
}

enum Source {
    Tone(Tone),
    Noise(PinkNoise),
    File(Track),
}

pub struct Mixer {
    rate: u32,
    source: Source,
    controls: Arc<Controls>,
    fade: f64,
    gains: [f64; 2],
}

impl Mixer {
    pub fn new(sound: &Sound, controls: Arc<Controls>) -> Result<Self, AudioError> {
        let source = match sound {
            Sound::Tone => Source::Tone(Tone::new(RATE, &controls)),
            Sound::Noise => {
                let now = SystemTime::now().duration_since(UNIX_EPOCH);
                let seed = now.map_or(1, |time| u64::from(time.subsec_nanos()));
                Source::Noise(PinkNoise::new(RATE, seed))
            }
            Sound::File(path) => Source::File(Track::open(path, &controls)?),
        };
        Ok(Self {
            rate: match &source {
                Source::File(track) => track.rate,
                _ => RATE,
            },
            source,
            gains: controls.gains(),
            controls,
            fade: 0.0,
        })
    }

    /// Frames per second.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Fills a buffer with pairs of left and right. Returns how many pairs there are; 0 means that the sound is
    /// over.
    pub fn fill(&mut self, buffer: &mut [f32]) -> usize {
        let rate = f64::from(self.rate);
        let (gains, stopping) = (self.controls.gains(), self.controls.is_stopping());
        let fade = if stopping {
            -1.0 / (FADE_OUT * rate)
        } else {
            1.0 / (FADE_IN * rate)
        };
        let restarted = match &mut self.source {
            Source::Tone(tone) => {
                tone.follow(&self.controls);
                false
            }
            Source::Noise(_) => false,
            Source::File(track) => track.follow(&self.controls),
        };
        if restarted {
            self.fade = 0.0;
        }
        let mut count = 0;
        for pair in buffer.as_chunks_mut::<2>().0 {
            self.fade = (self.fade + fade).min(1.0);
            if self.fade <= 0.0 {
                break;
            }
            let sample = match &mut self.source {
                Source::Tone(tone) => Some([tone.next(); 2]),
                Source::Noise(noise) => Some([noise.next(); 2]),
                Source::File(track) => track.next(),
            };
            let Some(sample) = sample else {
                break;
            };
            for side in 0..2 {
                self.gains[side] += (gains[side] - self.gains[side]) / (FOLLOW * rate);
                pair[side] = (sample[side] * self.gains[side] * self.fade) as f32;
            }
            count += 1;
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mixer(sound: &Sound) -> (Arc<Controls>, Mixer) {
        let controls = Arc::new(Controls::default());
        let mixer = Mixer::new(sound, Arc::clone(&controls)).unwrap();
        (controls, mixer)
    }

    /// Plays for some milliseconds.
    fn listen(mixer: &mut Mixer, milliseconds: usize) -> Vec<[f32; 2]> {
        let frames = mixer.rate() as usize * milliseconds / 1000;
        let mut buffer = vec![0.0; frames * 2];
        let mut count = 0;
        // Sound systems ask for small parts.
        for part in buffer.chunks_mut(512) {
            count += mixer.fill(part);
        }
        buffer.truncate(count * 2);
        buffer.as_chunks().0.to_vec()
    }

    fn peak(samples: &[[f32; 2]], side: usize) -> f32 {
        samples.iter().map(|s| s[side].abs()).fold(0.0, f32::max)
    }

    /// Frequency by counting how often the wave goes up through zero.
    fn frequency(samples: &[[f32; 2]]) -> f64 {
        let ups = samples
            .windows(2)
            .filter(|w| w[0][0] < 0.0 && w[1][0] >= 0.0);
        ups.count() as f64 * f64::from(RATE) / samples.len() as f64
    }

    fn largest_step(samples: &[[f32; 2]]) -> f32 {
        let steps = samples.windows(2).map(|w| (w[1][0] - w[0][0]).abs());
        steps.fold(0.0, f32::max)
    }

    #[test]
    fn fades_in_and_out() {
        let (controls, mut mixer) = mixer(&Sound::Tone);
        let start = listen(&mut mixer, 10);
        assert!(peak(&start, 0) < 0.125 * 0.06);
        let middle = listen(&mut mixer, 100);
        assert!((0.04..0.08).contains(&peak(&middle, 0)));
        listen(&mut mixer, 200);
        assert!((peak(&listen(&mut mixer, 100), 0) - 0.125).abs() < 0.001);
        controls.stop();
        let end = listen(&mut mixer, 500);
        // The rest of the buffer in which it was stopped is still loud.
        assert!((RATE as usize / 25..RATE as usize / 15).contains(&end.len()));
        assert!(peak(&end[end.len() - 20..], 0) < 0.002);
        assert_eq!(mixer.fill(&mut [0.0; 64]), 0);
    }

    #[test]
    fn a_sound_that_is_stopped_at_once_makes_no_noise() {
        let (controls, mut mixer) = mixer(&Sound::Noise);
        controls.stop();
        assert_eq!(mixer.fill(&mut [0.0; 64]), 0);
    }

    #[test]
    fn follows_volume_and_balance_without_clicks() {
        let (controls, mut mixer) = mixer(&Sound::Tone);
        listen(&mut mixer, 300);
        controls.set_level(0.5, 6.0);
        let change = listen(&mut mixer, 200);
        // A 1 kHz wave at this level never makes larger steps than this.
        assert!(largest_step(&change) < 0.5 * 0.14);
        let after = listen(&mut mixer, 100);
        assert!((peak(&after, 1) - 0.5).abs() < 0.001);
        assert!((peak(&after, 0) - 0.5 * 10_f32.powf(-6.0 / 20.0)).abs() < 0.001);
        // Never louder than the volume, whatever is asked for.
        controls.set_level(7.0, -99.0);
        let loud = listen(&mut mixer, 300);
        assert!(peak(&loud, 0) <= 1.0);
        assert!((peak(&loud[9600..], 1) - 10_f32.powf(-0.5)).abs() < 0.001);
    }

    #[test]
    fn glides_to_a_new_frequency() {
        let (controls, mut mixer) = mixer(&Sound::Tone);
        assert!((frequency(&listen(&mut mixer, 500)) - 1000.0).abs() < 5.0);
        controls.set_tone(250.0, (20.0, 20000.0), false);
        let glide = listen(&mut mixer, 200);
        assert!((400.0..900.0).contains(&frequency(&glide)));
        assert!(largest_step(&glide) < 0.125 * 0.14);
        listen(&mut mixer, 1500);
        assert!((frequency(&listen(&mut mixer, 1000)) - 250.0).abs() < 2.0);
        assert!((controls.frequency() - 250.0).abs() < 1.0);
    }

    #[test]
    fn sweeps_up_and_down() {
        let (controls, mut mixer) = mixer(&Sound::Tone);
        controls.set_tone(1000.0, (500.0, 2000.0), true);
        let mut heard = Vec::new();
        for _ in 0..50 {
            listen(&mut mixer, 100);
            heard.push(controls.frequency());
        }
        // One octave up, two down and one up again.
        assert!((heard[9] - 2000.0).abs() < 60.0, "{heard:?}");
        assert!((heard[29] - 500.0).abs() < 20.0, "{heard:?}");
        assert!((heard[39] - 1000.0).abs() < 40.0, "{heard:?}");
        assert!(heard.iter().all(|f| (499.0..2001.0).contains(f)));
    }
}
