// SPDX-License-Identifier: GPL-3.0-or-later
//! Finding the installed EasyEffects.

use crate::error::EasyFxError;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::SystemTime;

/// Older versions lack access to the bands of single channels.
const OLDEST: [u32; 3] = [8, 2, 9];
const FLATPAK: &str = "app/com.github.wwmm.easyeffects";

pub(crate) struct Program {
    path: Option<PathBuf>,
    has_flatpak: bool,
    version: Mutex<Option<(SystemTime, String)>>,
}

impl Program {
    /// Looks in the folders of `PATH` and in those of Flatpak.
    pub fn find(data: &Path) -> Self {
        let path = std::env::var_os("PATH").and_then(|path| {
            std::env::split_paths(&path)
                .map(|folder| folder.join("easyeffects"))
                .find(|program| is_native(program))
        });
        let has_flatpak = [Path::new("/var/lib/flatpak"), &data.join("flatpak")]
            .iter()
            .any(|folder| folder.join(FLATPAK).exists());
        Self {
            path,
            has_flatpak,
            version: Mutex::new(None),
        }
    }

    pub fn at(path: Option<PathBuf>) -> Self {
        Self {
            path,
            has_flatpak: false,
            version: Mutex::new(None),
        }
    }

    /// The version, if it is one the app can work with.
    pub fn version(&self) -> Result<String, EasyFxError> {
        let path = self.path()?;
        let changed = std::fs::metadata(path)
            .and_then(|m| m.modified())
            .map_err(|_| EasyFxError::NotInstalled)?;
        let mut known = self
            .version
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let version = match known.as_ref() {
            Some((when, version)) if *when == changed => version.clone(),
            _ => {
                let version = ask_version(path)?;
                *known = Some((changed, version.clone()));
                version
            }
        };
        if parse_version(&version).is_some_and(|v| v < OLDEST) {
            return Err(EasyFxError::TooOld(version));
        }
        Ok(version)
    }

    pub fn start(&self) -> Result<(), EasyFxError> {
        let path = self.path()?;
        let mut child = Command::new(path)
            .args(["--service-mode", "--hide-window"])
            // It has its own style. It must also outlive this app.
            .env_remove("QT_QUICK_CONTROLS_STYLE")
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| EasyFxError::File {
                path: path.to_owned(),
                reason: error.to_string(),
            })?;
        std::thread::spawn(move || child.wait());
        Ok(())
    }

    fn path(&self) -> Result<&Path, EasyFxError> {
        match &self.path {
            Some(path) => Ok(path),
            None if self.has_flatpak => Err(EasyFxError::FlatpakOnly),
            None => Err(EasyFxError::NotInstalled),
        }
    }
}

/// Flatpak may add a starter with the same name, which is a small script or a link to one.
fn is_native(program: &Path) -> bool {
    program.is_file()
        && !program
            .canonicalize()
            .is_ok_and(|p| p.components().any(|part| part.as_os_str() == "flatpak"))
}

fn ask_version(path: &Path) -> Result<String, EasyFxError> {
    let output = Command::new(path)
        .arg("--version")
        // Answering does not need a window.
        .env("QT_QPA_PLATFORM", "offscreen")
        .stdin(Stdio::null())
        .output()
        .map_err(|_| EasyFxError::NotInstalled)?;
    let text = String::from_utf8_lossy(&output.stdout);
    text.split_whitespace()
        .find(|word| parse_version(word).is_some())
        .map(str::to_owned)
        .ok_or_else(|| EasyFxError::Unexpected(format!("version {:?}", text.trim())))
}

fn parse_version(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.split('.').map(|part| {
        let end = part
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(part.len());
        part[..end].parse().ok()
    });
    Some([
        parts.next()??,
        parts.next()??,
        parts.next().flatten().unwrap_or(0),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn program(dir: &Path, answer: &str) -> Program {
        let path = dir.join("easyeffects");
        std::fs::write(&path, format!("#!/bin/sh\necho '{answer}'\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        Program::at(Some(path))
    }

    #[test]
    fn compares_versions() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            program(dir.path(), "easyeffects 8.2.9").version(),
            Ok("8.2.9".into())
        );
        for old in ["7.2.5", "8.2.6"] {
            assert_eq!(
                program(dir.path(), &format!("easyeffects {old}")).version(),
                Err(EasyFxError::TooOld(old.into()))
            );
        }
        assert!(matches!(
            program(dir.path(), "hello").version(),
            Err(EasyFxError::Unexpected(_))
        ));
        assert_eq!(parse_version("9.0"), Some([9, 0, 0]));
        assert_eq!(parse_version("8.3.3-git"), Some([8, 3, 3]));
    }

    #[test]
    fn reports_what_is_missing() {
        assert_eq!(Program::at(None).version(), Err(EasyFxError::NotInstalled));
        let mut program = Program::at(None);
        program.has_flatpak = true;
        assert_eq!(program.version(), Err(EasyFxError::FlatpakOnly));
        assert_eq!(program.start(), Err(EasyFxError::FlatpakOnly));
    }
}
