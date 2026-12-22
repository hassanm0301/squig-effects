// SPDX-License-Identifier: GPL-3.0-or-later
//! Checks against the real EasyEffects. Run with
//! `tools/ee-sandbox.sh cargo test -p squig-easyfx --test sandbox -- --ignored --nocapture`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::{Map, Value, json};
use squig_core::{Band, FilterKind};
use squig_easyfx::{EasyEffects, EasyFxError, EqSettings, PluginId, State, Status};
use squig_library::folders::Folders;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const TABLE: &str = include_str!("../src/properties.txt");

/// The folder of the sandbox. Stops the test if it would use the user's own EasyEffects.
fn sandbox() -> PathBuf {
    let sandbox = PathBuf::from(std::env::var_os("EE_SANDBOX").expect("run this in the sandbox"));
    assert!(sandbox.starts_with("/tmp"));
    let folders = Folders::from_env();
    for folder in [
        &folders.runtime,
        &folders.data,
        &folders.config,
        &folders.state,
    ] {
        assert!(folder.starts_with(&sandbox));
    }
    sandbox
}

fn send(commands: &[String]) {
    let socket = Folders::from_env().runtime.join("EasyEffectsServer");
    let mut stream = BufReader::new(UnixStream::connect(socket).unwrap());
    for batch in commands.chunks(50) {
        let text = format!("{}\nget_last_loaded_preset:output\n", batch.join("\n"));
        stream.get_mut().write_all(text.as_bytes()).unwrap();
        stream.read_line(&mut String::new()).unwrap();
    }
}

fn sections() -> Vec<(&'static str, Vec<Vec<&'static str>>)> {
    let mut sections: Vec<(&str, Vec<_>)> = Vec::new();
    for line in TABLE
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        match line.strip_prefix('[') {
            Some(name) => sections.push((name.trim_end_matches(']'), Vec::new())),
            None => sections
                .last_mut()
                .unwrap()
                .1
                .push(line.split(' ').collect()),
        }
    }
    sections
}

/// A value that is neither the default nor a limit.
fn unusual(property: &[&str], n: usize) -> String {
    let limit = |i: usize| property.get(i).and_then(|t| t.parse::<f64>().ok());
    match (property[1], limit(2), limit(3)) {
        ("bool", ..) => (!n.is_multiple_of(3)).to_string(),
        ("real", Some(min), Some(max)) => {
            (min + (max - min) * (0.31 + 0.013 * (n % 9) as f64)).to_string()
        }
        ("int", Some(min), Some(max)) => ((min + (max - min) / 3.0) as i64 + 1).to_string(),
        ("text", ..) => format!("squig, tëst \\ {n}"),
        _ => "1".into(),
    }
}

fn version(ee: &EasyEffects) -> String {
    match ee.status() {
        Ok(Status::Running { version, .. }) => version,
        other => panic!("{other:?}"),
    }
}

/// Whether an effect exists in a version, written like `8.3.3`.
fn exists(effect: &str, version: &str) -> bool {
    let parts: Vec<u32> = version.split('.').map_while(|p| p.parse().ok()).collect();
    match effect.split('#').next().unwrap() {
        "midside_equalizer" => parts >= vec![8, 2, 9],
        "harmonizer" => parts >= vec![8, 3, 1],
        _ => true,
    }
}

