// SPDX-License-Identifier: GPL-3.0-or-later
//! What the app does with EasyEffects. Every change starts with a backup.

use crate::backup::{Backup, Pending, Reason};
use crate::devices::{self, Device};
use crate::error::{At, EasyFxError};
use crate::paths::{Paths, preset_file};
use crate::plugin::{Address, Channel, PluginId};
use crate::preset::{
    APO_MODE, EQUALIZER, EqSettings, PREVIEW, PresetFile, RESTORED, equalizer, skeleton, to_text,
    type_number, write,
};
use crate::program::Program;
use crate::rc::output_device;
use crate::socket::Connection;
use crate::state::{IS_FAKE, State, read_values};
use squig_library::files::write_atomic;
use squig_library::folders::Folders;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const APPLY_TIMEOUT: Duration = Duration::from_millis(if IS_FAKE { 200 } else { 5000 });
/// Bands the live preview keeps ready, so that adding one does not change the preset.
const PREVIEW_BANDS: usize = squig_core::autoeq::MAX_BANDS;

pub struct EasyEffects {
    paths: Paths,
    program: Program,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    NotInstalled,
    FlatpakOnly,
    TooOld(String),
    NotRunning(String),
    Running {
        version: String,
        bypassed: bool,
        preset: String,
    },
}

/// The EQ is active.
#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    pub preset: String,
    /// Brings back what was active before.
    pub backup: Backup,
    /// The EQ is active, but the rule for the device could not be saved.
    pub rule_error: Option<EasyFxError>,
}

/// The EQ is not active.
#[derive(Debug, Clone, PartialEq)]
pub struct ApplyError {
    pub error: EasyFxError,
    /// The backup, if it was made before the error.
    pub backup: Option<Backup>,
    /// Whether the effects are as before. `false` means that the backup is needed.
    pub unchanged: bool,
}

impl From<EasyFxError> for ApplyError {
    fn from(error: EasyFxError) -> Self {
        Self {
            error,
            backup: None,
            unchanged: true,
        }
    }
}

/// The backup is active again.
#[derive(Debug, Clone, PartialEq)]
pub struct Restored {
    /// The state from before restoring, if one was saved.
    pub backup: Option<Backup>,
    /// Settings that EasyEffects did not take over.
    pub differences: Vec<Address>,
}

/// A live preview. Turning it off brings back the effects from before.
#[derive(Debug, Clone, PartialEq)]
pub struct Preview {
    pub backup: Backup,
    sent: EqSettings,
}

impl EasyEffects {
    pub fn new(folders: &Folders) -> Self {
        Self {
            paths: Paths::new(folders),
            program: Program::find(&folders.data),
        }
    }

    /// Uses the given program instead of the installed one.
    pub fn with_program(folders: &Folders, program: Option<PathBuf>) -> Self {
        Self {
            paths: Paths::new(folders),
            program: Program::at(program),
        }
    }

    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    pub fn status(&self) -> Result<Status, EasyFxError> {
        let version = match self.program.version() {
            Ok(version) => version,
            Err(EasyFxError::NotInstalled) => return Ok(Status::NotInstalled),
            Err(EasyFxError::FlatpakOnly) => return Ok(Status::FlatpakOnly),
            Err(EasyFxError::TooOld(version)) => return Ok(Status::TooOld(version)),
            Err(error) => return Err(error),
        };
        let state = self
            .connect()
            .and_then(|mut c| Ok((c.bypassed()?, c.last_preset()?)));
        match state {
            Ok((bypassed, preset)) => Ok(Status::Running {
                version,
                bypassed,
                preset,
            }),
            Err(EasyFxError::NotRunning | EasyFxError::Stopped) => Ok(Status::NotRunning(version)),
            Err(error) => Err(error),
        }
    }

    pub fn start(&self) -> Result<(), EasyFxError> {
        self.program.start()
    }

    pub fn set_bypassed(&self, bypassed: bool) -> Result<(), EasyFxError> {
        self.connect()?.set_bypassed(bypassed)
    }

    /// The output devices, and the name of the one EasyEffects uses.
    pub fn devices(&self) -> Result<(Vec<Device>, String), EasyFxError> {
        let current = output_device(&self.paths.db).at(&self.paths.db)?;
        Ok((devices::list()?, current))
    }

    /// Reads the current effects.
    pub fn state(&self) -> Result<State, EasyFxError> {
        State::read(&mut self.connect()?, &self.paths)
    }

