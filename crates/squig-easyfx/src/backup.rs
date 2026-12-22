// SPDX-License-Identifier: GPL-3.0-or-later
//! Copies of the user's effects, made before every change.

use crate::error::{At, EasyFxError};
use crate::paths::Paths;
use crate::plugin::PluginId;
use crate::state::{PluginValues, State};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use squig_library::files::write_atomic;
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use time::OffsetDateTime;
use time::macros::format_description;

const APP: &str = "squig-effects";
const FORMAT: u32 = 1;
const MANIFEST: &str = "manifest.json";
const STATE: &str = "state.json";
const OVERWRITTEN: &str = "overwritten";

/// Why a backup was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reason {
    Apply,
    Preview,
    Restore,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Manifest {
    app: String,
    format: u32,
    #[serde(with = "time::serde::rfc3339")]
    time: OffsetDateTime,
    reason: Reason,
    /// Name of the preset that was about to be loaded, if that says more than the reason.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    detail: String,
    easyeffects: String,
    last_preset: String,
    bypassed: bool,
    chain: Vec<PluginId>,
    blocklist: Vec<String>,
    /// Files in `overwritten/`, relative to it and to the EasyEffects folder.
    overwritten: Vec<String>,
    /// Files that did not exist and were about to be created.
    created: Vec<CreatedFile>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct CreatedFile {
    path: String,
    sha256: String,
}

/// A backup on disk.
#[derive(Debug, Clone, PartialEq)]
pub struct Backup {
    pub folder: PathBuf,
    manifest: Box<Manifest>,
}

/// A file that is about to be written, relative to the EasyEffects folder.
pub(crate) struct Pending<'a> {
    pub path: &'a str,
    pub contents: &'a str,
}

impl Backup {
    /// Saves a state and the files that are about to be replaced.
    pub(crate) fn create(
        paths: &Paths,
        state: &State,
        reason: Reason,
        detail: &str,
        version: &str,
        pending: &[Pending],
    ) -> Result<Self, EasyFxError> {
        let time = OffsetDateTime::now_utc();
        let folder = new_folder(&paths.backups, time)?;
        let mut backup = Self {
            manifest: Box::new(Manifest {
                app: APP.to_owned(),
                format: FORMAT,
                time,
                reason,
                detail: detail.to_owned(),
                easyeffects: version.to_owned(),
                last_preset: state.preset.clone(),
                bypassed: state.bypassed,
                chain: state.chain.clone(),
                blocklist: state.blocklist.clone(),
                overwritten: Vec::new(),
                created: Vec::new(),
            }),
            folder: folder.clone(),
        };
        let written = write_json(&folder.join(STATE), &state.values)
            .and_then(|()| copy_files(&paths.db, &folder.join("db")))
            // The manifest comes last. A folder without one is not a backup.
            .and_then(|()| backup.protect(paths, pending));
        if let Err(error) = written {
            if let Err(error) = fs::remove_dir_all(&folder) {
                tracing::warn!("an unfinished backup is left behind: {error}");
            }
            return Err(error);
        }
        Ok(backup)
    }

    /// Adds files that are about to be written.
    pub(crate) fn protect(
        &mut self,
        paths: &Paths,
        pending: &[Pending],
    ) -> Result<(), EasyFxError> {
        let mut manifest = self.manifest.clone();
        for file in pending {
            let is_known = manifest.overwritten.iter().any(|p| p == file.path)
                || manifest.created.iter().any(|c| c.path == file.path);
            let original = paths.easyeffects.join(file.path);
            if is_known {
                // The oldest version is the one to go back to. A created file may have new contents.
                if let Some(created) = manifest.created.iter_mut().find(|c| c.path == file.path) {
                    created.sha256 = hash(file.contents.as_bytes());
                }
            } else if original.exists() {
                let copy = self.folder.join(OVERWRITTEN).join(file.path);
                let contents = fs::read(&original).at(&original)?;
                write_atomic(&copy, &contents).at(&copy)?;
                manifest.overwritten.push(file.path.to_owned());
            } else {
                manifest.created.push(CreatedFile {
                    path: file.path.to_owned(),
                    sha256: hash(file.contents.as_bytes()),
                });
            }
        }
        write_json(&self.folder.join(MANIFEST), &manifest)?;
        self.manifest = manifest;
        Ok(())
    }

    /// Opens a backup folder.
    pub fn open(folder: &Path) -> Result<Self, EasyFxError> {
        let bad = || EasyFxError::BadBackup(folder.to_owned());
        let text = fs::read(folder.join(MANIFEST)).map_err(|_| bad())?;
        let manifest: Box<Manifest> = serde_json::from_slice(&text).map_err(|_| bad())?;
        if manifest.app != APP || manifest.format > FORMAT {
            return Err(bad());
        }
        Ok(Self {
            folder: folder.to_owned(),
            manifest,
        })
    }

