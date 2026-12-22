// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum EasyFxError {
    #[error("EasyEffects is not installed")]
    NotInstalled,
    #[error("only the Flatpak version of EasyEffects is installed")]
    FlatpakOnly,
    #[error("EasyEffects {0} is too old")]
    TooOld(String),
    #[error("EasyEffects is not running")]
    NotRunning,
    #[error("EasyEffects stopped")]
    Stopped,
    #[error("EasyEffects did not answer in time")]
    NoAnswer,
    #[error("unexpected answer from EasyEffects: {0}")]
    Unexpected(String),
    /// An active effect that the settings table does not have, so it could not be backed up.
    #[error("unknown effect: {0}")]
    UnknownEffect(String),
    /// The order or the settings of the active effects are not known for certain.
    #[error("the active effects could not be read completely")]
    Unreadable,
    /// The EQ has a value that EasyEffects does not allow.
    #[error("band {band}: {value} is not a valid {setting}")]
    InvalidBand {
        band: usize,
        setting: Setting,
        value: f64,
    },
    #[error("{0} bands are too many")]
    TooManyBands(usize),
    #[error("{0} dB is not a valid preamp")]
    InvalidPreamp(f64),
    /// EasyEffects could not load a preset the app wrote.
    #[error("the preset {0:?} was not loaded")]
    NotLoaded(String),
    /// What EasyEffects reports differs from what was sent.
    #[error("EasyEffects did not take over: {}", .0.join(", "))]
    NotTaken(Vec<String>),
    /// Someone loaded another preset during the live preview.
    #[error("another preset was loaded: {0:?}")]
    PresetChanged(String),
    #[error("not a backup: {}", .0.display())]
    BadBackup(PathBuf),
    #[error("{}: {reason}", .path.display())]
    File { path: PathBuf, reason: String },
    #[error("the list of sound devices could not be read: {0}")]
    Devices(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Frequency,
    Gain,
    Q,
}

impl std::fmt::Display for Setting {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Frequency => "frequency",
            Self::Gain => "gain",
            Self::Q => "Q",
        })
    }
}

/// Adds the path to an input or output error.
pub(crate) trait At<T> {
    fn at(self, path: &Path) -> Result<T, EasyFxError>;
}

impl<T> At<T> for std::io::Result<T> {
    fn at(self, path: &Path) -> Result<T, EasyFxError> {
        self.map_err(|error| EasyFxError::File {
            path: path.to_owned(),
            reason: error.to_string(),
        })
    }
}