    /// Replaces all effects with an EQ and checks that it is active.
    ///
    /// During a live preview its backup is used, because that one holds the user's own effects. The preview is
    /// over afterwards.
    pub fn apply(
        &self,
        eq: &EqSettings,
        preset: &str,
        device: Option<&Device>,
        preview: Option<&Preview>,
    ) -> Result<Applied, ApplyError> {
        let version = self.program.version()?;
        let mut connection = self.connect()?;
        // Checks the EQ before anything else happens.
        equalizer(eq, 0, &[])?;
        // If the user has loaded another preset, the preview is over and the current effects count.
        let preview = match preview {
            Some(_) if connection.last_preset()? != PREVIEW => None,
            preview => preview,
        };

        let (mut backup, blocklist) = match preview {
            Some(preview) => {
                let blocklist = preview.backup.state()?.blocklist;
                (preview.backup.clone(), blocklist)
            }
            None => {
                let state = State::read(&mut connection, &self.paths)?;
                let backup =
                    Backup::create(&self.paths, &state, Reason::Apply, preset, &version, &[])?;
                (backup, state.blocklist)
            }
        };
        let after_backup = |error, unchanged| ApplyError {
            error,
            backup: Some(backup.clone()),
            unchanged,
        };
        let contents = equalizer(eq, 0, &blocklist).map_err(|e| after_backup(e, true))?;
        let (path, text) = (preset_file(preset), to_text(&contents));
        let rule = device.map(|d| (d.rule_path(), to_text(&d.rule(preset))));
        let mut pending = vec![Pending {
            path: &path,
            contents: &text,
        }];
        pending.extend(
            rule.iter()
                .map(|(path, contents)| Pending { path, contents }),
        );
        let mut protected = backup.clone();
        protected
            .protect(&self.paths, &pending)
            .and_then(|()| write(&self.paths.preset(preset), &contents))
            .map_err(|e| after_backup(e, true))?;
        backup = protected;

        if let Err(error) = load_and_check(&mut connection, eq, preset) {
            let restored = match error {
                EasyFxError::Stopped => false,
                _ => self
                    .restore_state(&mut connection, &backup)
                    .is_ok_and(|differences| differences.is_empty()),
            };
            if restored && preview.is_some() {
                self.forget_preview();
            }
            return Err(ApplyError {
                error,
                backup: Some(backup),
                unchanged: restored,
            });
        }
        let rule_error = rule.and_then(|(path, contents)| {
            let path = self.paths.easyeffects.join(path);
            write_atomic(&path, contents.as_bytes()).at(&path).err()
        });
        if preview.is_some() {
            self.forget_preview();
        }
        Ok(Applied {
            preset: preset.to_owned(),
            backup,
            rule_error,
        })
    }

    /// Brings back the effects and files of a backup. The current ones are saved first.
    pub fn restore(&self, backup: &Backup) -> Result<Restored, EasyFxError> {
        let version = self.program.version()?;
        let mut connection = self.connect()?;
        let state = State::read(&mut connection, &self.paths)?;
        let files = backup.old_files()?;
        let pending: Vec<_> = files
            .iter()
            .map(|(path, contents)| Pending { path, contents })
            .collect();
        let detail = backup.last_preset();
        let current = Backup::create(
            &self.paths,
            &state,
            Reason::Restore,
            detail,
            &version,
            &pending,
        )?;
        let differences = self.restore_state(&mut connection, backup)?;
        Ok(Restored {
            backup: Some(current),
            differences,
        })
    }

    /// Returns the settings that differ from the backup afterwards.
    fn restore_state(
        &self,
        connection: &mut Connection,
        backup: &Backup,
    ) -> Result<Vec<Address>, EasyFxError> {
        let differences = self.restore_effects(connection, backup);
        // This preset holds no values. Somebody who chose it later would lose all settings.
        remove(&self.paths.preset(RESTORED));
        differences
    }