/// Every effect at once, two of some, each with unusual settings. Returns the number of effects and of settings.
fn load_everything(folders: &Folders, version: &str) -> (usize, usize) {
    let sections = sections();
    let mut chain: Vec<_> = sections
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| *name != "equalizer_channel")
        .rev()
        .map(|name| format!("{name}#0"))
        .collect();
    chain.insert(3, "equalizer#1".into());
    chain.push("midside_equalizer#4".into());
    chain.retain(|id: &String| exists(id, version));

    let bands = |seed: usize| -> Map<String, Value> {
        (0..32)
            .map(|n| {
                let band = json!({ "type": (["Bell", "Notch", "Hi-shelf", "Ladder-pass"][n % 4]),
                    "mode": (["APO (DR)", "LRX (MT)", "BWC (BT)"][(n + seed) % 3]), "slope": "x3",
                    "solo": n == 5, "mute": n % 7 == 0, "gain": -11.37 + (n + seed) as f64 / 3.0,
                    "frequency": 33.3 * (n + 1) as f64, "q": 0.77 + n as f64, "width": 2.5 });
                (format!("band{n}"), band)
            })
            .collect()
    };
    let mut output =
        json!({ "blocklist": ["one", "two, with comma", "back\\slash"], "plugins_order": chain });
    for (i, id) in chain.iter().enumerate() {
        output[id] = match id.split('#').next().unwrap() {
            "equalizer" => json!({ "num-bands": 32, "left": bands(i), "right": bands(i + 1) }),
            "midside_equalizer" => {
                json!({ "num-bands": 11 + i % 5, "split-channels": true, "mid": bands(i), "side": bands(i + 1) })
            }
            // The multiband effects need every band to be present.
            _ => (0..32)
                .map(|n| (format!("band{n}"), json!({})))
                .collect::<Map<_, _>>()
                .into(),
        };
    }
    let preset = folders.data.join("easyeffects/output/Everything.json");
    fs::create_dir_all(preset.parent().unwrap()).unwrap();
    fs::write(preset, json!({ "output": output }).to_string()).unwrap();
    send(&["load_preset:output:Everything".into()]);

    let mut commands = Vec::new();
    for id in &chain {
        let (effect, instance) = id.split_once('#').unwrap();
        for (name, properties) in &sections {
            let channels: &[&str] = match (*name, effect) {
                ("equalizer_channel", "equalizer") => &["left:", "right:"],
                (name, effect) if name == effect => &[""],
                _ => continue,
            };
            for channel in channels {
                for (n, property) in properties.iter().enumerate() {
                    // The number of bands of the mid/side equalizers stays as in the preset.
                    if effect == "midside_equalizer" && property[0] == "numBands" {
                        continue;
                    }
                    commands.push(format!(
                        "set_property:output:{effect}:{instance}:{channel}{}:{}",
                        property[0],
                        unusual(property, n)
                    ));
                }
            }
        }
    }
    send(&commands);
    std::thread::sleep(Duration::from_millis(500));
    (chain.len(), commands.len())
}

fn eq() -> EqSettings {
    let mut bands: Vec<_> = (0..20)
        .map(|n| {
            let n = f64::from(n);
            Band::new(
                FilterKind::Peak,
                31.7 * 1.35f64.powf(n),
                -6.1 + n / 2.0,
                0.3 + n / 7.0,
            )
        })
        .collect();
    bands[0].kind = FilterKind::LowShelf;
    bands[19].kind = FilterKind::HighShelf;
    bands[7].enabled = false;
    EqSettings {
        preamp: -5.7,
        bands,
    }
}

/// Stops the EasyEffects of this sandbox, and no other one.
fn kill_easyeffects(sandbox: &str) {
    let mark = format!("EE_SANDBOX={sandbox}");
    let mut killed = 0;
    for process in fs::read_dir("/proc").unwrap().flatten() {
        let path = process.path();
        let is_easyeffects =
            fs::read_to_string(path.join("comm")).is_ok_and(|name| name.trim() == "easyeffects");
        if !is_easyeffects {
            continue;
        }
        let environment = fs::read(path.join("environ")).unwrap_or_default();
        if environment.split(|b| *b == 0).any(|v| v == mark.as_bytes()) {
            let pid = process.file_name();
            assert!(
                Command::new("kill")
                    .arg("-9")
                    .arg(pid)
                    .status()
                    .unwrap()
                    .success()
            );
            killed += 1;
        }
    }
    assert_eq!(killed, 1);
}

