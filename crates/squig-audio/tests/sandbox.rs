// SPDX-License-Identifier: GPL-3.0-or-later
//! Plays tones through the real EasyEffects and measures what comes out. Run with
//! `tools/ee-sandbox.sh cargo test -p squig-audio --test sandbox -- --ignored --nocapture`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use squig_audio::{Controls, Mixer, Sound, play};
use squig_core::{Band, FilterKind, filter};
use squig_easyfx::{EasyEffects, EqSettings};
use squig_library::folders::Folders;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

const RATE: f64 = 48000.0;

struct Service(Child);

impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Starts PipeWire's PulseAudio service, which the sandbox does not have by itself.
fn start_pulse() -> Service {
    let folders = Folders::from_env();
    assert!(
        folders.runtime.starts_with("/tmp"),
        "run this in the sandbox"
    );
    assert!(std::env::var_os("PULSE_SERVER").is_none());
    let mut command = Command::new("pipewire-pulse");
    command.stdout(Stdio::null()).stderr(Stdio::null());
    let service = Service(command.spawn().unwrap());
    for _ in 0..50 {
        if folders.runtime.join("pulse/native").exists() {
            return service;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("pipewire-pulse does not start");
}

/// Records what the sound card would get. Returns the level of the wave on both sides, in dB.
fn record() -> [f64; 2] {
    let mut recorder = Command::new("pw-record")
        .args(["--target", "sandbox_sink", "-P", "stream.capture.sink=true"])
        .args([
            "--raw",
            "--rate",
            "48000",
            "--channels",
            "2",
            "--format",
            "f32",
            "-",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // The first moments may be silent.
    let mut bytes = vec![0; 8 * (RATE * 0.8) as usize];
    let read = recorder.stdout.take().unwrap().read_exact(&mut bytes);
    recorder.kill().unwrap();
    recorder.wait().unwrap();
    read.unwrap();
    let samples: Vec<f64> = bytes
        .as_chunks()
        .0
        .iter()
        .map(|b| f64::from(f32::from_le_bytes(*b)))
        .collect();
    let part = &samples[samples.len() / 2..];
    [0, 1].map(|side| {
        let power: f64 = part.iter().skip(side).step_by(2).map(|x| x.powi(2)).sum();
        // The peak of a sine wave is higher than its power by √2.
        20.0 * (4.0 * power / part.len() as f64).sqrt().log10()
    })
}

#[test]
#[ignore = "needs tools/ee-sandbox.sh"]
fn easyeffects_changes_the_sound_as_the_graph_shows() {
    let _pulse = start_pulse();
    let ee = EasyEffects::new(&Folders::from_env());
    let settings = EqSettings {
        preamp: -4.0,
        bands: vec![
            Band::new(FilterKind::LowShelf, 105.0, 5.0, 0.7),
            Band::new(FilterKind::Peak, 1000.0, -12.0, 1.4),
            Band::new(FilterKind::Peak, 3300.0, 4.0, 3.0),
            Band::new(FilterKind::HighShelf, 9000.0, -6.0, 0.7),
        ],
    };
    let flat = EqSettings {
        preamp: 0.0,
        bands: Vec::new(),
    };

    let controls = Arc::new(Controls::default());
    controls.set_level(0.25, 3.0);
    let mixer = Mixer::new(&Sound::Tone, Arc::clone(&controls)).unwrap();
    let speaker = std::thread::spawn(move || play(mixer));
    std::thread::sleep(Duration::from_millis(500));
    assert!(!speaker.is_finished(), "{:?}", speaker.join());

    let freqs = [50.0, 1000.0, 3300.0, 12000.0];
    let measure = |eq: &EqSettings, name: &str| {
        ee.apply(eq, name, None, None).unwrap();
        freqs.map(|freq| {
            controls.set_tone(freq, (20.0, 20000.0), false);
            std::thread::sleep(Duration::from_millis(1200));
            record()
        })
    };
    let before = measure(&flat, "Flat");
    let after = measure(&settings, "Test");
    let expected = filter::response(&freqs, &settings.bands, RATE);
    let volume = 20.0 * 0.25_f64.log10();
    for (n, freq) in freqs.iter().enumerate() {
        println!(
            "{freq} Hz: {:.2?} -> {:.2?}, expected {:.2}",
            before[n],
            after[n],
            expected[n] - 4.0
        );
        // The volume and the balance arrive as they were set.
        assert!((before[n][0] - volume + 3.0).abs() < 0.1);
        assert!((before[n][1] - volume).abs() < 0.1);
        for (before, after) in before[n].iter().zip(after[n]) {
            assert!((after - before - (expected[n] - 4.0)).abs() < 0.2);
        }
    }
    controls.stop();
    assert_eq!(speaker.join().unwrap(), Ok(()));
}