    fn restore_effects(
        &self,
        connection: &mut Connection,
        backup: &Backup,
    ) -> Result<Vec<Address>, EasyFxError> {
        let wanted = backup.state()?;
        for (path, contents) in backup.old_files()? {
            let path = self.paths.easyeffects.join(path);
            write_atomic(&path, contents.as_bytes()).at(&path)?;
        }
        for path in backup.new_rules(&self.paths) {
            let path = self.paths.easyeffects.join(path);
            fs::remove_file(&path).at(&path)?;
        }

        // The user's own preset is loaded if it creates the same effects, so that its name is shown again.
        let own = PresetFile::read(&self.paths.preset(&wanted.preset))
            .is_some_and(|preset| !wanted.preset.is_empty() && preset.fits(&wanted));
        if !own || connection.load_preset(&wanted.preset).is_err() {
            write(&self.paths.preset(RESTORED), &skeleton(&wanted))?;
            connection.load_preset(RESTORED)?;
        }

        // Changing the number of bands also switches off the bands above it. The second round corrects that.
        for _ in 0..2 {
            let current = State {
                values: read_values(connection, &wanted.chain)?,
                ..State::default()
            };
            let mut addresses = wanted.differences(&current);
            // The bands of mid/side equalizers cannot be sent. They are in the preset.
            addresses.retain(|a| !matches!(a.channel, Some(Channel::Mid | Channel::Side)));
            connection.set(
                addresses
                    .iter()
                    .filter_map(|address| Some((address, wanted.value(address)?))),
            )?;
        }
        if connection.bypassed()? != wanted.bypassed {
            connection.set_bypassed(wanted.bypassed)?;
        }

        let current = State::read(connection, &self.paths)?;
        if current.chain != wanted.chain {
            let names = wanted.chain.iter().map(PluginId::to_string);
            return Err(EasyFxError::NotTaken(names.collect()));
        }
        Ok(wanted.differences(&current))
    }

    /// Lets the user hear an EQ while editing it.
    pub fn start_preview(&self, eq: &EqSettings) -> Result<Preview, EasyFxError> {
        let version = self.program.version()?;
        let mut connection = self.connect()?;
        equalizer(eq, PREVIEW_BANDS, &[])?;
        let state = State::read(&mut connection, &self.paths)?;
        let preset = equalizer(eq, PREVIEW_BANDS, &state.blocklist)?;
        let path = preset_file(PREVIEW);
        let backup = Backup::create(&self.paths, &state, Reason::Preview, "", &version, &[])?;

        // From here on a crash must be noticed by the next start.
        let marker = &self.paths.preview_marker;
        let folder = backup.folder.to_string_lossy();
        write_atomic(marker, folder.as_bytes()).at(marker)?;
        let started = write(&self.paths.easyeffects.join(path), &preset)
            .and_then(|()| connection.load_preset(PREVIEW));
        if let Err(error) = started {
            if self.restore_state(&mut connection, &backup).is_ok() {
                self.forget_preview();
            }
            return Err(error);
        }
        Ok(Preview {
            backup,
            sent: eq.clone(),
        })
    }

    /// Sends what changed since the last update.
    pub fn update_preview(
        &self,
        preview: &mut Preview,
        eq: &EqSettings,
    ) -> Result<(), EasyFxError> {
        let (old, new) = (preview.sent.active_bands()?, eq.active_bands()?);
        let mut connection = self.connect()?;
        self.check_preview(&mut connection)?;

        let id = PluginId::new(EQUALIZER, 0);
        let mut changes = Vec::new();
        for n in 0..old.len().max(new.len()) {
            let mut add = |name: &str, value: String| {
                for channel in [Channel::Left, Channel::Right] {
                    let address = Address::on(&id, channel, &format!("band{n}{name}"));
                    changes.push((address, value.clone()));
                }
            };
            let (before, after) = (old.get(n), new.get(n));
            if let Some(band) = after {
                if before.map(|b| b.freq) != Some(band.freq) {
                    add("Frequency", band.freq.to_string());
                }
                if before.map(|b| b.q) != Some(band.q) {
                    add("Q", band.q.to_string());
                }
                if before.map(|b| b.gain) != Some(band.gain) {
                    add("Gain", band.gain.to_string());
                }
            }
            if type_number(before) != type_number(after) {
                add("Type", type_number(after).to_string());
            }
        }
        let gain = (Address::new(&id, "inputGain"), eq.preamp.to_string());
        // There must be no moment in which the sound is louder than before and after.
        if eq.preamp < preview.sent.preamp {
            changes.insert(0, gain);
        } else if eq.preamp > preview.sent.preamp {
            changes.push(gain);
        }
        connection.set(changes.iter().map(|(a, v)| (a, v.as_str())))?;
        preview.sent = eq.clone();
        Ok(())
    }

