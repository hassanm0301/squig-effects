// SPDX-License-Identifier: GPL-3.0-or-later
//! Everything the app says that does not depend on a control. The interface translates the templates and puts
//! the arguments in place of `%1`, `%2` and so on.

use serde::Serialize;
use squig_audio::AudioError;
use squig_easyfx::EasyFxError;
use squig_library::LibraryError;
use squig_repo::RepoError;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Text {
    pub text: &'static str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
}

impl Text {
    pub fn new(text: &'static str) -> Self {
        Self {
            text,
            args: Vec::new(),
        }
    }

    pub fn with(text: &'static str, args: &[&str]) -> Self {
        Self {
            text,
            args: args.iter().map(|&a| without_number(a).to_owned()).collect(),
        }
    }
}

/// Rust ends the system's reasons with something like "(os error 2)".
fn without_number(reason: &str) -> &str {
    let (text, end) = reason.rsplit_once(" (os error ").unwrap_or((reason, ""));
    let is_number = end
        .strip_suffix(')')
        .is_some_and(|n| n.parse::<i32>().is_ok());
    if is_number { text } else { reason }
}

impl From<&'static str> for Text {
    fn from(text: &'static str) -> Self {
        Self::new(text)
    }
}

macro_rules! texts {
    ($($name:ident = $text:literal;)*) => {
        $(pub const $name: &str = $text;)*
        /// Every template, so that a test can check that all of them can be translated.
        pub const ALL: &[&str] = &[$($text),*];
    };
}

