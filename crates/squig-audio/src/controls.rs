// SPDX-License-Identifier: GPL-3.0-or-later
//! What can be changed and read while a sound plays, from any thread and without waiting.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

const ORDER: Ordering = Ordering::Relaxed;

/// A number that threads share.
struct Shared(AtomicU64);

impl Shared {
    fn new(value: f64) -> Self {
        Self(AtomicU64::new(value.to_bits()))
    }

    fn get(&self) -> f64 {
        f64::from_bits(self.0.load(ORDER))
    }

    fn set(&self, value: f64) {
        self.0.store(value.to_bits(), ORDER);
    }
}

pub struct Controls {
    volume: Shared,
    balance: Shared,
    /// Where the tone should go.
    wanted: Shared,
    low: Shared,
    high: Shared,
    sweep: AtomicBool,
    stop: AtomicBool,
    /// Where a file should go on, and how often this was asked for.
    seek: Shared,
    seeks: AtomicU32,

    frequency: Shared,
    position: Shared,
    duration: Shared,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            volume: Shared::new(0.125),
            balance: Shared::new(0.0),
            wanted: Shared::new(1000.0),
            low: Shared::new(20.0),
            high: Shared::new(20000.0),
            sweep: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            seek: Shared::new(0.0),
            seeks: AtomicU32::new(0),
            frequency: Shared::new(1000.0),
            position: Shared::new(0.0),
            duration: Shared::new(0.0),
        }
    }
}

impl Controls {
    /// `volume` goes from 0 to 1. A positive `balance` makes the right side louder by that many dB.
    pub fn set_level(&self, volume: f64, balance: f64) {
        self.volume.set(volume.clamp(0.0, 1.0));
        self.balance.set(balance.clamp(-10.0, 10.0));
    }

    /// Lets the tone glide to a frequency, or up and down through a range.
    pub fn set_tone(&self, frequency: f64, (low, high): (f64, f64), sweep: bool) {
        self.wanted.set(frequency);
        self.low.set(low.min(high));
        self.high.set(high.max(low));
        self.sweep.store(sweep, ORDER);
    }

    /// Fades out. The speaker is done shortly after.
    pub fn stop(&self) {
        self.stop.store(true, ORDER);
    }

    /// Goes to another place in a file, in seconds.
    pub fn seek(&self, seconds: f64) {
        self.seek.set(seconds.max(0.0));
        self.seeks.fetch_add(1, Ordering::Release);
    }

    /// The frequency that the tone has now.
    pub fn frequency(&self) -> f64 {
        self.frequency.get()
    }

    /// Place in the file, in seconds.
    pub fn position(&self) -> f64 {
        self.position.get()
    }

    /// Length of the file in seconds. 0 if it is not known.
    pub fn duration(&self) -> f64 {
        self.duration.get()
    }

    pub(crate) fn is_stopping(&self) -> bool {
        self.stop.load(ORDER)
    }

    /// Factors for the left and the right side. The balance lowers one side instead of raising the other, so that
    /// nothing gets louder than the volume allows.
    pub(crate) fn gains(&self) -> [f64; 2] {
        let (volume, balance) = (self.volume.get(), self.balance.get());
        let lower = |db: f64| volume * 10_f64.powf(db.min(0.0) / 20.0);
        [lower(-balance), lower(balance)]
    }

    pub(crate) fn wanted(&self) -> f64 {
        self.wanted.get()
    }

    pub(crate) fn sweep(&self) -> Option<(f64, f64)> {
        let range = (self.low.get(), self.high.get());
        self.sweep.load(ORDER).then_some(range)
    }

    pub(crate) fn seeks(&self) -> (u32, f64) {
        (self.seeks.load(Ordering::Acquire), self.seek.get())
    }

    pub(crate) fn report_frequency(&self, frequency: f64) {
        self.frequency.set(frequency);
    }

    pub(crate) fn report_position(&self, seconds: f64) {
        self.position.set(seconds);
    }

    pub(crate) fn report_duration(&self, seconds: f64) {
        self.duration.set(seconds);
    }
}
