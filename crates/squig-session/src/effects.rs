// SPDX-License-Identifier: GPL-3.0-or-later
//! The thread that talks to EasyEffects. One request at a time, in order.

use serde::Serialize;
use squig_easyfx::{EasyEffects, Preview};
use std::sync::mpsc::{Sender, channel};

type Work = Box<dyn FnOnce(&EasyEffects, &mut Option<Preview>) + Send>;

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
}

pub struct Effects {
    sender: Option<Sender<Work>>,
    pub condition: Condition,
    pub busy: Option<Busy>,
    /// A status request is on its way.
    pub asking: bool,
    pub previewing: bool,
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
}
