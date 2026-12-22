// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;
use crate::fake::Fake;
use serde_json::{Value, json};
use squig_core::{Band, FilterKind};
use std::os::unix::fs::PermissionsExt;

struct Setup {
    fake: Fake,
    ee: EasyEffects,
    folders: Folders,
    _dir: tempfile::TempDir,
}

fn setup() -> Setup {
    let dir = tempfile::Builder::new()
        .prefix("sq")
        .tempdir_in("/tmp")
        .unwrap();
    let folders = Folders::below(dir.path());
    let fake = Fake::start(&folders);
    let ee = EasyEffects::with_program(&folders, Some(fake.program("8.3.3")));
    Setup {
        fake,
        ee,
        folders,
        _dir: dir,
    }
}

fn eq(preamp: f64, bands: &[(f64, f64, f64)]) -> EqSettings {
    EqSettings {
        preamp,
        bands: bands
            .iter()
            .map(|&(freq, gain, q)| Band::new(FilterKind::Peak, freq, gain, q))
            .collect(),
    }
}

/// A chain of three effects with settings that no preset holds.
fn user_effects(fake: &Fake) {
    let bands: serde_json::Map<_, _> = (0..32).map(|n| (format!("band{n}"), json!({}))).collect();
    fake.load(
        "Mine",
        &json!({ "output": {
            "blocklist": ["app, x"],
            "plugins_order": ["limiter#0", "equalizer#0", "limiter#2"],
            "limiter#0": {}, "limiter#2": {},
            "equalizer#0": { "left": bands, "right": bands },
        }}),
    );
    let mut inner = fake.lock();
    inner.set("limiter:2:inputGain", "-3.25");
    inner.set("equalizer:0:left:band31Gain", "7.5");
    inner.set("equalizer:0:numBands", "31");
    inner.set("equalizer:0:right:band3Gain", "-1");
}

fn snapshot(ee: &EasyEffects) -> State {
    ee.state().unwrap()
}

#[test]
fn applies_and_undoes() {
    let setup = setup();
    let (fake, ee) = (&setup.fake, &setup.ee);
    user_effects(fake);
    fake.lock().bypassed = true;
    let before = snapshot(ee);
    assert_eq!(before.chain.len(), 3);
    assert_eq!(before.blocklist, ["app, x"]);

    let eq = eq(
        -4.2,
        &[(105.0, 3.0, 0.7), (200.0, 0.0, 1.0), (4000.5, -2.5, 4.0)],
    );
    let applied = ee.apply(&eq, "Squig - A - B", None, None).unwrap();
    assert_eq!(applied.rule_error, None);
    {
        let inner = fake.lock();
        assert_eq!(inner.preset, "Squig - A - B");
        assert_eq!(inner.chain.len(), 1);
        assert_eq!(inner.blocklist, ["app, x"]);
        assert_eq!(inner.get("equalizer:0:numBands"), "2");
        assert_eq!(inner.get("equalizer:0:inputGain"), "-4.2");
        assert_eq!(inner.get("equalizer:0:right:band1Frequency"), "4000.5");
        assert_eq!(inner.get("equalizer:0:left:band1Mode"), "6");
        assert!(!inner.bypassed);
    }

    let restored = ee.restore(&applied.backup).unwrap();
    assert!(restored.differences.is_empty());
    let after = snapshot(ee);
    assert!(before.differences(&after).is_empty());
    assert_eq!((&after.preset, after.bypassed), (&"Mine".to_owned(), true));
    assert_eq!(after.chain, before.chain);

    // Restoring can be undone as well.
    ee.restore(&restored.backup.unwrap()).unwrap();
    assert_eq!(fake.lock().preset, "Squig - A - B");
    assert_eq!(Backup::list(ee.paths()).len(), 3);
}

#[test]
fn uses_its_own_preset_when_the_users_has_changed() {
    let setup = setup();
    let (fake, ee) = (&setup.fake, &setup.ee);
    user_effects(fake);
    let before = snapshot(ee);
    let applied = ee.apply(&eq(0.0, &[]), "New", None, None).unwrap();
    fs::write(
        ee.paths().preset("Mine"),
        r#"{"output":{"plugins_order":[]}}"#,
    )
    .unwrap();
    ee.restore(&applied.backup).unwrap();
    assert_eq!(fake.lock().preset, RESTORED);
    // It has no values and must not be offered in EasyEffects.
    assert!(!ee.paths().preset(RESTORED).exists());
    let after = snapshot(ee);
    assert_eq!(after.chain, before.chain);
    assert_eq!(after.blocklist, before.blocklist);
    assert!(before.differences(&after).is_empty());
}

