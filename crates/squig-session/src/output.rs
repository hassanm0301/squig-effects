// SPDX-License-Identifier: GPL-3.0-or-later
//! Everything that goes to EasyEffects, its backups, and the preferences.

use crate::action::Action;
use crate::effects::{Busy, Condition};
use crate::preview;
use crate::session::{Session, Tone, cache_folder, default_library};
use crate::text::{self, Text};
use serde::Serialize;
use squig_easyfx::{Backup, Device, EqSettings, Reason, Status, preset_name};
use squig_library::Library;
use squig_library::names::{MAX_NAME, clean};
use std::path::PathBuf;
use time::format_description::well_known::Rfc3339;

/// The dialog in which the user confirms an EQ.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub(crate) struct ApplyDialog {
    pub name: String,
    pub devices: Vec<Device>,
    /// Number of the device that EasyEffects plays on.
    pub current: Option<usize>,
    /// The list of devices is on its way.
    pub loading: bool,
    #[serde(skip)]
    pub settings: EqSettings,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct BackupRow {
    /// Name of its folder.
    pub id: String,
    pub time: String,
    pub reason: Reason,
    /// Preset that was about to be loaded, or was brought back.
    pub detail: String,
    /// Preset that was active.
    pub preset: String,
    pub effects: usize,
    pub size: u64,
}

/// What the preferences show beyond the settings themselves.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub(crate) struct Preferences {
    pub backups: Vec<BackupRow>,
    pub cache: u64,
}

impl BackupRow {
    pub fn new(backup: &Backup) -> Option<Self> {
        Some(Self {
            id: backup.folder.file_name()?.to_str()?.to_owned(),
            time: backup.time().format(&Rfc3339).ok()?,
            reason: backup.reason(),
            detail: backup.detail().to_owned(),
            preset: backup.last_preset().to_owned(),
            effects: backup.chain().len(),
            size: backup.size(),
        })
    }
}

impl Session {
    pub(crate) fn poll_effects(&mut self) {
        if self.effects.asking {
            return;
        }
        self.effects.asking = self.ask_effects(
            |easyeffects, preview| {
                let status = easyeffects.status();
                let ended = preview::check(easyeffects, preview, &status);
                (status, ended)
            },
            |session, (status, ended)| {
                session.effects.asking = false;
                if let Some(ended) = ended {
                    session.preview_ended(ended);
                }
                let condition = match status {
                    Ok(Status::NotInstalled) => Condition::Missing,
                    Ok(Status::FlatpakOnly) => Condition::Flatpak,
                    Ok(Status::TooOld(version)) => Condition::TooOld { version },
                    Ok(Status::NotRunning(version)) => Condition::Stopped { version },
                    Ok(Status::Running {
                        version,
                        bypassed,
                        preset,
                    }) => Condition::Running {
                        version,
                        bypassed,
                        preset,
                    },
                    Err(error) => {
                        tracing::warn!("status: {error}");
                        return;
                    }
                };
                if matches!(condition, Condition::Running { .. })
                    && session.effects.busy == Some(Busy::Starting)
                {
                    session.effects.busy = None;
                }
                session.effects.condition = condition;
            },
        );
    }

    /// Asks again even if an older question has not been answered yet.
    pub(crate) fn poll_again(&mut self) {
        self.effects.asking = false;
        self.poll_effects();
    }

    pub(crate) fn start_effects(&mut self) {
        self.effects.busy = Some(Busy::Starting);
        self.ask_effects(
            |easyeffects, _| preview::start_and_wait(easyeffects),
            |session, result| {
                session.effects.busy = None;
                if let Err(error) = result {
                    session.say(Tone::Error, Text::from(&error));
                }
                session.poll_again();
            },
        );
    }

    pub(crate) fn toggle_effects(&mut self) {
        let Condition::Running { bypassed, .. } = &mut self.effects.condition else {
            return;
        };
        *bypassed = !*bypassed;
        let bypassed = *bypassed;
        self.ask_effects(
            move |easyeffects, _| easyeffects.set_bypassed(bypassed),
            |session, result| {
                if let Err(error) = result {
                    session.say(Tone::Error, Text::from(&error));
                }
                session.poll_again();
            },
        );
    }

