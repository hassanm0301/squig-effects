// SPDX-License-Identifier: GPL-3.0-or-later
//! The user's standard folders (XDG base directories).

use std::env;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folders {
    pub config: PathBuf,
    pub data: PathBuf,
    pub state: PathBuf,
    pub cache: PathBuf,
    pub runtime: PathBuf,
}

impl Folders {
    pub fn from_env() -> Self {
        Self::from_lookup(|name| env::var_os(name).map(PathBuf::from))
    }

    /// Everything below one folder. For tests and sample data.
    pub fn below(root: &Path) -> Self {
        Self {
            config: root.join("config"),
            data: root.join("data"),
            state: root.join("state"),
            cache: root.join("cache"),
            runtime: root.join("run"),
        }
    }

    fn from_lookup(get: impl Fn(&str) -> Option<PathBuf>) -> Self {
        // The standard says to ignore relative paths.
        let absolute = |name| get(name).filter(|p| p.is_absolute());
        let home = absolute("HOME").unwrap_or_else(|| PathBuf::from("/"));
        let user = || std::fs::metadata("/proc/self").map_or(0, |m| m.uid());
        Self {
            config: absolute("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config")),
            data: absolute("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share")),
            state: absolute("XDG_STATE_HOME").unwrap_or_else(|| home.join(".local/state")),
            cache: absolute("XDG_CACHE_HOME").unwrap_or_else(|| home.join(".cache")),
            runtime: absolute("XDG_RUNTIME_DIR")
                .unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", user()))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_standard() {
        let folders = Folders::from_lookup(|name| {
            Some(PathBuf::from(match name {
                "HOME" => "/home/me",
                "XDG_DATA_HOME" => "/data",
                "XDG_CACHE_HOME" => "relative",
                _ => return None,
            }))
        });
        assert_eq!(folders.data, Path::new("/data"));
        assert_eq!(folders.cache, Path::new("/home/me/.cache"));
        assert_eq!(folders.config, Path::new("/home/me/.config"));
        assert!(folders.runtime.starts_with("/run/user"));
    }
}
