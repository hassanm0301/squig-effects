// SPDX-License-Identifier: GPL-3.0-or-later
//! Test tone, noise and audio file playback.
//!
//! A [`Mixer`] makes the samples and a [`Speaker`] plays them until they end. What the user changes in between
//! goes through [`Controls`]. The EQ is not applied here: EasyEffects does that for every sound of the system.

mod controls;
mod file;
mod mixer;
mod noise;
mod speaker;
mod tone;

pub use controls::Controls;
pub use mixer::{Mixer, Sound};
pub use speaker::{Speaker, play, pretend};

use std::path::{Path, PathBuf};
use thiserror::Error;

/// Frames per second for sounds that are made here.
const RATE: u32 = 48000;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AudioError {
    #[error("the sound system cannot be reached: {0}")]
    NoServer(String),
    #[error("the sound system went away: {0}")]
    Stopped(String),
    #[error("{path}: {reason}")]
    File { path: PathBuf, reason: String },
    #[error("{0} has a format that cannot be played")]
    Unsupported(PathBuf),
}

impl AudioError {
    fn file(path: &Path, reason: impl ToString) -> Self {
        Self::File {
            path: path.to_owned(),
            reason: reason.to_string(),
        }
    }
}
