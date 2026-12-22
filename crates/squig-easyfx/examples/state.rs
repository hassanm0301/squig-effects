// SPDX-License-Identifier: GPL-3.0-or-later
//! Prints everything that EasyEffects has active, as JSON, to compare it before and after a change.
//!
//! Only reads, except that it makes EasyEffects save its settings, as a backup does. Bands that are not in use
//! are left out, because EasyEffects changes them by itself.

use serde_json::{Map, Value, json};
use squig_easyfx::{EasyEffects, PluginValues};
use squig_library::folders::Folders;

fn is_used(setting: &str, bands: usize) -> bool {
    let number: String = setting
        .strip_prefix("band")
        .unwrap_or_default()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    !number.parse::<usize>().is_ok_and(|n| n >= bands)
}

fn used(values: &PluginValues) -> PluginValues {
    let bands = values.band_count().unwrap_or(usize::MAX);
    let mut values = values.clone();
    values.settings.retain(|name, _| is_used(name, bands));
    for channel in values.channels.values_mut() {
        channel.retain(|name, _| is_used(name, bands));
    }
    values
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let state = EasyEffects::new(&Folders::from_env()).state()?;
    let mut effects = Map::new();
    for (id, values) in &state.values {
        effects.insert(id.to_string(), serde_json::to_value(used(values))?);
    }
    let chain: Vec<String> = state.chain.iter().map(ToString::to_string).collect();
    let state: Value = json!({
        "preset": state.preset,
        "bypassed": state.bypassed,
        "chain": chain,
        "blocklist": state.blocklist,
        "effects": effects,
    });
    println!("{}", serde_json::to_string_pretty(&state)?);
    Ok(())
}
