// SPDX-License-Identifier: GPL-3.0-or-later
//! Measurements that the user has as files.

use crate::config::without_target;
use crate::error::RepoError;
use crate::phonebook::{Phone, Samples, Variant};
use crate::repo::{Channel, Loaded};
use squig_core::measurement::MAX_BYTES;
use squig_core::{Curve, Measurement, MeasurementError};
use std::io::Read;
use std::path::{Path, PathBuf};
use url::Url;

/// Files with fewer rows are something else.
const MIN_ROWS: usize = 32;

/// The two sides of a headphone in files such as `Name L.txt` and `Name R.txt`.
const SIDES: [&str; 2] = ["L", "R"];

/// Name of a file without its ending.
fn stem(path: &Path) -> String {
    let name = path.file_stem().unwrap_or_default();
    name.to_string_lossy().trim().to_owned()
}

fn address(path: &Path) -> Result<String, RepoError> {
    let bad = || RepoError::BadAddress(path.display().to_string());
    let path = std::path::absolute(path).map_err(|_| bad())?;
    let url = Url::from_file_path(&path).map_err(|()| bad())?;
    Ok(url.to_string())
}

fn path(address: &str) -> Result<PathBuf, RepoError> {
    let url = Url::parse(address).ok().filter(|u| u.scheme() == "file");
    url.and_then(|url| url.to_file_path().ok())
        .ok_or_else(|| RepoError::BadAddress(address.to_owned()))
}

/// The files of both sides, if there are two next to each other.
fn pair(path: &Path) -> Option<[PathBuf; 2]> {
    let stem = stem(path);
    let side = |side: &str| stem.strip_suffix(&format!(" {side}")).map(str::to_owned);
    let name = SIDES.iter().find_map(|s| side(s))?;
    let ending = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()));
    let ending = ending.unwrap_or_default();
    let files = SIDES.map(|side| path.with_file_name(format!("{name} {side}{ending}")));
    files.iter().all(|file| file.is_file()).then_some(files)
}

fn read(path: &Path) -> Result<Curve, RepoError> {
    let name = path.display().to_string();
    let failed = |error: std::io::Error| RepoError::File {
        name: name.clone(),
        reason: error.to_string(),
    };
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path).map_err(failed)?;
    file.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    match Measurement::parse(&name, &bytes) {
        Ok(measurement) if measurement.points().len() >= MIN_ROWS => Ok(measurement.to_curve()),
        Err(MeasurementError::TooLarge { name }) => Err(RepoError::TooLarge(name)),
        _ => Err(RepoError::NotAMeasurement(name)),
    }
}

/// Whether the file of a variant is on this computer.
pub fn is_address(file: &str) -> bool {
    file.starts_with("file://")
}

/// A headphone that is measured in a file.
pub fn phone(file: &Path) -> Result<Phone, RepoError> {
    let (name, file) = match pair(file) {
        Some([left, _]) => (stem(&left).trim_end_matches(" L").to_owned(), left),
        None => (stem(file), file.to_owned()),
    };
    Ok(Phone {
        variants: vec![variant(&name, &address(&file)?)],
        name,
        ..Phone::default()
    })
}

pub fn variant(name: &str, address: &str) -> Variant {
    Variant {
        label: name.to_owned(),
        file: address.to_owned(),
        samples: Samples::Own,
    }
}

/// Name and address of a target in a file.
pub fn target(file: &Path) -> Result<(String, String), RepoError> {
    let stem = stem(file);
    Ok((without_target(&stem).to_owned(), address(file)?))
}

/// Loads a headphone. A single file belongs to the left side unless its name says otherwise, as on the websites.
pub fn load_phone(address: &str) -> Result<Loaded, RepoError> {
    let path = path(address)?;
    let files = match pair(&path) {
        Some([left, right]) => vec![("L", left), ("R", right)],
        None if stem(&path).ends_with(" R") => vec![("R", path)],
        None => vec![("L", path)],
    };
    let channels: Result<_, RepoError> = files
        .into_iter()
        .map(|(side, file)| {
            Ok(Channel {
                side: side.to_owned(),
                samples: vec![read(&file)?],
            })
        })
        .collect();
    Ok(Loaded {
        channels: channels?,
        stale: false,
    })
}

pub fn load_target(address: &str) -> Result<Loaded, RepoError> {
    Ok(Loaded {
        channels: vec![Channel {
            side: String::new(),
            samples: vec![read(&path(address)?)?],
        }],
        stale: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(count: usize, level: f64) -> String {
        let row = |n: usize| format!("{}, {level}\n", 20 + n * 10);
        (0..count).map(row).collect()
    }

    fn sides(address: &str) -> Vec<(String, f64)> {
        let loaded = load_phone(address).unwrap();
        let channels = loaded.channels.into_iter();
        channels
            .map(|c| (c.side, c.samples[0].levels()[0]))
            .collect()
    }

    #[test]
    fn finds_both_sides() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str| dir.path().join(name);
        std::fs::write(file("My 100% Phone L.txt"), rows(40, 70.0)).unwrap();
        std::fs::write(file("My 100% Phone R.txt"), rows(40, 80.0)).unwrap();
        std::fs::write(file("Alone R.csv"), rows(40, 60.0)).unwrap();
        std::fs::write(file("One.v2"), rows(40, 50.0)).unwrap();

        // Both files lead to the same headphone.
        let left = phone(&file("My 100% Phone L.txt")).unwrap();
        let right = phone(&file("My 100% Phone R.txt")).unwrap();
        assert_eq!(left, right);
        assert_eq!(left.full_name(), "My 100% Phone");
        assert!(is_address(&left.variants[0].file));
        assert_eq!(
            sides(&left.variants[0].file),
            [("L".to_owned(), 70.0), ("R".to_owned(), 80.0)]
        );

        let alone = phone(&file("Alone R.csv")).unwrap();
        assert_eq!(alone.name, "Alone R");
        assert_eq!(sides(&alone.variants[0].file), [("R".to_owned(), 60.0)]);
        let one = phone(&file("One.v2")).unwrap();
        assert_eq!(one.name, "One");
        assert_eq!(sides(&one.variants[0].file), [("L".to_owned(), 50.0)]);
    }

    #[test]
    fn names_targets_without_the_word() {
        let (name, address) = target(Path::new("/tmp/My Room Target.txt")).unwrap();
        assert_eq!(name, "My Room");
        assert_eq!(address, "file:///tmp/My%20Room%20Target.txt");
    }

    #[test]
    fn refuses_other_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Notes.txt");
        std::fs::write(&file, rows(31, 70.0)).unwrap();
        let address = address(&file).unwrap();
        assert!(matches!(
            load_target(&address),
            Err(RepoError::NotAMeasurement(_))
        ));
        std::fs::remove_file(&file).unwrap();
        assert!(matches!(load_target(&address), Err(RepoError::File { .. })));
        for other in ["https://a.squig.link/a.txt", "a.txt"] {
            assert!(matches!(load_phone(other), Err(RepoError::BadAddress(_))));
        }
    }
}