texts! {
    REPO_FORBIDDEN = "This repo does not allow access from other apps. You can still use its website.";
    REPO_NOT_FOUND = "The repo has no file for %1.";
    REPO_SERVER = "The repo's server reports an error (%1). Try again later.";
    REPO_OFFLINE = "The repo cannot be reached. Check your internet connection.";
    REPO_TOO_LARGE = "%1 is too large to be a measurement.";
    OWN_UNREADABLE = "%1 is not a measurement. It needs at least 32 lines with a frequency and a level.";
    TARGET_EXISTS = "This repo already has a target named %1. Rename your file and add it again.";
    BAD_ADDRESS = "%1 is not the address of a website.";
    BAD_PHONE_BOOK = "The repo's list of models cannot be read.";
    BAD_SITE_LIST = "The list of repos cannot be read.";
    BAD_MEASUREMENT = "The repo's measurement cannot be read.";
    REPO_STALE = "The repo cannot be reached. You see the copy from your last visit.";
    LINK_UNKNOWN = "Not in this repo: %1";

    FX_NOT_INSTALLED = "EasyEffects is not installed. Install it from your distribution's packages.";
    FX_FLATPAK = "Only the Flatpak version of EasyEffects is installed. Squig Effects needs your distribution's package.";
    FX_TOO_OLD = "EasyEffects %1 is too old. Squig Effects needs version 8.2.9 or later.";
    FX_NOT_RUNNING = "EasyEffects is not running. Start it and try again.";
    FX_STOPPED = "EasyEffects stopped. Start it and try again.";
    FX_NO_ANSWER = "EasyEffects does not answer. Restart it and try again.";
    FX_UNKNOWN_EFFECT = "EasyEffects uses an effect that Squig Effects does not know: %1. It cannot be backed up, so nothing was changed.";
    FX_UNREADABLE = "Your current effects cannot be read completely, so nothing was changed.";
    FX_INVALID_BAND = "Band %1 has a value that EasyEffects does not allow: %2.";
    FX_TOO_MANY_BANDS = "EasyEffects cannot use %1 bands.";
    FX_INVALID_PREAMP = "EasyEffects does not allow a preamp of %1 dB.";
    FX_NOT_LOADED = "EasyEffects did not load the EQ.";
    FX_NOT_TAKEN = "EasyEffects did not take over every setting.";
    FX_PRESET_CHANGED = "Another preset was loaded in EasyEffects.";
    FX_BAD_BACKUP = "This backup cannot be read.";
    FX_DEVICES = "The list of sound devices cannot be read.";
    FILE_ERROR = "%1: %2";

    APPLIED = "%1 is active in EasyEffects.";
    APPLIED_NO_RULE = "%1 is active in EasyEffects, but it will not load automatically for this device.";
    APPLY_FAILED = "The EQ was not applied. Your effects are unchanged.";
    APPLY_BROKEN = "The EQ was not applied, and your effects could not be brought back completely. They are in the newest backup.";
    RESTORED = "Your earlier effects are active again.";
    RESTORED_PARTLY = "Your earlier effects are active again, but EasyEffects did not take over %1 settings.";
    PREVIEW_STOPPED = "Live preview has ended because EasyEffects does not answer.";
    PREVIEW_OTHER = "EasyEffects does not use the live preview any more, so nothing was changed.";
    PREVIEW_LEFT = "Live preview has ended because another preset was loaded in EasyEffects.";
    BACKUPS_CLEARED = "All backups are deleted.";

    IMPORTED = "%1 filters are imported.";
    IMPORT_TOO_MANY = "The file has %1. Only the first %2 are used.";
    IMPORT_SKIPPED = "%1 have a type that Squig Effects does not support.";
    IMPORT_NOTHING = "The file has no filters that Squig Effects supports.";
    IMAGE_SAVED = "The image is saved as %1.";
    CURVE_SAVED = "The curve is saved as %1.";
    EXPORTED = "The EQ is saved as %1.";
    AUTOEQ_NOTHING = "The curve is already as close to the target as these limits allow.";
    EQ_DELETED = "%1 is in the trash.";

    EQ_SAVED = "%1 is saved.";
    EQ_NAME_IN_USE = "This model already has an EQ named %1. Choose another name.";
    EQ_NO_NAME = "Give the EQ a name first.";
    EQ_TOO_NEW = "This EQ was made by a newer version of Squig Effects.";
    EQ_BROKEN = "This file is not an EQ: %1";
    LIBRARY_RESERVED = "%1 belongs to EasyEffects or to the backups. Choose another folder.";
    LIBRARY_BAD_COPY = "%1 was not copied correctly. Your EQs are still in the old folder.";
    LIBRARY_BUSY = "Your EQs are being moved. Try again in a moment.";
    LIBRARY_MOVED = "Your EQs are now in %1.";
    SETTINGS_BROKEN = "The settings could not be read and are back to normal. The old file is kept as %1.";
    SETTINGS_NOT_SAVED = "The settings cannot be saved: %1";
    CACHE_CLEARED = "All downloaded data is deleted.";

    SOUND_NO_SERVER = "The sound system cannot be reached. Check that PipeWire and pipewire-pulse are running.";
    SOUND_STOPPED = "The sound has stopped because the sound system does not answer.";
    SOUND_UNSUPPORTED = "%1 cannot be played. Choose a FLAC, MP3, Ogg Vorbis, WAV or AIFF file.";

    UNDO = "Undo";
    RESTORE = "Restore";
    TRY_AGAIN = "Try Again";
}

impl From<&RepoError> for Text {
    fn from(error: &RepoError) -> Self {
        match error {
            RepoError::Forbidden => REPO_FORBIDDEN.into(),
            RepoError::NotFound(name) => Self::with(REPO_NOT_FOUND, &[name]),
            RepoError::Server(status) => Self::with(REPO_SERVER, &[&status.to_string()]),
            RepoError::Offline(_) => REPO_OFFLINE.into(),
            RepoError::TooLarge(name) => Self::with(REPO_TOO_LARGE, &[name]),
            RepoError::BadAddress(text) => Self::with(BAD_ADDRESS, &[text]),
            RepoError::BadPhoneBook(_) => BAD_PHONE_BOOK.into(),
            RepoError::BadSiteList(_) => BAD_SITE_LIST.into(),
            RepoError::File { name, reason } => Self::with(FILE_ERROR, &[name, reason]),
            RepoError::NotAMeasurement(name) => Self::with(OWN_UNREADABLE, &[name]),
            RepoError::Measurement(_) => BAD_MEASUREMENT.into(),
        }
    }
}

