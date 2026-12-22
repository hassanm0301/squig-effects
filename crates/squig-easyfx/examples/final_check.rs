// SPDX-License-Identifier: GPL-3.0-or-later
//! Applies a barely audible EQ to the EasyEffects of this user, restores the earlier effects, and compares every
//! setting and file. Only the preset that it made is deleted. The backups stay.
//!
//! Usage: `cargo run -p squig-easyfx --example final_check -- --my-own-easyeffects`

use squig_core::{Band, FilterKind};
use squig_easyfx::{Channel, EasyEffects, EqSettings, State, Status};
use squig_library::folders::Folders;
use std::collections::BTreeMap;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const NAME: &str = "Squig - Final check";

type Files = BTreeMap<PathBuf, Vec<u8>>;

fn main() -> ExitCode {
    let is_sandbox = std::env::var_os("EE_SANDBOX").is_some();
    if !is_sandbox && std::env::args().nth(1).as_deref() != Some("--my-own-easyeffects") {
        eprintln!("This changes the effects of the EasyEffects you use for a moment.");
        eprintln!("Add --my-own-easyeffects if you want that.");
        return ExitCode::from(2);
    }
    match check() {
        Ok(true) => {
            println!("PASS: everything is as before");
            ExitCode::SUCCESS
        }
        Ok(false) => {
            println!("FAIL: something differs. The backup stays where it is.");
            ExitCode::FAILURE
        }
        Err(error) => {
            println!("FAIL: {error}");
            ExitCode::FAILURE
        }
    }
}

fn check() -> Result<bool, Box<dyn Error>> {
    let folders = Folders::from_env();
    let ee = EasyEffects::new(&folders);
    let Status::Running { version, .. } = ee.status()? else {
        return Err("EasyEffects is not running".into());
    };
    let preset = ee.paths().preset(NAME);
    if preset.exists() {
        return Err(format!("{} exists already", preset.display()).into());
    }

    let before = ee.state()?;
    let files = read_files(&ee, &folders);
    println!("EasyEffects {version}, {} files", files.len());
    describe("before", &before);

    let eq = EqSettings {
        preamp: 0.0,
        bands: vec![Band::new(FilterKind::Peak, 1000.0, -1.0, 1.0)],
    };
    let applied = ee.apply(&eq, NAME, None, None).map_err(|e| e.error)?;
    println!("backup {}", applied.backup.time());
    let active = ee.state();
    // Nothing may stop the way back from here on.
    let restored = ee.restore(&applied.backup)?;
    let after = ee.state()?;

    let active = active?;
    describe("with the EQ", &active);
    let is_applied = active.chain.len() == 1
        && [Channel::Left, Channel::Right].iter().all(|channel| {
            let values = &active.values[&active.chain[0]].channels[channel];
            let number = |name: &str| values[name].parse::<f64>().unwrap_or(f64::NAN);
            (number("band0Frequency") - 1000.0).abs() < 1e-6
                && (number("band0Gain") + 1.0).abs() < 1e-6
                && (number("band0Q") - 1.0).abs() < 1e-6
        });
    println!("the EQ was active: {is_applied}");

    describe("after", &after);
    let differences = before.differences(&after);
    for address in &differences {
        println!(
            "  {address}: {:?} became {:?}",
            before.value(address),
            after.value(address)
        );
    }
    for address in &restored.differences {
        println!("  reported by restore: {address}");
    }
    let is_same = differences.is_empty()
        && restored.differences.is_empty()
        && before.chain == after.chain
        && before.blocklist == after.blocklist
        && before.bypassed == after.bypassed;
    println!("all settings are the same: {is_same}");
    if before.preset != after.preset {
        println!(
            "the last preset was {:?} and is {:?}",
            before.preset, after.preset
        );
    }

    if is_same && is_applied {
        std::fs::remove_file(&preset)?;
    }
    // EasyEffects counts how often a preset was used, and a restore may need a preset of its own.
    let expected = [
        ee.paths().db.clone(),
        ee.paths().preset("Squig - Restored setup"),
    ];
    let changed = compare(&files, &read_files(&ee, &folders));
    let files_are_same = changed
        .iter()
        .all(|path| expected.iter().any(|e| path.starts_with(e)));
    println!("the presets and rules of the user are the same: {files_are_same}");
    Ok(is_same && is_applied && files_are_same)
}

fn describe(when: &str, state: &State) {
    let count: usize = state
        .values
        .values()
        .map(|v| v.settings.len() + v.channels.values().map(BTreeMap::len).sum::<usize>())
        .sum();
    let chain: Vec<_> = state.chain.iter().map(ToString::to_string).collect();
    println!(
        "{when}: preset {:?}, bypassed: {}, {} blocked apps, {count} settings in {chain:?}",
        state.preset,
        state.bypassed,
        state.blocklist.len()
    );
}

/// Presets, rules and saved settings of EasyEffects.
fn read_files(ee: &EasyEffects, folders: &Folders) -> Files {
    let mut files = Files::new();
    collect(&folders.data.join("easyeffects"), &mut files);
    collect(&ee.paths().db, &mut files);
    files
}

fn collect(folder: &Path, files: &mut Files) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, files);
        } else if let Ok(content) = std::fs::read(&path) {
            files.insert(path, content);
        }
    }
}

/// Prints and returns what changed.
fn compare(before: &Files, after: &Files) -> Vec<PathBuf> {
    let mut changed = Vec::new();
    for path in before
        .keys()
        .chain(after.keys().filter(|p| !before.contains_key(*p)))
    {
        let (old, new) = (before.get(path), after.get(path));
        if old == new {
            continue;
        }
        changed.push(path.clone());
        println!("  file {} differs:", path.display());
        let lines = |content: Option<&Vec<u8>>| -> Vec<String> {
            let text = String::from_utf8_lossy(content.map_or(&[][..], Vec::as_slice));
            text.lines().map(str::to_owned).collect()
        };
        let (old, new) = (lines(old), lines(new));
        old.iter()
            .filter(|l| !new.contains(l))
            .for_each(|l| println!("    - {l}"));
        new.iter()
            .filter(|l| !old.contains(l))
            .for_each(|l| println!("    + {l}"));
    }
    changed
}
