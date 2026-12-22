// SPDX-License-Identifier: GPL-3.0-or-later
//! Hearing an EQ in EasyEffects while editing it, and what happens if that ends in an unexpected way.

use crate::effects::Busy;
use crate::output::BackupRow;
use crate::session::{Event, Session, Tone};
use crate::text::{self, Text};
use squig_easyfx::{Backup, EasyEffects, EasyFxError, EqSettings, Preview, Status};
use std::sync::Arc;
use std::time::Duration;

/// How a preview ended without being turned off.
pub(crate) enum Ended {
    /// The user has loaded another preset, which stays.
    Left,
    /// EasyEffects is gone or does not answer. The user's own effects are still in the backup.
    Lost(EasyFxError, Option<Box<BackupRow>>),
}

/// Drops a preview that failed.
fn end(easyeffects: &EasyEffects, preview: &mut Option<Preview>, error: EasyFxError) -> Ended {
    let backup = preview.take().map(|preview| preview.backup);
    if matches!(error, EasyFxError::PresetChanged(_)) {
        if let Some(backup) = &backup {
            // Only tidies up, because the preset is another one.
            let _ = easyeffects.stop_preview(backup);
        }
        return Ended::Left;
    }
    Ended::Lost(
        error,
        backup.as_ref().and_then(BackupRow::new).map(Box::new),
    )
}

/// Notices during a status request that a preview is over.
pub(crate) fn check(
    easyeffects: &EasyEffects,
    preview: &mut Option<Preview>,
    status: &Result<Status, EasyFxError>,
) -> Option<Ended> {
    preview.as_ref()?;
    match status {
        Ok(Status::Running { preset, .. }) if !easyeffects.is_previewing().unwrap_or(true) => {
            let error = EasyFxError::PresetChanged(preset.clone());
            Some(end(easyeffects, preview, error))
        }
        Ok(Status::NotRunning(_)) => Some(end(easyeffects, preview, EasyFxError::Stopped)),
        _ => None,
    }
}

/// Starts EasyEffects if it is not running, and waits until it answers.
pub(crate) fn start_and_wait(easyeffects: &EasyEffects) -> Result<(), EasyFxError> {
    if matches!(easyeffects.status(), Ok(Status::Running { .. })) {
        return Ok(());
    }
    easyeffects.start()?;
    for _ in 0..50 {
        if matches!(easyeffects.status(), Ok(Status::Running { .. })) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

impl Session {
    pub(crate) fn start_preview(&mut self) {
        if self.effects.previewing || self.effects.busy.is_some() {
            return;
        }
        let rate = self.sample_rate();
        let Some(settings) = self.editor.as_ref().map(|e| e.settings(rate)) else {
            return;
        };
        self.effects.sent = Some(settings.clone());
        let sent = self.ask_effects(
            move |easyeffects, preview| {
                *preview = Some(easyeffects.start_preview(&settings)?);
                Ok(())
            },
            |session, result: Result<(), EasyFxError>| {
                session.effects.busy = None;
                match result {
                    Ok(()) => session.effects.previewing = true,
                    Err(error) => session.say(Tone::Error, Text::from(&error)),
                }
                session.poll_again();
                session.read_preferences();
            },
        );
        if sent {
            self.effects.busy = Some(Busy::Preview);
        }
    }

    /// Sends what changed since the last time. Called after every action.
    pub(crate) fn follow_with_preview(&mut self) {
        if !self.effects.previewing || self.effects.busy.is_some() {
            return;
        }
        let rate = self.sample_rate();
        let settings: Option<EqSettings> = self.editor.as_ref().map(|e| e.settings(rate));
        let Some(settings) = settings.filter(|new| self.effects.sent.as_ref() != Some(new)) else {
            return;
        };
        self.effects.sent = Some(settings.clone());
        let post = Arc::clone(&self.post);
        let queued = self
            .effects
            .update_preview(settings, move |easyeffects, preview, result| {
                let ended = result.err().map(|error| end(easyeffects, preview, error));
                post(Event::new(move |session| {
                    session.running -= 1;
                    if let Some(ended) = ended {
                        session.preview_ended(ended);
                    }
                }));
            });
        self.running += usize::from(queued);
    }

    /// Brings back the user's own effects.
    pub(crate) fn stop_preview(&mut self, then_quit: bool) {
        self.effects.busy = Some(Busy::Restoring);
        let sent = self.ask_effects(
            |easyeffects, preview| {
                let Some(active) = preview else {
                    return Ok(None);
                };
                match easyeffects.stop_preview(&active.backup) {
                    Ok(restored) => {
                        *preview = None;
                        Ok(Some(restored.differences.len()))
                    }
                    Err(error) => Err(end(easyeffects, preview, error)),
                }
            },
            move |session, result| {
                session.effects.busy = None;
                session.effects.previewing = false;
                match result {
                    Ok(None) => {}
                    Ok(Some(differences)) => session.say_restored(differences),
                    Err(ended) => session.preview_ended(ended),
                }
                // If something went wrong, the next start offers to restore the effects.
                session.quit |= then_quit;
                session.poll_again();
            },
        );
        if !sent {
            self.effects.busy = None;
            self.quit |= then_quit;
        }
    }

    pub(crate) fn preview_ended(&mut self, ended: Ended) {
        self.effects.previewing = false;
        match ended {
            Ended::Left => self.say(Tone::Info, text::PREVIEW_LEFT),
            Ended::Lost(error, backup) => {
                tracing::warn!("live preview: {error}");
                self.say(Tone::Error, text::PREVIEW_STOPPED);
                self.interrupted = backup.map(|row| *row);
            }
        }
    }

    /// Looks for a preview that never ended, because the app or the computer crashed.
    pub(crate) fn find_interrupted_preview(&mut self) {
        self.ask_effects(
            |easyeffects, _| {
                let backup = easyeffects.interrupted_preview()?;
                let running = matches!(easyeffects.status(), Ok(Status::Running { .. }));
                if running && !easyeffects.is_previewing().unwrap_or(true) {
                    // The user has moved on.
                    easyeffects.keep_preview();
                    return None;
                }
                BackupRow::new(&backup)
            },
            |session, found| session.interrupted = found,
        );
    }

    pub(crate) fn end_interrupted(&mut self, restore: bool) {
        let Some(row) = self.interrupted.take() else {
            return;
        };
        if !restore {
            self.ask_effects(|easyeffects, _| easyeffects.keep_preview(), |_, ()| {});
            return;
        }
        self.effects.busy = Some(Busy::Restoring);
        let id = row.id.clone();
        self.ask_effects(
            move |easyeffects, _| {
                let backup = Backup::open(&easyeffects.paths().backups.join(id))?;
                start_and_wait(easyeffects)?;
                easyeffects.stop_preview(&backup)
            },
            |session, result| {
                session.effects.busy = None;
                match result {
                    Ok(restored) => session.say_restored(restored.differences.len()),
                    Err(EasyFxError::PresetChanged(_)) => {
                        session.say(Tone::Info, text::PREVIEW_OTHER);
                    }
                    Err(error) => {
                        session.say(Tone::Error, Text::from(&error));
                        session.interrupted = Some(row);
                    }
                }
                session.poll_again();
                session.read_preferences();
            },
        );
    }

    fn say_restored(&mut self, differences: usize) {
        if differences == 0 {
            self.say(Tone::Good, text::RESTORED);
        } else {
            let text = Text::with(text::RESTORED_PARTLY, &[&differences.to_string()]);
            self.say(Tone::Error, text);
        }
    }
}
