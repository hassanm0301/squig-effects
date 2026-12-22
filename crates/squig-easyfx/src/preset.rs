// SPDX-License-Identifier: GPL-3.0-or-later
//! Preset files, which EasyEffects loads by name.

use crate::error::{At, EasyFxError, Setting};
use crate::plugin::{Channel, PluginId};
use crate::state::State;
use serde_json::{Map, Value, json};
use squig_core::{Band, FilterKind};
use squig_library::names::clean;
use std::fs;
use std::path::Path;

/// EasyEffects supports up to this many bands.
pub const MAX_BANDS: usize = 32;
/// Longest preset name that the socket accepts, in bytes.
const MAX_NAME: usize = 100;

pub(crate) const PREVIEW: &str = "Squig - Live preview";
pub(crate) const RESTORED: &str = "Squig - Restored setup";
/// The equalizer that the app creates.
pub(crate) const EQUALIZER: &str = "equalizer";
pub(crate) const MIDSIDE: &str = "midside_equalizer";

/// Number of the `APO (DR)` band mode, which uses the same formulas as the website.
pub(crate) const APO_MODE: u8 = 6;
const TYPES: [&str; 12] = [
    "Off",
    "Bell",
    "Hi-pass",
    "Hi-shelf",
    "Lo-pass",
    "Lo-shelf",
    "Notch",
    "Resonance",
    "Allpass",
    "Bandpass",
    "Ladder-pass",
    "Ladder-rej",
];
const MODES: [&str; 7] = [
    "RLC (BT)", "RLC (MT)", "BWC (BT)", "BWC (MT)", "LRX (BT)", "LRX (MT)", "APO (DR)",
];
const SLOPES: [&str; 4] = ["x1", "x2", "x3", "x4"];

/// What the app sends to EasyEffects.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EqSettings {
    pub preamp: f64,
    pub bands: Vec<Band>,
}

impl EqSettings {
    /// The bands that change the sound, after checking that EasyEffects accepts them.
    pub(crate) fn active_bands(&self) -> Result<Vec<Band>, EasyFxError> {
        if !(-36.0..=36.0).contains(&self.preamp) {
            return Err(EasyFxError::InvalidPreamp(self.preamp));
        }
        let mut active = Vec::new();
        for (i, band) in self.bands.iter().enumerate().filter(|(_, b)| b.is_active()) {
            for (setting, value, min, max) in [
                (Setting::Frequency, band.freq, 20.0, 20000.0),
                (Setting::Gain, band.gain, -36.0, 36.0),
                (Setting::Q, band.q, 0.1, 100.0),
            ] {
                if !(min..=max).contains(&value) {
                    return Err(EasyFxError::InvalidBand {
                        band: i + 1,
                        setting,
                        value,
                    });
                }
            }
            active.push(*band);
        }
        if active.len() > MAX_BANDS {
            return Err(EasyFxError::TooManyBands(active.len()));
        }
        Ok(active)
    }
}

/// Number of a band type, as used on the socket. No band is 0.
pub(crate) fn type_number(band: Option<&Band>) -> u8 {
    match band.map(|b| b.kind) {
        None => 0,
        Some(FilterKind::Peak) => 1,
        Some(FilterKind::HighShelf) => 3,
        Some(FilterKind::LowShelf) => 5,
    }
}

/// Name of the preset for an EQ.
pub fn preset_name(model: &str, eq: &str) -> String {
    clean(&format!("Squig - {model} - {eq}"), MAX_NAME)
}

/// A preset with one equalizer. `slots` is the smallest number of bands; those without a filter are off.
pub(crate) fn equalizer(
    eq: &EqSettings,
    slots: usize,
    blocklist: &[String],
) -> Result<Value, EasyFxError> {
    let active = eq.active_bands()?;
    let count = active.len().max(slots).max(1);
    let bands: Map<_, _> = (0..count)
        .map(|n| {
            let band = active.get(n);
            let settings = json!({
                "type": TYPES[usize::from(type_number(band))],
                "mode": MODES[usize::from(APO_MODE)],
                "slope": "x1",
                "solo": false,
                "mute": false,
                "frequency": band.map_or(1000.0, |b| b.freq),
                "gain": band.map_or(0.0, |b| b.gain),
                "q": band.map_or(1.0, |b| b.q),
                "width": 4.0,
            });
            (format!("band{n}"), settings)
        })
        .collect();
    Ok(json!({
        "output": {
            "blocklist": blocklist,
            "plugins_order": ["equalizer#0"],
            "equalizer#0": {
                "bypass": false,
                "input-gain": eq.preamp,
                "output-gain": 0.0,
                "mode": "IIR",
                "decramp": "Off",
                "split-channels": false,
                "balance": 0.0,
                "pitch-left": 0.0,
                "pitch-right": 0.0,
                "num-bands": count,
                "left": bands.clone(),
                "right": bands,
            },
        },
    }))
}

