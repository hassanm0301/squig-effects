// SPDX-License-Identifier: GPL-3.0-or-later
//! Everything that makes up the user's output effects.
//!
//! EasyEffects cannot save a preset on request, so the app collects the state itself. Settings are read live over
//! the socket. The order of the effects is only in the files that EasyEffects writes when its window closes.

use crate::error::{At, EasyFxError};
use crate::paths::Paths;
use crate::plugin::{Address, Channel, PluginId};
use crate::preset::{EQUALIZER, MIDSIDE};
use crate::rc::{Rc, SavedChain};
use crate::socket::Connection;
use crate::table;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Highest number of copies of one effect that is looked for.
const INSTANCES: u32 = 10;
/// The stand-in used by tests reacts at once.
pub(crate) const IS_FAKE: bool = cfg!(any(test, feature = "fake"));

/// Values by name of the setting, written as EasyEffects does.
pub type Settings = BTreeMap<String, String>;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct State {
    /// Name of the preset loaded last. Empty if there is none.
    pub preset: String,
    pub bypassed: bool,
    /// The effects, first one first.
    pub chain: Vec<PluginId>,
    /// Apps that EasyEffects leaves alone.
    pub blocklist: Vec<String>,
    pub values: BTreeMap<PluginId, PluginValues>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PluginValues {
    pub settings: Settings,
    /// Settings of single channels. For a mid/side equalizer only values that differ from the default.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub channels: BTreeMap<Channel, Settings>,
}

impl PluginValues {
    /// Number of bands in use, for effects that have a choice.
    pub fn band_count(&self) -> Option<usize> {
        self.settings.get("numBands")?.parse().ok()
    }
}

/// Whether a setting belongs to a band that is not in use. EasyEffects changes those by itself.
pub(crate) fn is_unused(property: &str, band_count: Option<usize>) -> bool {
    let number = property.strip_prefix("band").map(|rest| {
        let end = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        rest[..end].parse::<usize>()
    });
    matches!((number, band_count), (Some(Ok(number)), Some(count)) if number >= count)
}

impl State {
    /// Reads the current state. The effects are the same afterwards.
    pub fn read(connection: &mut Connection, paths: &Paths) -> Result<Self, EasyFxError> {
        let preset = connection.last_preset()?;
        let bypassed = connection.bypassed()?;
        save_to_disk(connection, paths)?;
        let saved = SavedChain::read(&paths.db).at(&paths.db)?;
        if saved.preset != preset {
            return Err(EasyFxError::Unreadable);
        }
        let mut chain = Vec::with_capacity(saved.chain.len());
        for name in &saved.chain {
            match name.parse::<PluginId>() {
                Ok(id) if table::properties(&id.effect).is_some() => chain.push(id),
                _ => return Err(EasyFxError::UnknownEffect(name.clone())),
            }
        }
        let mut values = read_values(connection, &chain)?;
        read_midside_bands(paths, &mut values)?;
        Ok(Self {
            preset,
            bypassed,
            chain,
            blocklist: saved.blocklist,
            values,
        })
    }

    /// Settings in this state that `other` has with a different value or not at all.
    pub fn differences(&self, other: &Self) -> Vec<Address> {
        let mut differences = Vec::new();
        for (id, values) in &self.values {
            let count = values.band_count();
            let others = other.values.get(id);
            let parts = std::iter::once((None, &values.settings))
                .chain(values.channels.iter().map(|(c, s)| (Some(*c), s)));
            for (channel, settings) in parts {
                let theirs = others.and_then(|o| match channel {
                    None => Some(&o.settings),
                    Some(channel) => o.channels.get(&channel),
                });
                for (property, value) in settings {
                    if theirs.and_then(|t| t.get(property)) != Some(value)
                        && !is_unused(property, count)
                    {
                        differences.push(Address {
                            plugin: id.clone(),
                            channel,
                            property: property.clone(),
                        });
                    }
                }
            }
        }
        differences
    }

    pub fn value(&self, address: &Address) -> Option<&str> {
        let values = self.values.get(&address.plugin)?;
        let settings = match address.channel {
            None => &values.settings,
            Some(channel) => values.channels.get(&channel)?,
        };
        settings.get(&address.property).map(String::as_str)
    }
}

/// Makes EasyEffects write its state to disk, which it does when its window closes. Showing and hiding the
/// window in one step takes a few hundredths of a second, too short for it to appear.
///
/// If the window is open it must stay so. To find out, one gain is changed by an inaudible amount for a moment:
/// the files only change if there is something to save and a window to close.
fn save_to_disk(connection: &mut Connection, paths: &Paths) -> Result<(), EasyFxError> {
    let command = |text: &str| text.to_owned();
    let Some(id) = any_effect(connection)? else {
        // No effect was ever active, so there is no gain to change.
        return connection.send(&[command("show_window"), command("hide_window")]);
    };
    let gain = Address::new(&id, "outputGain");
    let old = connection
        .get(std::slice::from_ref(&gain))?
        .pop()
        .flatten()
        .ok_or(EasyFxError::Unreadable)?;
    let value: f64 = old.parse().map_err(|_| EasyFxError::Unreadable)?;
    // Never the same twice, because the last one may still be on disk.
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let change = f64::from(now.map_or(0, |t| t.subsec_nanos()) % 100_000 + 1) * 1e-11;
    let marker = if value > 0.0 {
        value - change
    } else {
        value + change
    };
    connection.set([(&gain, marker.to_string().as_str())])?;

    let before = file_stamps(&paths.db);
    let mut save = || -> Result<bool, EasyFxError> {
        connection.send(&[command("hide_window")])?;
        if file_stamps(&paths.db) != before {
            connection.send(&[command("show_window")])?;
            return Ok(true);
        }
        connection.send(&[command("show_window"), command("hide_window")])?;
        Ok(file_stamps(&paths.db) != before)
    };
    let saved = save();
    connection.set([(&gain, old.as_str())])?;
    if saved? {
        Ok(())
    } else {
        Err(EasyFxError::Unreadable)
    }
}

/// Finds an effect that is or was active. EasyEffects keeps the settings of removed effects until it quits.
fn any_effect(connection: &mut Connection) -> Result<Option<PluginId>, EasyFxError> {
    let candidates: Vec<_> = table::effects()
        .flat_map(|effect| (0..INSTANCES).map(move |n| PluginId::new(effect, n)))
        .collect();
    let known = connection.has(&candidates)?;
    Ok(candidates
        .into_iter()
        .zip(known)
        .find_map(|(id, known)| known.then_some(id)))
}

/// Changes whenever a file is written.
fn file_stamps(folder: &Path) -> BTreeMap<OsString, (u64, i64, i64)> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return BTreeMap::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let data = std::fs::metadata(entry.path()).ok()?;
            let stamp = (data.ino(), data.mtime(), data.mtime_nsec());
            Some((entry.file_name(), stamp))
        })
        .collect()
}