    /// All backups, newest first.
    pub fn list(paths: &Paths) -> Vec<Self> {
        let Ok(entries) = fs::read_dir(&paths.backups) else {
            return Vec::new();
        };
        let mut backups: Vec<_> = entries
            .filter_map(|entry| Self::open(&entry.ok()?.path()).ok())
            .collect();
        backups.sort_by_key(|b| std::cmp::Reverse(b.manifest.time));
        backups
    }

    pub fn time(&self) -> OffsetDateTime {
        self.manifest.time
    }

    pub fn reason(&self) -> Reason {
        self.manifest.reason
    }

    pub fn detail(&self) -> &str {
        &self.manifest.detail
    }

    pub fn last_preset(&self) -> &str {
        &self.manifest.last_preset
    }

    pub fn chain(&self) -> &[PluginId] {
        &self.manifest.chain
    }

    /// Size on disk in bytes.
    pub fn size(&self) -> u64 {
        folder_size(&self.folder)
    }

    pub fn delete(self) -> Result<(), EasyFxError> {
        // Checked again, because the folder may have changed since it was opened.
        Self::open(&self.folder)?;
        fs::remove_dir_all(&self.folder).at(&self.folder)
    }

    pub(crate) fn state(&self) -> Result<State, EasyFxError> {
        let text = fs::read(self.folder.join(STATE)).at(&self.folder.join(STATE))?;
        let values: BTreeMap<PluginId, PluginValues> = serde_json::from_slice(&text)
            .map_err(|_| EasyFxError::BadBackup(self.folder.clone()))?;
        Ok(State {
            preset: self.manifest.last_preset.clone(),
            bypassed: self.manifest.bypassed,
            chain: self.manifest.chain.clone(),
            blocklist: self.manifest.blocklist.clone(),
            values,
        })
    }

    /// The files this backup would bring back, with their old contents.
    pub(crate) fn old_files(&self) -> Result<Vec<(String, String)>, EasyFxError> {
        self.manifest
            .overwritten
            .iter()
            .map(|path| {
                if !is_inside(path) {
                    return Err(EasyFxError::BadBackup(self.folder.clone()));
                }
                let copy = self.folder.join(OVERWRITTEN).join(path);
                Ok((path.clone(), fs::read_to_string(&copy).at(&copy)?))
            })
            .collect()
    }

    /// Autoload rules that were created after this backup and have not been changed since. Without removing
    /// them, the EQ would come back with the next change of the sound device.
    pub(crate) fn new_rules(&self, paths: &Paths) -> Vec<String> {
        self.manifest
            .created
            .iter()
            .filter(|file| file.path.starts_with("autoload/") && is_inside(&file.path))
            .filter(|file| {
                fs::read(paths.easyeffects.join(&file.path))
                    .is_ok_and(|contents| hash(&contents) == file.sha256)
            })
            .map(|file| file.path.clone())
            .collect()
    }
}

/// Whether a path from a manifest stays below the folder it is relative to.
fn is_inside(path: &str) -> bool {
    !path.is_empty()
        && Path::new(path)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

fn new_folder(parent: &Path, time: OffsetDateTime) -> Result<PathBuf, EasyFxError> {
    let format =
        format_description!("[year]-[month]-[day]T[hour]-[minute]-[second]-[subsecond digits:3]");
    let name = time
        .format(format)
        .unwrap_or_else(|_| time.unix_timestamp().to_string());
    fs::create_dir_all(parent).at(parent)?;
    let private = fs::Permissions::from_mode(0o700);
    fs::set_permissions(parent, private.clone()).at(parent)?;
    let mut folder = parent.join(&name);
    let mut number = 1;
    while folder.exists() {
        number += 1;
        folder = parent.join(format!("{name}-{number}"));
    }
    fs::create_dir(&folder).at(&folder)?;
    fs::set_permissions(&folder, private).at(&folder)?;
    Ok(folder)
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<(), EasyFxError> {
    let text = serde_json::to_vec_pretty(value).map_err(|error| EasyFxError::File {
        path: path.to_owned(),
        reason: error.to_string(),
    })?;
    write_atomic(path, &text).at(path)
}

/// Copies the files directly in a folder. A missing folder has none.
fn copy_files(from: &Path, to: &Path) -> Result<(), EasyFxError> {
    let Ok(entries) = fs::read_dir(from) else {
        return Ok(());
    };
    for entry in entries.flatten().filter(|e| e.path().is_file()) {
        let copy = to.join(entry.file_name());
        let contents = fs::read(entry.path()).at(&entry.path())?;
        write_atomic(&copy, &contents).at(&copy)?;
    }
    Ok(())
}

fn folder_size(folder: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(folder) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => folder_size(&entry.path()),
            _ => entry.metadata().map_or(0, |m| m.len()),
        })
        .sum()
}