/// A preset that only creates the effects of a state. Their settings are sent afterwards, except for the
/// bands of mid/side equalizers, which only a preset can set.
pub(crate) fn skeleton(state: &State) -> Value {
    let empty = || -> Map<String, Value> {
        (0..MAX_BANDS)
            .map(|n| (format!("band{n}"), json!({})))
            .collect()
    };
    let mut output = Map::new();
    output.insert("blocklist".into(), json!(state.blocklist));
    output.insert("plugins_order".into(), json!(state.chain));
    for id in &state.chain {
        let mut effect = empty();
        if id.effect == EQUALIZER {
            effect = Map::new();
            effect.insert("left".into(), empty().into());
            effect.insert("right".into(), empty().into());
        } else if id.effect == MIDSIDE {
            let values = state.values.get(id);
            effect = Map::new();
            // EasyEffects only reads the bands in use, so all are, until the right number is set.
            effect.insert("num-bands".into(), json!(MAX_BANDS));
            for channel in [Channel::Mid, Channel::Side] {
                let saved = values.and_then(|v| v.channels.get(&channel));
                let mut bands = empty();
                for (property, value) in saved.into_iter().flatten() {
                    if let Some((band, key, value)) = band_setting(property, value)
                        && let Some(Value::Object(band)) = bands.get_mut(&format!("band{band}"))
                    {
                        band.insert(key.into(), value);
                    }
                }
                effect.insert(channel.name().into(), bands.into());
            }
        }
        output.insert(id.to_string(), effect.into());
    }
    json!({ "output": output })
}

/// Translates a setting such as `band3Type = 1` to how presets write it.
fn band_setting(property: &str, value: &str) -> Option<(usize, &'static str, Value)> {
    let rest = property.strip_prefix("band")?;
    let digits = rest.find(|c: char| !c.is_ascii_digit())?;
    let band = rest[..digits].parse().ok()?;
    let label = |labels: &[&str]| Some(json!(labels.get(value.parse::<usize>().ok()?)?));
    let real = || Some(json!(value.parse::<f64>().ok()?));
    let (key, value) = match &rest[digits..] {
        "Type" => ("type", label(&TYPES)?),
        "Mode" => ("mode", label(&MODES)?),
        "Slope" => ("slope", label(&SLOPES)?),
        "Solo" => ("solo", json!(value == "true")),
        "Mute" => ("mute", json!(value == "true")),
        "Frequency" => ("frequency", real()?),
        "Gain" => ("gain", real()?),
        "Q" => ("q", real()?),
        "Width" => ("width", real()?),
        _ => return None,
    };
    Some((band, key, value))
}

/// What matters about a preset that somebody else wrote.
pub(crate) struct PresetFile {
    output: Value,
}

impl PresetFile {
    pub fn read(path: &Path) -> Option<Self> {
        let preset: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        Some(Self {
            output: preset.get("output")?.clone(),
        })
    }

    fn chain(&self) -> Option<Vec<PluginId>> {
        serde_json::from_value(self.output.get("plugins_order")?.clone()).ok()
    }

    fn blocklist(&self) -> Option<Vec<String>> {
        serde_json::from_value(self.output.get("blocklist")?.clone()).ok()
    }

    /// Whether loading this preset gives the same effects as a state, apart from settings that can be sent
    /// afterwards.
    pub fn fits(&self, state: &State) -> bool {
        self.chain().as_ref() == Some(&state.chain)
            && self.blocklist().as_ref() == Some(&state.blocklist)
            // Its bands cannot be sent afterwards, so the values in the file might be too old.
            && !state.chain.iter().any(|id| id.effect == MIDSIDE)
    }
}

/// Writes a preset file.
pub(crate) fn write(path: &Path, preset: &Value) -> Result<(), EasyFxError> {
    squig_library::files::write_atomic(path, to_text(preset).as_bytes()).at(path)
}

pub(crate) fn to_text(preset: &Value) -> String {
    // The alternate form of a JSON value is indented and cannot fail.
    format!("{preset:#}\n")
}