    pub(crate) fn prepare_apply(&mut self) {
        let rate = self.sample_rate();
        let Some(editor) = &self.editor else {
            return;
        };
        let name = preset_name(&editor.source.full_name(), editor.name.trim());
        self.ask_to_apply(name, editor.settings(rate));
    }

    pub(crate) fn ask_to_apply(&mut self, name: String, settings: EqSettings) {
        self.apply = Some(ApplyDialog {
            name,
            settings,
            loading: true,
            ..ApplyDialog::default()
        });
        let sent = self.ask_effects(
            |easyeffects, _| easyeffects.devices(),
            |session, result| {
                let Some(dialog) = &mut session.apply else {
                    return;
                };
                dialog.loading = false;
                match result {
                    Ok((devices, current)) => {
                        dialog.current = devices.iter().position(|d| d.node == current);
                        dialog.devices = devices;
                    }
                    // Without the list, the EQ can still be applied.
                    Err(error) => session.say(Tone::Error, Text::from(&error)),
                }
            },
        );
        if let Some(dialog) = self.apply.as_mut().filter(|_| !sent) {
            dialog.loading = false;
        }
    }

    pub(crate) fn apply(&mut self, name: &str, device: Option<usize>) {
        let Some(dialog) = self.apply.take() else {
            return;
        };
        let name = clean(name, MAX_NAME);
        let settings = dialog.settings;
        let device = device.and_then(|index| dialog.devices.into_iter().nth(index));
        self.effects.busy = Some(Busy::Applying);
        self.ask_effects(
            move |easyeffects, preview| {
                let result = easyeffects.apply(&settings, &name, device.as_ref(), preview.as_ref());
                // Applying ends the preview. An error may leave it on.
                if result.is_ok() || !easyeffects.is_previewing().unwrap_or(true) {
                    *preview = None;
                }
                (result, preview.is_some())
            },
            |session, (result, previewing)| {
                session.effects.busy = None;
                session.effects.previewing = previewing;
                let undo = |backup: &Backup| {
                    let folder = backup.folder.file_name()?.to_str()?;
                    Some(Action::Restore {
                        backup: folder.to_owned(),
                    })
                };
                match result {
                    Ok(applied) => {
                        let text = match applied.rule_error {
                            None => text::APPLIED,
                            Some(_) => text::APPLIED_NO_RULE,
                        };
                        let text = Text::with(text, &[&applied.preset]);
                        let detail = applied.rule_error.as_ref().map(Text::from);
                        let button = undo(&applied.backup).map(|action| (text::UNDO, action));
                        session.say_with(Tone::Good, text, detail, button);
                    }
                    Err(failed) => {
                        let (text, backup) = if failed.unchanged {
                            (text::APPLY_FAILED, None)
                        } else {
                            (text::APPLY_BROKEN, failed.backup.as_ref())
                        };
                        let button = backup.and_then(undo).map(|a| (text::RESTORE, a));
                        let detail = Some(Text::from(&failed.error));
                        session.say_with(Tone::Error, text.into(), detail, button);
                    }
                }
                session.poll_again();
                session.read_preferences();
            },
        );
    }

    pub(crate) fn restore(&mut self, id: &str) {
        let id = clean(id, MAX_NAME);
        self.effects.busy = Some(Busy::Restoring);
        self.ask_effects(
            move |easyeffects, preview| {
                let backup = Backup::open(&easyeffects.paths().backups.join(id))?;
                if let Some(preview) = preview.take() {
                    easyeffects.stop_preview(&preview.backup)?;
                }
                easyeffects.restore(&backup)
            },
            |session, result| {
                session.effects.busy = None;
                session.effects.previewing = false;
                match result {
                    Ok(restored) => {
                        let count = restored.differences.len();
                        let (tone, text) = if count == 0 {
                            (Tone::Good, text::RESTORED.into())
                        } else {
                            let text = Text::with(text::RESTORED_PARTLY, &[&count.to_string()]);
                            (Tone::Error, text)
                        };
                        let undo = restored.backup.and_then(|backup| {
                            let folder = backup.folder.file_name()?.to_str()?.to_owned();
                            Some((text::UNDO, Action::Restore { backup: folder }))
                        });
                        session.say_with(tone, text, None, undo);
                    }
                    Err(error) => session.say(Tone::Error, Text::from(&error)),
                }
                session.poll_again();
                session.read_preferences();
            },
        );
    }