fn start_easyeffects(ee: &EasyEffects) {
    ee.start().unwrap();
    let start = Instant::now();
    while !matches!(ee.status(), Ok(Status::Running { .. })) {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "{:?}",
            ee.status()
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn assert_same(before: &State, after: &State) {
    let differences = before.differences(after);
    let detail: Vec<_> = differences
        .iter()
        .map(|a| format!("{a}: {:?} became {:?}", before.value(a), after.value(a)))
        .collect();
    assert!(detail.is_empty(), "{detail:#?}");
    assert_eq!(before.chain, after.chain);
    assert_eq!(before.blocklist, after.blocklist);
    assert_eq!(before.bypassed, after.bypassed);
}

#[test]
#[ignore = "needs tools/ee-sandbox.sh"]
fn every_effect_survives() {
    let sandbox = sandbox();
    let folders = Folders::from_env();
    let ee = EasyEffects::new(&folders);
    let version = version(&ee);
    println!("EasyEffects {version}");

    let (effects, sent) = load_everything(&folders, &version);
    ee.set_bypassed(true).unwrap();
    let before = ee.state().unwrap();
    let values = before.values.values();
    let total: usize = values
        .map(|v| v.settings.len() + v.channels.values().map(|c| c.len()).sum::<usize>())
        .sum();
    println!(
        "{} effects, {total} settings, {sent} of them set",
        before.chain.len()
    );
    assert_eq!(before.chain.len(), effects);
    assert!(effects >= 32);
    assert_eq!(before.blocklist.len(), 3);
    if exists("midside_equalizer", &version) {
        let midside = &before.values[&PluginId::new("midside_equalizer", 4)];
        let mut channels = midside.channels.values();
        assert!(channels.all(|bands| bands.len() > 80), "{midside:?}");
    }
    assert_same(&before, &ee.state().unwrap());

    // Apply, read back, undo.
    let start = Instant::now();
    let applied = ee
        .apply(&eq(), "Squig - Tëst 水 - All", None, None)
        .unwrap();
    println!("applied in {:?}", start.elapsed());
    let active = ee.state().unwrap();
    assert_eq!(active.chain, [PluginId::new("equalizer", 0)]);
    assert_eq!(active.blocklist, before.blocklist);
    assert_eq!(active.values[&active.chain[0]].band_count(), Some(19));
    let start = Instant::now();
    let restored = ee.restore(&applied.backup).unwrap();
    println!("restored in {:?}", start.elapsed());
    assert!(
        restored.differences.is_empty(),
        "{:?}",
        restored.differences
    );
    let after = ee.state().unwrap();
    assert_same(&before, &after);
    // Only the preset of the EQ is left.
    let presets = fs::read_dir(ee.paths().preset("x").parent().unwrap()).unwrap();
    let presets: Vec<_> = presets.map(|entry| entry.unwrap().file_name()).collect();
    println!("presets afterwards: {presets:?}");
    assert!(!ee.paths().preset("Squig - Restored setup").exists());

    // Live preview with changes, then back.
    let mut quiet = eq();
    let mut preview = ee.start_preview(&quiet).unwrap();
    for step in 0..30 {
        quiet.preamp -= 0.1;
        quiet.bands[3].gain += 0.1;
        quiet.bands[4].freq += f64::from(step);
        ee.update_preview(&mut preview, &quiet).unwrap();
    }
    let live = ee.state().unwrap();
    let left = &live.values[&live.chain[0]].channels[&squig_easyfx::Channel::Left];
    assert_eq!(left["band4Frequency"], quiet.bands[4].freq.to_string());
    ee.stop_preview(&preview.backup).unwrap();
    assert_same(&before, &ee.state().unwrap());

    // A folder that cannot be written.
    let output = folders.data.join("easyeffects/output");
    fs::set_permissions(&output, fs::Permissions::from_mode(0o500)).unwrap();
    let error = ee.apply(&eq(), "Blocked", None, None).unwrap_err();
    fs::set_permissions(&output, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(matches!(error.error, EasyFxError::File { .. }) && error.unchanged);
    assert_same(&before, &ee.state().unwrap());

    // EasyEffects dies at different moments. After a restart the backup brings everything back.
    for delay in [0, 3, 8, 15, 30, 100] {
        let box_name = sandbox.to_string_lossy().into_owned();
        let before = ee.state().unwrap();
        // Nothing can go wrong before the backup is there.
        let count = squig_easyfx::Backup::list(ee.paths()).len();
        let backups = ee.paths().backups.clone();
        let killer = std::thread::spawn(move || {
            while fs::read_dir(&backups).unwrap().count() == count {
                std::thread::sleep(Duration::from_millis(5));
            }
            std::thread::sleep(Duration::from_millis(delay));
            kill_easyeffects(&box_name);
        });
        let result = ee.apply(&eq(), "Interrupted", None, None);
        killer.join().unwrap();
        std::thread::sleep(Duration::from_millis(200));
        assert!(
            matches!(ee.status(), Ok(Status::NotRunning(_))),
            "{:?}",
            ee.status()
        );
        assert_eq!(ee.state(), Err(EasyFxError::NotRunning));
        start_easyeffects(&ee);
        let backup = match result {
            Ok(applied) => applied.backup,
            Err(error) => {
                println!(
                    "killed after {delay} ms: {}, effects unchanged: {}",
                    error.error, error.unchanged
                );
                error.backup.unwrap()
            }
        };
        let restored = ee.restore(&backup).unwrap();
        assert!(
            restored.differences.is_empty(),
            "{:?}",
            restored.differences
        );
        assert_same(&before, &ee.state().unwrap());
    }
}

#[test]
#[ignore = "needs a normal user account and `unshare`"]
fn a_full_disk_changes_nothing() {
    let Some(folder) = std::env::var_os("SQUIG_SMALL_DISK").map(PathBuf::from) else {
        // Runs this test again inside a private file system of a few hundred kilobytes.
        let dir = tempfile::tempdir().unwrap();
        for size in ["80k", "120k", "160k", "8m"] {
            let status = Command::new("unshare")
                .args(["-Urm", "sh", "-c"])
                .arg("mount -t tmpfs -o size=$1 tmpfs \"$2\" && shift 2 && exec \"$@\"")
                .args(["sh", size])
                .arg(dir.path())
                .arg(std::env::current_exe().unwrap())
                .args([
                    "--ignored",
                    "--exact",
                    "a_full_disk_changes_nothing",
                    "--nocapture",
                ])
                .env("SQUIG_SMALL_DISK", dir.path())
                .env("SQUIG_IS_LARGE", if size == "8m" { "1" } else { "" })
                .stdin(Stdio::null())
                .status()
                .unwrap();
            assert!(status.success(), "{size}");
        }
        return;
    };
    // The app's own data is on the small disk, EasyEffects stays where it is.
    let mut folders = Folders::from_env();
    sandbox();
    let real = EasyEffects::new(&folders);
    load_everything(&folders, &version(&real));
    let before = real.state().unwrap();
    let presets = folders.data.join("easyeffects");
    folders.data = folder;
    std::os::unix::fs::symlink(presets, folders.data.join("easyeffects")).unwrap();
    let ee = EasyEffects::new(&folders);
    let result = ee.apply(&eq(), "Full disk", None, None);
    if std::env::var("SQUIG_IS_LARGE").unwrap() == "1" {
        real.restore(&result.unwrap().backup).unwrap();
    } else {
        let error = result.unwrap_err();
        println!("{}", error.error);
        assert!(matches!(error.error, EasyFxError::File { .. }) && error.unchanged);
        // No unfinished backup is left behind.
        assert_eq!(
            fs::read_dir(&ee.paths().backups).map_or(0, Iterator::count),
            0
        );
    }
    assert_same(&before, &real.state().unwrap());
}