impl From<&EasyFxError> for Text {
    fn from(error: &EasyFxError) -> Self {
        match error {
            EasyFxError::NotInstalled => FX_NOT_INSTALLED.into(),
            EasyFxError::FlatpakOnly => FX_FLATPAK.into(),
            EasyFxError::TooOld(version) => Self::with(FX_TOO_OLD, &[version]),
            EasyFxError::NotRunning => FX_NOT_RUNNING.into(),
            EasyFxError::Stopped => FX_STOPPED.into(),
            EasyFxError::NoAnswer | EasyFxError::Unexpected(_) => FX_NO_ANSWER.into(),
            EasyFxError::UnknownEffect(name) => Self::with(FX_UNKNOWN_EFFECT, &[name]),
            EasyFxError::Unreadable => FX_UNREADABLE.into(),
            EasyFxError::InvalidBand { band, value, .. } => {
                Self::with(FX_INVALID_BAND, &[&band.to_string(), &value.to_string()])
            }
            EasyFxError::TooManyBands(count) => {
                Self::with(FX_TOO_MANY_BANDS, &[&count.to_string()])
            }
            EasyFxError::InvalidPreamp(db) => Self::with(FX_INVALID_PREAMP, &[&db.to_string()]),
            EasyFxError::NotLoaded(_) => FX_NOT_LOADED.into(),
            EasyFxError::NotTaken(_) => FX_NOT_TAKEN.into(),
            EasyFxError::PresetChanged(_) => FX_PRESET_CHANGED.into(),
            EasyFxError::BadBackup(_) => FX_BAD_BACKUP.into(),
            EasyFxError::File { path, reason } => {
                Self::with(FILE_ERROR, &[&path.display().to_string(), reason])
            }
            EasyFxError::Devices(_) => FX_DEVICES.into(),
        }
    }
}

impl From<&AudioError> for Text {
    fn from(error: &AudioError) -> Self {
        match error {
            AudioError::NoServer(_) => SOUND_NO_SERVER.into(),
            AudioError::Stopped(_) => SOUND_STOPPED.into(),
            AudioError::File { path, reason } => {
                Self::with(FILE_ERROR, &[&path.display().to_string(), reason])
            }
            AudioError::Unsupported(path) => {
                Self::with(SOUND_UNSUPPORTED, &[&path.display().to_string()])
            }
        }
    }
}

impl From<&LibraryError> for Text {
    fn from(error: &LibraryError) -> Self {
        match error {
            LibraryError::File { path, source } => Self::with(
                FILE_ERROR,
                &[&path.display().to_string(), &source.to_string()],
            ),
            LibraryError::NotAnEq(path) => Self::with(EQ_BROKEN, &[&path.display().to_string()]),
            LibraryError::TooNew(_) => EQ_TOO_NEW.into(),
            LibraryError::NameInUse(name) => Self::with(EQ_NAME_IN_USE, &[name]),
            LibraryError::Reserved(path) => {
                Self::with(LIBRARY_RESERVED, &[&path.display().to_string()])
            }
            LibraryError::BadCopy(path) => {
                Self::with(LIBRARY_BAD_COPY, &[&path.display().to_string()])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_only_the_words_of_an_error() {
        let error = std::fs::read("/no/such/file").unwrap_err();
        let text = Text::with(FILE_ERROR, &["/no/such/file", &error.to_string()]);
        assert_eq!(text.args[1], "No such file or directory");
        assert_eq!(without_number("a (os error b)"), "a (os error b)");
    }

    /// The translation tools cannot read Rust, so they get a list of the texts. `tools/translate.sh` writes it.
    #[test]
    fn all_texts_can_be_translated() {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../squig-app/i18n/messages.js");
        let mut list = String::from(
            "// SPDX-License-Identifier: GPL-3.0-or-later\n\
             // The texts of crates/squig-session/src/text.rs for the translation tools. Written by tools/translate.sh.\n\
             const messages = [\n",
        );
        for text in ALL {
            let text = text.replace('\\', "\\\\").replace('"', "\\\"");
            list += &format!("    QT_TRANSLATE_NOOP(\"Messages\", \"{text}\"),\n");
        }
        list += "];\n";
        if std::env::var_os("WRITE_MESSAGES").is_some() {
            std::fs::write(file, &list).unwrap();
        }
        let written = std::fs::read_to_string(file).unwrap_or_default();
        assert!(written == list, "run tools/translate.sh");
    }
}