#[test]
fn an_empty_chain_can_be_restored() {
    let setup = setup();
    let (fake, ee) = (&setup.fake, &setup.ee);
    let applied = ee.apply(&eq(0.0, &[]), "New", None, None).unwrap();
    assert_eq!(fake.lock().get("equalizer:0:numBands"), "1");
    assert_eq!(fake.lock().get("equalizer:0:left:band0Type"), "0");
    ee.restore(&applied.backup).unwrap();
    assert!(snapshot(ee).chain.is_empty());
}

#[test]
fn mid_side_bands_come_from_disk() {
    for window_open in [false, true] {
        let setup = setup();
        let (fake, ee) = (&setup.fake, &setup.ee);
        let bands = |gain: f64| -> Value {
            (0..3)
                .map(|n| {
                    (
                        format!("band{n}"),
                        json!({ "gain": gain, "type": "Bell", "frequency": 100.5 }),
                    )
                })
                .collect::<serde_json::Map<_, _>>()
                .into()
        };
        let effect = json!({ "num-bands": 3, "mid": bands(2.0), "side": bands(-3.0) });
        fake.load(
            "Mine",
            &json!({ "output": { "blocklist": [], "plugins_order": ["midside_equalizer#1"],
                                 "midside_equalizer#1": effect } }),
        );
        fake.lock().window_open = window_open;

        let before = snapshot(ee);
        let values = &before.values[&PluginId::new("midside_equalizer", 1)];
        assert_eq!(values.channels[&Channel::Mid]["band2Gain"], "2.0");
        assert_eq!(values.channels[&Channel::Side]["band0Gain"], "-3.0");
        assert_eq!(fake.lock().window_open, window_open);

        let applied = ee.apply(&eq(0.0, &[]), "New", None, None).unwrap();
        let restored = ee.restore(&applied.backup).unwrap();
        assert!(restored.differences.is_empty());
        assert!(before.differences(&snapshot(ee)).is_empty());
    }
}

#[test]
fn reads_what_is_active_now() {
    let setup = setup();
    let (fake, ee) = (&setup.fake, &setup.ee);
    user_effects(fake);
    for window_open in [false, true] {
        for removed in [0, 1] {
            // The user removes an effect. The preset, the files and the socket still have it.
            fake.lock().save();
            fake.lock().chain.remove(removed);
            fake.lock().window_open = window_open;
            let state = snapshot(ee);
            assert_eq!(state.chain, fake.lock().chain);
            assert_eq!(state.preset, "Mine");
            assert_eq!(fake.lock().window_open, window_open);
            assert_eq!(fake.lock().get("limiter:2:inputGain"), "-3.25");
            assert_eq!(fake.lock().get("equalizer:0:outputGain"), "0");
            user_effects(fake);
        }
    }
}

#[test]
fn an_unknown_effect_stops_the_backup() {
    let setup = setup();
    let (fake, ee) = (&setup.fake, &setup.ee);
    user_effects(fake);
    fake.lock().chain.push(PluginId::new("brand_new", 0));
    let error = ee.apply(&eq(0.0, &[]), "New", None, None).unwrap_err();
    let unknown = EasyFxError::UnknownEffect("brand_new#0".into());
    assert_eq!(error, ApplyError::from(unknown));
    assert_eq!(fake.lock().preset, "Mine");
}

#[test]
fn a_refused_setting_brings_the_old_effects_back() {
    let setup = setup();
    let (fake, ee) = (&setup.fake, &setup.ee);
    user_effects(fake);
    let before = snapshot(ee);
    fake.lock().stubborn = Some("band0Q".into());
    let eq = eq(0.0, &[(100.0, 1.0, 1.0)]);
    let error = ee.apply(&eq, "New", None, None).unwrap_err();
    let EasyFxError::NotTaken(settings) = error.error else {
        panic!("{:?}", error.error);
    };
    assert_eq!(settings.len(), 2);
    assert!(settings[0].contains("left:band0Q = 0"), "{settings:?}");
    assert!(error.unchanged);
    assert!(before.differences(&snapshot(ee)).is_empty());
    assert_eq!(fake.lock().preset, "Mine");
}

#[test]
fn an_impossible_eq_changes_nothing() {
    let setup = setup();
    let (fake, ee) = (&setup.fake, &setup.ee);
    user_effects(fake);
    fake.lock().log.clear();
    let too_many: Vec<_> = (0..33).map(|n| (100.0 + f64::from(n), 1.0, 1.0)).collect();
    for eq in [
        eq(0.0, &[(10.0, 1.0, 1.0)]),
        eq(0.0, &[(100.0, 40.0, 1.0)]),
        eq(0.0, &[(100.0, 1.0, 0.05)]),
        eq(f64::NAN, &[]),
        eq(0.0, &too_many),
    ] {
        let error = ee.apply(&eq, "New", None, None).unwrap_err();
        assert!(error.unchanged && error.backup.is_none());
    }
    assert!(fake.lock().log.is_empty());
    assert!(Backup::list(ee.paths()).is_empty());
}

