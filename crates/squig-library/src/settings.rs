// SPDX-License-Identifier: GPL-3.0-or-later
//! The app's settings file.

use crate::files::write_atomic;
use serde::{Deserialize, Serialize};
use squig_core::Normalization;
use squig_core::autoeq;
use squig_core::plot::Scale;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Where EQs are saved, if not in the default place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub library: Option<PathBuf>,
    /// IDs of databases that are listed first.
    pub favourites: Vec<String>,
    /// Address of the database that was open last.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub last_repo: String,
    pub graph: GraphSettings,
    pub autoeq: autoeq::Options,
    pub window: WindowSettings,
    pub custom_repos: Vec<CustomRepo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomRepo {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GraphSettings {
    /// Height of the graph in dB. The database's own choice if missing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<Scale>,
    pub normalization: NormalizationChoice,
    pub smoothing: f64,
    pub sample_rate: f64,
    pub labels: bool,
}

impl Default for GraphSettings {
    fn default() -> Self {
        Self {
            scale: None,
            normalization: NormalizationChoice::Repo,
            smoothing: squig_core::smooth::DEFAULT_LEVEL,
            sample_rate: squig_core::filter::DEFAULT_SAMPLE_RATE,
            labels: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NormalizationChoice {
    /// What the database uses.
    Repo,
    #[serde(untagged)]
    Fixed(Normalization),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowSettings {
    pub width: u32,
    pub height: u32,
    /// Width of the list on the left.
    pub sidebar: u32,
    pub sidebar_hidden: bool,
    /// Height of the graph.
    pub graph: u32,
}

impl Default for WindowSettings {
    fn default() -> Self {
        Self {
            width: 1200,
            height: 800,
            sidebar: 320,
            sidebar_hidden: false,
            graph: 340,
        }
    }
}

impl Settings {
    /// Reads the settings. If the file is broken, it is kept under another name, whose path is returned with
    /// the default settings.
    pub fn load(path: &Path) -> (Self, Option<PathBuf>) {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return (Self::default(), None);
            }
            Err(error) => {
                tracing::warn!("{}: {error}", path.display());
                String::from("not readable")
            }
        };
        match toml::from_str(&text) {
            Ok(settings) => (settings, None),
            Err(error) => {
                tracing::warn!("{}: {error}", path.display());
                let mut name = path.as_os_str().to_owned();
                name.push(".broken");
                let broken = PathBuf::from(name);
                if let Err(error) = fs::rename(path, &broken) {
                    tracing::warn!("{}: {error}", broken.display());
                }
                (Self::default(), Some(broken))
            }
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let text = toml::to_string(self).map_err(io::Error::other)?;
        write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survive_a_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a/settings.toml");
        assert_eq!(Settings::load(&path), (Settings::default(), None));
        let mut settings = Settings::default();
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path), (settings.clone(), None));
        settings.library = Some("/music/eqs".into());
        settings.favourites.push("aden".into());
        settings.graph.scale = Some(Scale::Crinacle);
        settings.graph.normalization = NormalizationChoice::Fixed(Normalization::Hz(1000.0));
        settings.custom_repos.push(CustomRepo {
            name: "Mine".into(),
            url: "https://example.org/".into(),
        });
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path), (settings, None));
    }

    #[test]
    fn missing_values_get_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(&path, "future = 1\n[graph]\nsmoothing = 2.0\n").unwrap();
        let (settings, broken) = Settings::load(&path);
        assert_eq!(broken, None);
        assert_eq!(settings.graph.smoothing, 2.0);
        assert_eq!(settings.graph.sample_rate, 48000.0);
        assert_eq!(settings.autoeq.bands, 10);
    }

    #[test]
    fn a_broken_file_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(&path, "graph = [").unwrap();
        let (settings, broken) = Settings::load(&path);
        assert_eq!(settings, Settings::default());
        assert_eq!(fs::read_to_string(broken.unwrap()).unwrap(), "graph = [");
        assert!(!path.exists());
    }
}
