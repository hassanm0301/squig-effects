// SPDX-License-Identifier: GPL-3.0-or-later
//! Names of effects and their settings.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// An effect in the chain, written `equalizer#0`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PluginId {
    pub effect: String,
    pub instance: u32,
}

impl PluginId {
    pub fn new(effect: &str, instance: u32) -> Self {
        Self {
            effect: effect.to_owned(),
            instance,
        }
    }
}

impl fmt::Display for PluginId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.effect, self.instance)
    }
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("not the name of an effect: {0:?}")]
pub struct BadPluginId(String);

impl FromStr for PluginId {
    type Err = BadPluginId;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        text.split_once('#')
            .filter(|(effect, _)| {
                !effect.is_empty()
                    && effect
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            })
            .and_then(|(effect, instance)| Some(Self::new(effect, instance.parse().ok()?)))
            .ok_or_else(|| BadPluginId(text.to_owned()))
    }
}

impl TryFrom<String> for PluginId {
    type Error = BadPluginId;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<PluginId> for String {
    fn from(id: PluginId) -> Self {
        id.to_string()
    }
}

/// Part of an effect that has its own settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    Left,
    Right,
    /// The channels of the mid/side equalizer. The socket does not give access to them.
    Mid,
    Side,
}

impl Channel {
    pub fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Mid => "mid",
            Self::Side => "side",
        }
    }
}

/// Where a setting is, in the form the socket uses.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Address {
    pub plugin: PluginId,
    pub channel: Option<Channel>,
    pub property: String,
}

impl Address {
    pub fn new(plugin: &PluginId, property: &str) -> Self {
        Self {
            plugin: plugin.clone(),
            channel: None,
            property: property.to_owned(),
        }
    }

    pub fn on(plugin: &PluginId, channel: Channel, property: &str) -> Self {
        Self {
            channel: Some(channel),
            ..Self::new(plugin, property)
        }
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let PluginId { effect, instance } = &self.plugin;
        write!(f, "property:output:{effect}:{instance}:")?;
        if let Some(channel) = self.channel {
            write!(f, "{}:", channel.name())?;
        }
        f.write_str(&self.property)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_writes_names() {
        let id: PluginId = "stereo_tools#12".parse().unwrap();
        assert_eq!(id, PluginId::new("stereo_tools", 12));
        assert_eq!(id.to_string(), "stereo_tools#12");
        for bad in [
            "",
            "equalizer",
            "#0",
            "a#",
            "a#b",
            "a b#0",
            "a#0#left",
            "../a#0",
        ] {
            assert!(bad.parse::<PluginId>().is_err(), "{bad}");
        }
        assert_eq!(serde_json::to_string(&id).unwrap(), "\"stereo_tools#12\"");
    }

    #[test]
    fn writes_addresses() {
        let id = PluginId::new("equalizer", 1);
        assert_eq!(
            Address::new(&id, "bypass").to_string(),
            "property:output:equalizer:1:bypass"
        );
        assert_eq!(
            Address::on(&id, Channel::Left, "band0Gain").to_string(),
            "property:output:equalizer:1:left:band0Gain"
        );
    }
}