/// Reads every setting of the given effects.
pub(crate) fn read_values(
    connection: &mut Connection,
    chain: &[PluginId],
) -> Result<BTreeMap<PluginId, PluginValues>, EasyFxError> {
    let mut addresses = Vec::new();
    for id in chain {
        let properties = table::properties(&id.effect)
            .ok_or_else(|| EasyFxError::UnknownEffect(id.effect.clone()))?;
        addresses.extend(properties.iter().map(|p| Address::new(id, p.name)));
        if id.effect == EQUALIZER {
            for channel in [Channel::Left, Channel::Right] {
                addresses.extend(
                    table::channel_properties()
                        .iter()
                        .map(|p| Address::on(id, channel, p.name)),
                );
            }
        }
    }
    let answers = connection.get(&addresses)?;
    let mut values: BTreeMap<_, _> = chain
        .iter()
        .map(|id| (id.clone(), PluginValues::default()))
        .collect();
    for (address, answer) in addresses.into_iter().zip(answers) {
        let (Some(answer), Some(plugin)) = (answer, values.get_mut(&address.plugin)) else {
            continue;
        };
        match address.channel {
            None => &mut plugin.settings,
            Some(channel) => plugin.channels.entry(channel).or_default(),
        }
        .insert(address.property, answer);
    }
    Ok(values)
}

/// Reads the bands of mid/side equalizers. The socket does not give access to them, so they come from disk.
fn read_midside_bands(
    paths: &Paths,
    values: &mut BTreeMap<PluginId, PluginValues>,
) -> Result<(), EasyFxError> {
    if !values.keys().any(|id| id.effect == MIDSIDE) {
        return Ok(());
    }
    let file = paths.db.join("equalizerrc");
    let rc = Rc::read(&file).at(&file)?;
    for (id, plugin) in values.iter_mut().filter(|(id, _)| id.effect == MIDSIDE) {
        let count = plugin.band_count();
        for channel in [Channel::Mid, Channel::Side] {
            let mut bands = rc.group(&format!(
                "[soe][Equalizer#{}#{}]",
                id.instance,
                channel.name()
            ));
            bands.retain(|property, _| property.starts_with("band") && !is_unused(property, count));
            plugin.channels.insert(channel, bands);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_unused_bands() {
        assert!(is_unused("band3Gain", Some(3)));
        assert!(!is_unused("band2Gain", Some(3)));
        assert!(!is_unused("band31Gain", None));
        assert!(!is_unused("bandwidth", Some(3)));
        assert!(!is_unused("inputGain", Some(1)));
    }

    #[test]
    fn lists_differences() {
        let id = PluginId::new("equalizer", 0);
        let state = |gain: &str, unused: &str| State {
            values: [(
                id.clone(),
                PluginValues {
                    settings: [("numBands".into(), "1".into())].into(),
                    channels: [(
                        Channel::Left,
                        [
                            ("band0Gain".into(), gain.into()),
                            ("band1Gain".into(), unused.into()),
                        ]
                        .into(),
                    )]
                    .into(),
                },
            )]
            .into(),
            ..State::default()
        };
        assert!(state("1", "0").differences(&state("1", "5")).is_empty());
        let different = state("1", "0").differences(&state("2", "0"));
        assert_eq!(different, [Address::on(&id, Channel::Left, "band0Gain")]);
        assert_eq!(state("1", "0").value(&different[0]), Some("1"));
        assert_eq!(state("1", "0").differences(&State::default()).len(), 2);
    }
}
