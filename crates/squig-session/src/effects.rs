// SPDX-License-Identifier: GPL-3.0-or-later
//! The thread that talks to EasyEffects. One request at a time, in order.

use serde::Serialize;
use squig_easyfx::{EasyEffects, EasyFxError, EqSettings, Preview};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

type Work = Box<dyn FnOnce(&EasyEffects, &mut Option<Preview>) + Send>;

/// Shortest time between two updates of the live preview.
const UPDATE_EVERY: Duration = Duration::from_millis(40);

/// What the bottom bar shows.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Condition {
    #[default]
    Unknown,
    Missing,
    Flatpak,
    TooOld {
        version: String,
    },
    Stopped {
        version: String,
    },
    Running {
        version: String,
        bypassed: bool,
        preset: String,
    },
}

/// Something that takes a moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Busy {
    Applying,
    Restoring,
    Starting,
    /// The live preview starts.
    Preview,
}

pub struct Effects {
    sender: Option<Sender<Work>>,
    pub condition: Condition,
    pub busy: Option<Busy>,
    /// A status request is on its way.
    pub asking: bool,
    pub previewing: bool,
    /// What the live preview has got last.
    pub sent: Option<EqSettings>,
    /// The newest settings that the preview does not have yet.
    waiting: Arc<Mutex<Option<EqSettings>>>,
}

impl Effects {
    /// Without EasyEffects every request is ignored. Sample data shows it as running.
    pub fn new(easyeffects: Option<EasyEffects>) -> Self {
        let sender = easyeffects.map(|easyeffects| {
            let (sender, receiver) = channel::<Work>();
            std::thread::spawn(move || {
                let mut preview = None;
                for work in receiver {
                    work(&easyeffects, &mut preview);
                }
            });
            sender
        });
        let condition = match sender {
            Some(_) => Condition::Unknown,
            None => Condition::Running {
                version: "8.3.3".to_owned(),
                bypassed: false,
                preset: "Evening".to_owned(),
            },
        };
        Self {
            sender,
            condition,
            busy: None,
            asking: false,
            previewing: false,
            sent: None,
            waiting: Arc::default(),
        }
    }

    /// Runs work after everything that was sent before.
    pub fn send(
        &self,
        work: impl FnOnce(&EasyEffects, &mut Option<Preview>) + Send + 'static,
    ) -> bool {
        let sent = |sender: &Sender<Work>| sender.send(Box::new(work)).is_ok();
        self.sender.as_ref().is_some_and(sent)
    }

    /// Sends the newest settings to the live preview. Older ones that did not go out yet are dropped, and then
    /// `done` is not called and the result is `false`.
    pub fn update_preview(
        &self,
        settings: EqSettings,
        done: impl FnOnce(&EasyEffects, &mut Option<Preview>, Result<(), EasyFxError>) + Send + 'static,
    ) -> bool {
        if open(&self.waiting).replace(settings).is_some() {
            return false;
        }
        let waiting = Arc::clone(&self.waiting);
        self.send(move |easyeffects, preview| {
            let started = Instant::now();
            let settings = open(&waiting).take();
            let result = match (&settings, preview.as_mut()) {
                (Some(settings), Some(preview)) => easyeffects.update_preview(preview, settings),
                _ => Ok(()),
            };
            done(easyeffects, preview, result);
            std::thread::sleep(UPDATE_EVERY.saturating_sub(started.elapsed()));
        })
    }
}

fn open(slot: &Mutex<Option<EqSettings>>) -> MutexGuard<'_, Option<EqSettings>> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}