    /// Fails if another preset was loaded since the preview started.
    fn check_preview(&self, connection: &mut Connection) -> Result<(), EasyFxError> {
        match connection.last_preset()? {
            preset if preset == PREVIEW => Ok(()),
            preset => Err(EasyFxError::PresetChanged(preset)),
        }
    }

    /// Ends the preview and brings back the effects from before. If the user has loaded another preset in the
    /// meantime, that one stays.
    pub fn stop_preview(&self, backup: &Backup) -> Result<Restored, EasyFxError> {
        let mut connection = self.connect()?;
        if let Err(error) = self.check_preview(&mut connection) {
            if matches!(error, EasyFxError::PresetChanged(_)) {
                self.forget_preview();
            }
            return Err(error);
        }
        let differences = self.restore_state(&mut connection, backup)?;
        self.forget_preview();
        Ok(Restored {
            backup: None,
            differences,
        })
    }

    /// The backup of a preview that never ended, because the app or the computer crashed.
    pub fn interrupted_preview(&self) -> Option<Backup> {
        let folder = fs::read_to_string(&self.paths.preview_marker).ok()?;
        match Backup::open(Path::new(folder.trim())) {
            Ok(backup) => Some(backup),
            Err(error) => {
                tracing::warn!("cannot undo an interrupted preview: {error}");
                self.forget_preview();
                None
            }
        }
    }

    /// Whether the effects are still those of a preview.
    pub fn is_previewing(&self) -> Result<bool, EasyFxError> {
        Ok(self.connect()?.last_preset()? == PREVIEW)
    }

    /// Keeps the effects of an interrupted preview.
    pub fn keep_preview(&self) {
        remove(&self.paths.preview_marker);
    }

    fn forget_preview(&self) {
        remove(&self.paths.preset(PREVIEW));
        remove(&self.paths.preview_marker);
    }

    fn connect(&self) -> Result<Connection, EasyFxError> {
        Connection::open(&self.paths.socket)
    }
}

fn remove(path: &Path) {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            tracing::warn!("cannot remove {}: {error}", path.display());
        }
        _ => {}
    }
}

/// Loads a preset with one equalizer and reads it back.
fn load_and_check(
    connection: &mut Connection,
    eq: &EqSettings,
    preset: &str,
) -> Result<(), EasyFxError> {
    connection.load_preset(preset)?;
    let expected = expected_values(eq)?;
    let addresses: Vec<_> = expected
        .iter()
        .map(|(address, _)| address.clone())
        .collect();
    let start = Instant::now();
    loop {
        let answers = connection.get(&addresses)?;
        let different: Vec<_> = expected
            .iter()
            .zip(&answers)
            .filter(|((_, wanted), answer)| !is_close(answer.as_deref(), *wanted))
            .map(|((address, _), answer)| {
                format!("{address} = {}", answer.as_deref().unwrap_or("missing"))
            })
            .collect();
        if different.is_empty() {
            return Ok(());
        }
        if start.elapsed() > APPLY_TIMEOUT {
            return Err(EasyFxError::NotTaken(different));
        }
        std::thread::sleep(APPLY_TIMEOUT / 50);
    }
}

/// What EasyEffects must report when an EQ is active.
fn expected_values(eq: &EqSettings) -> Result<Vec<(Address, f64)>, EasyFxError> {
    let id = PluginId::new(EQUALIZER, 0);
    let bands = eq.active_bands()?;
    let mut expected = vec![
        (Address::new(&id, "numBands"), bands.len().max(1) as f64),
        (Address::new(&id, "inputGain"), eq.preamp),
        (Address::new(&id, "outputGain"), 0.0),
    ];
    for channel in [Channel::Left, Channel::Right] {
        for n in 0..bands.len().max(1) {
            let band = bands.get(n);
            let mut add = |name: &str, value: f64| {
                expected.push((Address::on(&id, channel, &format!("band{n}{name}")), value));
            };
            add("Type", type_number(band).into());
            add("Mode", APO_MODE.into());
            if let Some(band) = band {
                add("Frequency", band.freq);
                add("Gain", band.gain);
                add("Q", band.q);
            }
        }
    }
    Ok(expected)
}

fn is_close(answer: Option<&str>, wanted: f64) -> bool {
    answer
        .and_then(|text| text.parse::<f64>().ok())
        .is_some_and(|value| (value - wanted).abs() <= 0.001 * wanted.abs().max(0.01))
}

#[cfg(test)]
mod tests;
