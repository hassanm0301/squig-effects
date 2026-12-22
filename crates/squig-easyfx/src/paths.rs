// SPDX-License-Identifier: GPL-3.0-or-later

use squig_library::folders::Folders;
use std::path::PathBuf;

/// Where EasyEffects and this app keep their files.
#[derive(Debug, Clone)]
pub struct Paths {
    pub socket: PathBuf,
    /// Folder with `output/` (presets) and `autoload/output/` (rules).
    pub easyeffects: PathBuf,
    /// Saved state of EasyEffects.
    pub db: PathBuf,
    pub backups: PathBuf,
    /// Exists while a live preview is on.
    pub preview_marker: PathBuf,
}

impl Paths {
    pub fn new(folders: &Folders) -> Self {
        Self {
            socket: folders.runtime.join("EasyEffectsServer"),
            easyeffects: folders.data.join("easyeffects"),
            db: folders.config.join("easyeffects/db"),
            backups: folders.data.join("squig-effects/backups"),
            preview_marker: folders.state.join("squig-effects/preview-active"),
        }
    }

    pub fn preset(&self, name: &str) -> PathBuf {
        self.easyeffects.join(preset_file(name))
    }
}

/// Path of a preset, relative to the EasyEffects data folder.
pub(crate) fn preset_file(name: &str) -> String {
    format!("output/{name}.json")
}
