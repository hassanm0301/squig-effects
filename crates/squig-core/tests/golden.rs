// SPDX-License-Identifier: GPL-3.0-or-later
//! Compares the port with the output of the website's own functions.
//! `tools/golden/generate.mjs` made the data from synthetic curves.

#![allow(clippy::unwrap_used)]

use serde::Deserialize;
use squig_core::autoeq::{Options, search};
use squig_core::color::curve_color;
use squig_core::curve::has_imbalance;
use squig_core::filter::{Band, FilterKind, peak_gain, response};
use squig_core::smooth::Smoother;
use squig_core::{Curve, Measurement, Normalization, apo, grid};

const TOLERANCE: f64 = 0.01;

#[derive(Deserialize)]
struct Curves {
    grid: Vec<f64>,
    curves: Vec<Case>,
    equalized: Vec<Equalized>,
}

#[derive(Deserialize)]
struct Case {
    files: Vec<String>,
    raw: Vec<Vec<f64>>,
    smoothed: Vec<Vec<f64>>,
    smoothed_level_2_scale_3: Vec<f64>,
    average: Vec<f64>,
    norm_db: Vec<(f64, f64)>,
    norm_hz: Vec<(f64, f64)>,
    imbalance: bool,
    imbalance_shifted: bool,
}

#[derive(Deserialize)]
struct Equalized {
    bands: Vec<JsBand>,
    smoothed: Vec<Vec<f64>>,
}

#[derive(Deserialize)]
struct JsBand {
    #[serde(rename = "type")]
    kind: FilterKind,
    freq: f64,
    gain: f64,
    q: f64,
}

#[derive(Deserialize)]
struct Filters {
    bands: Vec<JsBand>,
    rate: f64,
    response: Vec<f64>,
    preamp: f64,
    graphic: Vec<(f64, f64)>,
}

#[derive(Deserialize)]
struct AutoEq {
    source: usize,
    target: usize,
    count: usize,
    options: JsOptions,
    bands: Vec<JsBand>,
}

#[derive(Deserialize)]
struct JsOptions {
    range: (f64, f64),
    q: (f64, f64),
    gain: (f64, f64),
}

fn load<T: serde::de::DeserializeOwned>(name: &str) -> T {
    let path = format!("{}/tests/golden/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn bands(js: &[JsBand]) -> Vec<Band> {
    js.iter()
        .map(|b| Band::new(b.kind, b.freq, b.gain, b.q))
        .collect()
}

fn assert_close(what: &str, ours: &[f64], theirs: &[f64]) {
    assert_eq!(ours.len(), theirs.len(), "{what}: length");
    let worst = ours
        .iter()
        .zip(theirs)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f64::max);
    assert!(worst < TOLERANCE, "{what}: differs by {worst} dB");
}

fn raw_curves(case: &Case) -> Vec<Curve> {
    case.files
        .iter()
        .map(|text| {
            Measurement::parse("golden", text.as_bytes())
                .unwrap()
                .to_curve()
        })
        .collect()
}

#[test]
fn curves_match() {
    let data: Curves = load("curves.json");
    assert_close("grid", grid(), &data.grid);
    let smoother = Smoother::new(5.0, 1.0);
    for (i, case) in data.curves.iter().enumerate() {
        let raw = raw_curves(case);
        let smoothed: Vec<Curve> = raw.iter().map(|c| smoother.apply(c)).collect();
        for side in 0..2 {
            assert_close(&format!("raw {i}"), raw[side].levels(), &case.raw[side]);
            assert_close(
                &format!("smooth {i}"),
                smoothed[side].levels(),
                &case.smoothed[side],
            );
        }
        let other = Smoother::new(2.0, 3.0).apply(&raw[0]);
        assert_close(
            &format!("smooth 2x3 {i}"),
            other.levels(),
            &case.smoothed_level_2_scale_3,
        );
        let average = Curve::average(&smoothed).unwrap();
        assert_close(&format!("average {i}"), average.levels(), &case.average);

        for &(phon, offset) in &case.norm_db {
            let ours = Normalization::Db(phon).offset(&smoothed);
            assert!(
                (ours - offset).abs() < TOLERANCE,
                "loudness {i} at {phon}: {ours} {offset}"
            );
        }
        for &(hz, offset) in &case.norm_hz {
            let ours = Normalization::Hz(hz).offset(&smoothed);
            assert!(
                (ours - offset).abs() < TOLERANCE,
                "level {i} at {hz} Hz: {ours} {offset}"
            );
        }
        assert_eq!(
            has_imbalance(&smoothed[0], &smoothed[1], 5.0),
            case.imbalance
        );
        let shifted = smoothed[1].shifted(4.0);
        assert_eq!(
            has_imbalance(&smoothed[0], &shifted, 5.0),
            case.imbalance_shifted
        );
    }
}

#[test]
fn equalized_curves_match() {
    let data: Curves = load("curves.json");
    let smoother = Smoother::new(5.0, 1.0);
    for (case, eq) in data.curves.iter().zip(&data.equalized) {
        for (raw, expected) in raw_curves(case).iter().zip(&eq.smoothed) {
            let ours = smoother.apply(&raw.with_eq(&bands(&eq.bands), 48000.0));
            assert_close("equalized", ours.levels(), expected);
        }
    }
}

#[test]
fn filters_match() {
    for case in load::<Vec<Filters>>("filters.json") {
        let bands = bands(&case.bands);
        assert_close(
            "response",
            &response(grid(), &bands, case.rate),
            &case.response,
        );
        assert!((peak_gain(&bands, case.rate) + case.preamp).abs() < TOLERANCE);
        let (freqs, gains): (Vec<f64>, Vec<f64>) =
            apo::graphic_eq(&bands, case.rate).into_iter().unzip();
        let (their_freqs, their_gains): (Vec<f64>, Vec<f64>) = case.graphic.into_iter().unzip();
        assert_eq!(freqs, their_freqs);
        assert_close("graphic EQ", &gains, &their_gains);
    }
}

#[test]
fn colors_match() {
    for (id, side, hex) in load::<Vec<(i32, f64, String)>>("colors.json") {
        assert_eq!(curve_color(id, side).hex(), hex, "curve {id}, side {side}");
    }
}

/// The phase 5 requirement: the same filters as the website, not just similar ones.
#[test]
fn autoeq_finds_the_same_filters() {
    let data: Curves = load("curves.json");
    let cases: Vec<AutoEq> = load("autoeq.json");
    assert_eq!(cases.len(), 10);
    let raw: Vec<Vec<Curve>> = data.curves.iter().map(raw_curves).collect();
    std::thread::scope(|scope| {
        for (i, case) in cases.iter().enumerate() {
            let (data, raw) = (&data, &raw);
            scope.spawn(move || {
                let level = |n: usize, channels: &[Curve]| {
                    let norm = data.curves[n].norm_db[0].1;
                    let shifted: Vec<Curve> = channels.iter().map(|c| c.shifted(norm)).collect();
                    if shifted.len() == 1 {
                        shifted[0].clone()
                    } else {
                        Curve::average(&shifted).unwrap()
                    }
                };
                let options = Options {
                    bands: case.count,
                    freq: case.options.range,
                    q: case.options.q,
                    gain: case.options.gain,
                };
                let from = level(case.source, &raw[case.source]);
                let to = level(case.target, &raw[case.target][..1]);
                let ours = search(&from, &to, &options, &|| false).unwrap();
                assert_eq!(ours, bands(&case.bands), "case {i}");
            });
        }
    });
}
