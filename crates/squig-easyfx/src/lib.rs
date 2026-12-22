// SPDX-License-Identifier: GPL-3.0-or-later
//! Presets, backup, restore and live control of EasyEffects.

mod backup;
mod devices;
mod easyeffects;
mod error;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
mod paths;
mod plugin;
mod preset;
mod program;
mod rc;
mod socket;
mod state;
mod table;

pub use backup::{Backup, Reason};
pub use devices::Device;
pub use easyeffects::{Applied, ApplyError, EasyEffects, Preview, Restored, Status};
pub use error::{EasyFxError, Setting};
pub use paths::Paths;
pub use plugin::{Address, Channel, PluginId};
pub use preset::{EqSettings, MAX_BANDS, preset_name};
pub use state::{PluginValues, State};