#[test]
fn reports_what_is_wrong_with_easyeffects() {
    let setup = setup();
    let (fake, ee, folders) = (&setup.fake, &setup.ee, &setup.folders);
    assert!(matches!(ee.status(), Ok(Status::Running { .. })));
    let status = |program| EasyEffects::with_program(folders, program).status();
    assert_eq!(status(None), Ok(Status::NotInstalled));
    let old = Some(fake.program("8.1.0"));
    assert_eq!(status(old), Ok(Status::TooOld("8.1.0".into())));

    fs::remove_file(&ee.paths().socket).unwrap();
    let ee = EasyEffects::with_program(folders, Some(fake.program("8.3.3")));
    assert_eq!(ee.status(), Ok(Status::NotRunning("8.3.3".into())));
    let error = ee.apply(&eq(0.0, &[]), "New", None, None).unwrap_err();
    assert_eq!(error.error, EasyFxError::NotRunning);
    assert!(error.unchanged);
    assert_eq!(ee.state(), Err(EasyFxError::NotRunning));
}

#[test]
fn survives_a_crash_at_any_moment() {
    // Counts the commands of one run, then stops after each tenth of them.
    let total = {
        let setup = setup();
        let (fake, ee) = (&setup.fake, &setup.ee);
        user_effects(fake);
        fake.lock().quit_after = Some(usize::MAX);
        ee.apply(&eq(0.0, &[(100.0, 1.0, 1.0)]), "New", None, None)
            .unwrap();
        usize::MAX - fake.lock().quit_after.unwrap()
    };
    for step in 0..=10 {
        let setup = setup();
        let (fake, ee) = (&setup.fake, &setup.ee);
        user_effects(fake);
        fake.lock().quit_after = Some((total - 1) * step / 10);
        let error = ee
            .apply(&eq(0.0, &[(100.0, 1.0, 1.0)]), "New", None, None)
            .unwrap_err();
        assert!(
            matches!(error.error, EasyFxError::Stopped | EasyFxError::NotRunning),
            "{error:?}"
        );
        // Without a finished backup nothing was loaded.
        let loaded = fake.lock().log.iter().any(|l| l.starts_with("load_preset"));
        assert!(!loaded || error.backup.is_some());
        assert_eq!(error.unchanged, !loaded);
    }
}

#[test]
fn a_folder_that_cannot_be_written_changes_nothing() {
    let setup = setup();
    let (fake, ee) = (&setup.fake, &setup.ee);
    user_effects(fake);
    let set_mode = |folder: &Path, mode| {
        fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
    };
    let backups = ee.paths().backups.parent().unwrap().to_owned();
    fs::create_dir_all(&backups).unwrap();
    for folder in [backups, ee.paths().easyeffects.join("output")] {
        set_mode(&folder, 0o500);
        if fs::write(folder.join("probe"), "").is_ok() {
            // Root can write anywhere.
            return;
        }
        fake.lock().log.clear();
        let error = ee.apply(&eq(0.0, &[]), "New", None, None).unwrap_err();
        set_mode(&folder, 0o700);
        assert!(matches!(error.error, EasyFxError::File { .. }), "{error:?}");
        assert!(error.unchanged);
        assert_eq!(fake.lock().preset, "Mine");
    }
}

#[test]
fn rules_and_overwritten_presets_are_undone() {
    let setup = setup();
    let (fake, ee) = (&setup.fake, &setup.ee);
    user_effects(fake);
    let device = Device {
        node: "alsa/card".into(),
        description: "Card".into(),
        route: "Headphones".into(),
    };
    let rule = ee
        .paths()
        .easyeffects
        .join("autoload/output/alsa_card:Headphones.json");
    fs::write(ee.paths().preset("New"), "old preset").unwrap();
    let applied = ee.apply(&eq(0.0, &[]), "New", Some(&device), None).unwrap();
    let written: Value = serde_json::from_slice(&fs::read(&rule).unwrap()).unwrap();
    assert_eq!(written["preset-name"], "New");
    ee.restore(&applied.backup).unwrap();
    assert!(!rule.exists());
    assert_eq!(fs::read(ee.paths().preset("New")).unwrap(), b"old preset");

    // A rule that was there before comes back.
    fs::write(&rule, "old rule").unwrap();
    let applied = ee.apply(&eq(0.0, &[]), "New", Some(&device), None).unwrap();
    ee.restore(&applied.backup).unwrap();
    assert_eq!(fs::read(&rule).unwrap(), b"old rule");
}

