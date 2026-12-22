// SPDX-License-Identifier: GPL-3.0-or-later
//! Playing a tone, noise or a file to hear what an EQ does.

use crate::action::{Action, SoundKind};
use crate::equalize::local_path;
use crate::session::{Event, Session, Tone};
use crate::text::Text;
use serde_json::{Value, json};
use squig_audio::{AudioError, Controls, Mixer, Sound};
use std::path::PathBuf;
use std::sync::Arc;

/// What people can hear.
const RANGE: (f64, f64) = (20.0, 20000.0);

pub(crate) struct Listening {
    kind: SoundKind,
    file: Option<PathBuf>,
    frequency: f64,
    /// Ends of the tone's slider and of a sweep.
    range: (f64, f64),
    sweep: bool,
    volume: f64,
    balance: f64,
    /// The sound that plays, with a number of its own.
    playing: Option<(u32, Arc<Controls>)>,
}

impl Default for Listening {
    fn default() -> Self {
        Self {
            kind: SoundKind::Tone,
            file: None,
            frequency: 1000.0,
            range: RANGE,
            sweep: false,
            // Quiet at first, because nobody knows how loud the system is.
            volume: 0.125,
            balance: 0.0,
            playing: None,
        }
    }
}

impl Listening {
    fn sound(&self) -> Option<Sound> {
        match self.kind {
            SoundKind::Tone => Some(Sound::Tone),
            SoundKind::Noise => Some(Sound::Noise),
            SoundKind::File => self.file.clone().map(Sound::File),
        }
    }

    /// Tells the sound that plays what was changed.
    fn update(&self) {
        if let Some((_, controls)) = &self.playing {
            controls.set_level(self.volume, self.balance);
            controls.set_tone(self.frequency, self.range, self.sweep);
        }
    }

    pub fn view(&self) -> Value {
        let file = self.file.as_ref().and_then(|file| file.file_name());
        json!({
            "kind": self.kind,
            "playing": self.playing.is_some(),
            "ready": self.sound().is_some(),
            "file": file.map(|name| name.to_string_lossy()),
            "frequency": self.frequency,
            "from": self.range.0,
            "to": self.range.1,
            "sweep": self.sweep,
            "volume": self.volume,
            "balance": self.balance,
        })
    }
}

impl Session {
    pub(crate) fn listen(&mut self, action: Action) {
        let listening = &mut self.listening;
        match action {
            Action::PlaySound => self.play_sound(),
            Action::StopSound => self.stop_sound(),
            Action::Sound { kind, file } => {
                if let Some(file) = file {
                    listening.file = Some(local_path(&file));
                }
                listening.kind = kind;
                // The new sound takes over at once.
                if listening.playing.is_some() {
                    self.stop_sound();
                    self.play_sound();
                }
            }
            Action::SoundLevel { volume, balance } => {
                let finite = |value: Option<f64>| value.filter(|v| v.is_finite());
                if let Some(volume) = finite(volume) {
                    listening.volume = volume.clamp(0.0, 1.0);
                }
                if let Some(balance) = finite(balance) {
                    listening.balance = balance.clamp(-10.0, 10.0);
                }
                listening.update();
            }
            Action::Tone {
                frequency,
                from,
                to,
                sweep,
            } => {
                let limit = |f: f64| f.clamp(RANGE.0, RANGE.1);
                let finite = |value: Option<f64>| value.filter(|v| v.is_finite()).map(limit);
                let (low, high) = listening.range;
                // An end that passes the other one takes it along.
                listening.range = match (finite(from), finite(to)) {
                    (Some(from), None) => (from, high.max(from)),
                    (None, Some(to)) => (low.min(to), to),
                    (from, to) => (from.unwrap_or(low), to.unwrap_or(high)),
                };
                if let Some(frequency) = finite(frequency) {
                    listening.frequency = frequency;
                    listening.sweep = false;
                } else if listening.sweep
                    && sweep == Some(false)
                    && let Some((_, controls)) = &listening.playing
                {
                    // The tone stays where the sweep has brought it.
                    listening.frequency = controls.frequency().round();
                }
                listening.sweep = sweep.unwrap_or(listening.sweep);
                let (low, high) = listening.range;
                listening.frequency = listening.frequency.clamp(low, high);
                listening.update();
            }
            Action::SeekSound { seconds } => {
                if let Some((_, controls)) = &listening.playing
                    && seconds.is_finite()
                {
                    controls.seek(seconds);
                }
            }
            _ => {}
        }
    }

    fn play_sound(&mut self) {
        self.stop_sound();
        let Some(sound) = self.listening.sound() else {
            return;
        };
        let number = self.number();
        let controls = Arc::new(Controls::default());
        self.listening.playing = Some((number, Arc::clone(&controls)));
        self.listening.update();
        let (speaker, post) = (self.speaker, Arc::clone(&self.post));
        // This takes as long as the sound, so it does not count as work to wait for.
        std::thread::spawn(move || {
            let result = Mixer::new(&sound, controls).and_then(speaker);
            post(Event::new(move |session| {
                session.sound_ended(number, result);
            }));
        });
    }

    pub(crate) fn stop_sound(&mut self) {
        if let Some((_, controls)) = self.listening.playing.take() {
            controls.stop();
        }
    }

    fn sound_ended(&mut self, number: u32, result: Result<(), AudioError>) {
        let playing = &mut self.listening.playing;
        if playing.as_ref().is_some_and(|(n, _)| *n == number) {
            *playing = None;
            if let Err(error) = result {
                self.say(Tone::Error, Text::from(&error));
            }
        }
    }

    /// Where the sound is now, as JSON: the frequency of the tone, or the place in the file and its length in
    /// seconds. Empty if nothing plays.
    pub fn sound(&self) -> String {
        let playing = self.listening.playing.as_ref();
        let place = playing.map(|(_, controls)| {
            json!({
                "frequency": controls.frequency(),
                "position": controls.position(),
                "duration": controls.duration(),
            })
        });
        place.map(|place| place.to_string()).unwrap_or_default()
    }
}