fn hash(contents: &[u8]) -> String {
    Sha256::digest(contents)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use squig_library::folders::Folders;

    fn setup() -> (tempfile::TempDir, Paths) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(&Folders::below(dir.path()));
        fs::create_dir_all(paths.easyeffects.join("output")).unwrap();
        fs::create_dir_all(&paths.db).unwrap();
        fs::write(paths.db.join("easyeffectsrc"), "state").unwrap();
        (dir, paths)
    }

    fn state() -> State {
        State {
            preset: "Mine".into(),
            bypassed: true,
            chain: vec![PluginId::new("limiter", 0)],
            blocklist: vec!["app, x".into()],
            values: [(PluginId::new("limiter", 0), PluginValues::default())].into(),
        }
    }

    fn create(paths: &Paths, pending: &[Pending]) -> Result<Backup, EasyFxError> {
        Backup::create(paths, &state(), Reason::Apply, "New", "8.3.3", pending)
    }

    #[test]
    fn saves_and_reads_back() {
        let (_dir, paths) = setup();
        fs::write(paths.preset("New"), "old").unwrap();
        let pending = [
            Pending {
                path: "output/New.json",
                contents: "new",
            },
            Pending {
                path: "autoload/output/rule.json",
                contents: "rule",
            },
        ];
        let backup = create(&paths, &pending).unwrap();
        assert_eq!(Backup::open(&backup.folder).unwrap(), backup);
        assert_eq!(backup.state().unwrap(), state());
        assert_eq!(
            backup.old_files().unwrap(),
            [("output/New.json".into(), "old".into())]
        );
        assert_eq!(
            fs::read(backup.folder.join("db/easyeffectsrc")).unwrap(),
            b"state"
        );
        let mode = fs::metadata(&backup.folder).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);

        // Only an unchanged rule counts as the app's own.
        assert!(backup.new_rules(&paths).is_empty());
        let rule = paths.easyeffects.join("autoload/output/rule.json");
        write_atomic(&rule, b"rule").unwrap();
        assert_eq!(backup.new_rules(&paths), ["autoload/output/rule.json"]);
        fs::write(&rule, "changed").unwrap();
        assert!(backup.new_rules(&paths).is_empty());
    }

    #[test]
    fn keeps_the_oldest_version_of_a_file() {
        let (_dir, paths) = setup();
        let mut backup = create(&paths, &[]).unwrap();
        fs::write(paths.preset("New"), "first").unwrap();
        let pending = |contents| {
            [Pending {
                path: "output/New.json",
                contents,
            }]
        };
        backup.protect(&paths, &pending("second")).unwrap();
        fs::write(paths.preset("New"), "second").unwrap();
        backup.protect(&paths, &pending("third")).unwrap();
        assert_eq!(backup.old_files().unwrap()[0].1, "first");
        assert_eq!(Backup::open(&backup.folder).unwrap(), backup);
    }

    #[test]
    fn deletes_only_backups() {
        let (_dir, paths) = setup();
        for _ in 0..3 {
            create(&paths, &[]).unwrap();
        }
        let foreign = paths.backups.join("notes");
        fs::create_dir(&foreign).unwrap();
        fs::write(foreign.join(MANIFEST), r#"{"app":"other"}"#).unwrap();
        let backups = Backup::list(&paths);
        assert_eq!(backups.len(), 3);
        assert!(backups.is_sorted_by_key(|b| std::cmp::Reverse(b.time())));
        assert!(backups[0].size() > 100);
        for backup in backups {
            backup.delete().unwrap();
        }
        assert!(Backup::list(&paths).is_empty());
        assert!(foreign.exists());
    }

    #[test]
    fn rejects_paths_that_lead_elsewhere() {
        for path in ["../x", "/etc/passwd", "output/../../x", ""] {
            assert!(!is_inside(path), "{path}");
        }
        assert!(is_inside("output/My preset.json"));

        let (_dir, paths) = setup();
        let mut backup = create(&paths, &[]).unwrap();
        backup.manifest.overwritten.push("../../x".into());
        assert!(matches!(backup.old_files(), Err(EasyFxError::BadBackup(_))));
    }

    #[test]
    fn a_failed_backup_leaves_nothing() {
        let (_dir, paths) = setup();
        // A folder where a preset is expected cannot be read.
        fs::create_dir(paths.preset("New")).unwrap();
        let pending = [Pending {
            path: "output/New.json",
            contents: "",
        }];
        assert!(matches!(
            create(&paths, &pending),
            Err(EasyFxError::File { .. })
        ));
        assert_eq!(fs::read_dir(&paths.backups).unwrap().count(), 0);
    }
}