#[test]
fn a_preview_follows_the_eq_and_ends_as_it_began() {
    let setup = setup();
    let (fake, ee) = (&setup.fake, &setup.ee);
    user_effects(fake);
    let before = snapshot(ee);
    let first = eq(-6.0, &[(100.0, 6.0, 1.0)]);
    let mut preview = ee.start_preview(&first).unwrap();
    assert_eq!(fake.lock().get("equalizer:0:numBands"), "20");
    assert!(ee.is_previewing().unwrap());
    assert_eq!(
        ee.interrupted_preview().unwrap().folder,
        preview.backup.folder
    );

    // Louder bands: the input gets quieter first.
    fake.lock().log.clear();
    let louder = eq(-8.0, &[(100.0, 8.0, 1.0), (3000.0, 2.0, 2.0)]);
    ee.update_preview(&mut preview, &louder).unwrap();
    let log = std::mem::take(&mut fake.lock().log);
    assert_eq!(log[0], "set_property:output:equalizer:0:inputGain:-8");
    assert_eq!(log.len(), 1 + 2 + 2 * 4);
    assert_eq!(fake.lock().get("equalizer:0:right:band1Type"), "1");

    // Quieter bands: the input gets louder last. A removed band is switched off.
    ee.update_preview(&mut preview, &first).unwrap();
    let log = std::mem::take(&mut fake.lock().log);
    assert_eq!(
        log.last().unwrap(),
        "set_property:output:equalizer:0:inputGain:-6"
    );
    assert_eq!(fake.lock().get("equalizer:0:left:band1Type"), "0");
    ee.update_preview(&mut preview, &first).unwrap();
    assert!(fake.lock().log.is_empty());

    let restored = ee.stop_preview(&preview.backup).unwrap();
    assert!(restored.differences.is_empty());
    assert!(before.differences(&snapshot(ee)).is_empty());
    assert_eq!(ee.interrupted_preview(), None);
    assert!(!ee.paths().preset(PREVIEW).exists());
}

#[test]
fn a_preview_respects_other_presets() {
    let setup = setup();
    let (fake, ee) = (&setup.fake, &setup.ee);
    user_effects(fake);
    let mut preview = ee.start_preview(&eq(0.0, &[])).unwrap();
    fake.lock().log.clear();
    let preset = fs::read(ee.paths().preset("Mine")).unwrap();
    fake.load("Other", &serde_json::from_slice(&preset).unwrap());
    let changed = EasyFxError::PresetChanged("Other".into());
    let update = ee.update_preview(&mut preview, &eq(-1.0, &[]));
    assert_eq!(update, Err(changed.clone()));
    assert_eq!(ee.stop_preview(&preview.backup), Err(changed));
    assert_eq!(fake.lock().preset, "Other");
    assert_eq!(ee.interrupted_preview(), None);
    assert!(fake.lock().log.is_empty());
}

#[test]
fn applying_during_a_preview_keeps_the_first_backup() {
    let setup = setup();
    let (fake, ee) = (&setup.fake, &setup.ee);
    user_effects(fake);
    let before = snapshot(ee);
    fs::write(ee.paths().preset("New"), "old preset").unwrap();
    let preview = ee.start_preview(&eq(0.0, &[])).unwrap();
    let applied = ee
        .apply(&eq(-1.0, &[]), "New", None, Some(&preview))
        .unwrap();
    assert_eq!(applied.backup.folder, preview.backup.folder);
    assert_eq!(ee.interrupted_preview(), None);
    assert_eq!(Backup::list(ee.paths()).len(), 1);
    ee.restore(&applied.backup).unwrap();
    assert!(before.differences(&snapshot(ee)).is_empty());
    assert_eq!(fs::read(ee.paths().preset("New")).unwrap(), b"old preset");
}

#[test]
fn an_interrupted_preview_is_found_again() {
    let setup = setup();
    let (fake, ee, folders) = (&setup.fake, &setup.ee, &setup.folders);
    user_effects(fake);
    let before = snapshot(ee);
    drop(ee.start_preview(&eq(-1.0, &[(50.0, 1.0, 1.0)])).unwrap());

    let next = EasyEffects::with_program(folders, Some(fake.program("8.3.3")));
    let backup = next.interrupted_preview().unwrap();
    assert!(next.is_previewing().unwrap());
    next.stop_preview(&backup).unwrap();
    assert!(before.differences(&snapshot(&next)).is_empty());

    fs::write(&next.paths().preview_marker, "/nowhere").unwrap();
    assert_eq!(next.interrupted_preview(), None);
    assert!(!next.paths().preview_marker.exists());
}
