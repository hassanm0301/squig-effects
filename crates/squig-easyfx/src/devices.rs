// SPDX-License-Identifier: GPL-3.0-or-later
//! Sound devices, and rules that load a preset when one of them becomes active.

use crate::error::EasyFxError;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::process::{Command, Stdio};

/// An output device with the socket or connection it uses, such as *Headphones*.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Device {
    pub node: String,
    pub description: String,
    pub route: String,
}

impl Device {
    /// Path of the rule for this device, relative to the EasyEffects data folder.
    pub(crate) fn rule_path(&self) -> String {
        let part = |text: &str| text.replace('/', "_");
        format!(
            "autoload/output/{}:{}.json",
            part(&self.node),
            part(&self.route)
        )
    }

    pub(crate) fn rule(&self, preset: &str) -> Value {
        json!({
            "device": self.node,
            "device-description": self.description,
            "device-profile": self.route,
            "preset-name": preset,
        })
    }
}

/// Asks PipeWire for the devices.
pub(crate) fn list() -> Result<Vec<Device>, EasyFxError> {
    let failed = |reason: String| EasyFxError::Devices(reason);
    let output = Command::new("pw-dump")
        .stdin(Stdio::null())
        .output()
        .map_err(|error| failed(format!("pw-dump: {error}")))?;
    if !output.status.success() {
        let text = String::from_utf8_lossy(&output.stderr);
        return Err(failed(text.trim().to_owned()));
    }
    let objects = serde_json::from_slice(&output.stdout).map_err(|e| failed(e.to_string()))?;
    Ok(parse(&objects))
}

/// Finds hardware outputs that are connected through a known route.
fn parse(objects: &Value) -> Vec<Device> {
    let objects = objects.as_array().map_or(&[][..], Vec::as_slice);
    let cards: HashMap<u64, &Value> = objects
        .iter()
        .filter(|o| o["type"] == "PipeWire:Interface:Device")
        .filter_map(|o| Some((o["id"].as_u64()?, o)))
        .collect();
    objects
        .iter()
        .filter_map(|node| {
            let properties = &node["info"]["props"];
            if properties["media.class"] != "Audio/Sink" {
                return None;
            }
            let card = cards.get(&properties["device.id"].as_u64()?)?;
            let routes = card["info"]["params"]["Route"].as_array()?;
            let socket = &properties["card.profile.device"];
            let route = routes.iter().find(|route| {
                route["direction"] == "Output"
                    && (socket.is_null() || route["device"].is_null() || route["device"] == *socket)
            })?;
            let text = |value: &Value| value.as_str().map(str::to_owned);
            let name = text(&properties["node.name"])?;
            Some(Device {
                description: text(&properties["node.description"]).unwrap_or_else(|| name.clone()),
                route: text(&route["description"]).or_else(|| text(&route["name"]))?,
                node: name,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_nodes_with_their_route() {
        let route = |direction: &str, device: u32, description: &str| {
            json!({ "direction": direction, "device": device, "description": description,
                    "name": "analog" })
        };
        let node = |id: u32, name: &str, card: Value, socket: u32| {
            json!({ "id": id, "type": "PipeWire:Interface:Node", "info": { "props": {
                "media.class": "Audio/Sink", "node.name": name, "node.description": "Card",
                "device.id": card, "card.profile.device": socket } } })
        };
        let devices = parse(&json!([
            node(1, "headphones", json!(10), 2),
            node(2, "hdmi", json!(10), 5),
            node(3, "virtual", Value::Null, 0),
            { "id": 10, "type": "PipeWire:Interface:Device", "info": { "params": { "Route": [
                route("Input", 2, "Microphone"), route("Output", 2, "Line/Out"),
                route("Output", 3, "Speakers")] } } },
            { "id": 11, "type": "PipeWire:Interface:Metadata" },
        ]));
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].route, "Line/Out");
        assert_eq!(
            devices[0].rule_path(),
            "autoload/output/headphones:Line_Out.json"
        );
        let rule = devices[0].rule("P");
        assert_eq!(rule["device-profile"], "Line/Out");
        assert_eq!(rule["preset-name"], "P");
        assert!(parse(&json!({})).is_empty());
    }
}