    /// Reads what the preferences show and what may have changed on disk.
    pub(crate) fn read_preferences(&mut self) {
        let cache = cache_folder(&self.folders);
        self.job(
            move || squig_repo::http::cache_size(&cache),
            |session, size| session.preferences.cache = size,
        );
        self.ask_effects(
            |easyeffects, _| {
                let backups = Backup::list(easyeffects.paths());
                backups.iter().filter_map(BackupRow::new).collect()
            },
            |session, rows| session.preferences.backups = rows,
        );
    }

    pub(crate) fn clear_backups(&mut self) {
        self.ask_effects(
            |easyeffects, preview| {
                // The backup of a preview is still needed, now or after a crash.
                let needed = [
                    preview.as_ref().map(|p| p.backup.folder.clone()),
                    easyeffects.interrupted_preview().map(|b| b.folder),
                ];
                Backup::list(easyeffects.paths())
                    .into_iter()
                    .filter(|backup| !needed.contains(&Some(backup.folder.clone())))
                    .try_for_each(Backup::delete)
            },
            |session, result| {
                match result {
                    Ok(()) => {
                        // Their buttons would bring back what is gone.
                        session.messages.retain(|m| m.button.is_none());
                        session.say(Tone::Good, text::BACKUPS_CLEARED);
                    }
                    Err(error) => session.say(Tone::Error, Text::from(&error)),
                }
                session.read_preferences();
            },
        );
    }

    pub(crate) fn clear_cache(&mut self) {
        let cache = cache_folder(&self.folders);
        self.job(
            move || squig_repo::http::clear_cache(&cache).map_err(|e| (cache, e)),
            |session, result| {
                match result {
                    Ok(()) => session.say(Tone::Good, text::CACHE_CLEARED),
                    Err((path, error)) => {
                        let args = [&*path.display().to_string(), &error.to_string()];
                        session.say(Tone::Error, Text::with(text::FILE_ERROR, &args));
                    }
                }
                session.read_preferences();
            },
        );
    }

    pub(crate) fn move_library(&mut self, folder: String, move_eqs: bool) {
        let root = PathBuf::from(folder);
        if self.moving || root == self.library.root() {
            return;
        }
        self.moving = true;
        let reserved = [
            self.folders.data.join("easyeffects"),
            self.folders.config.join("easyeffects"),
            self.folders.data.join("squig-effects/backups"),
        ];
        let library = self.library.clone();
        let mut settings = self.settings.clone();
        settings.library = Some(root.clone()).filter(|r| *r != default_library(&self.folders));
        let path = crate::session::settings_path(&self.folders);
        self.job(
            move || {
                Library::check_root(&root, &reserved)?;
                if move_eqs {
                    library.move_to(&root, || settings.save(&path))
                } else {
                    Ok(Library::new(root))
                }
            },
            |session, result| {
                session.moving = false;
                match result {
                    Ok(library) => session.use_library(library),
                    Err(error) => session.say(Tone::Error, Text::from(&error)),
                }
            },
        );
    }

    fn use_library(&mut self, library: Library) {
        let old = std::mem::replace(&mut self.library, library);
        let root = self.library.root().to_owned();
        if let Some(editor) = &mut self.editor {
            // The open EQ is at the same place in the new folder, if it was moved.
            let moved = editor.path.as_ref().and_then(|path| {
                let path = root.join(path.strip_prefix(old.root()).ok()?);
                path.exists().then_some(path)
            });
            editor.path = moved;
            editor.entries = self.library.eqs(&editor.source);
        }
        let is_default = root == default_library(&self.folders);
        let name = root.display().to_string();
        self.settings.library = (!is_default).then_some(root);
        self.save_settings();
        self.say(Tone::Good, Text::with(text::LIBRARY_MOVED, &[&name]));
        self.read_library();
    }
}
