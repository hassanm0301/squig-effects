// SPDX-License-Identifier: GPL-3.0-or-later
//! What the interface can ask for.

use crate::editor::BandChange;
use crate::graph::{Key, Sample, Side};
use serde::{Deserialize, Serialize};
use squig_core::plot::{Scale, Zoom};
use squig_library::WindowSettings;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Page {
    #[default]
    Browse,
    Equalizer,
    Library,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Answer {
    Save,
    Discard,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NormalizationMode {
    /// What the repo uses.
    Repo,
    Db,
    Hz,
}

/// What the keys and the mouse wheel change step by step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Knob {
    Freq,
    Gain,
    Q,
}

/// Formats that other programs read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    /// Parametric filters of Equalizer APO.
    Apo,
    /// One line with many points.
    Graphic,
}

/// One request, written in JSON as `{"action": "show", "phone": 3, "add": true}`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Action {
    // The window
    Page {
        page: Page,
    },
    Dismiss {
        id: u32,
    },
    /// Presses the button of a message.
    MessageButton {
        id: u32,
    },
    /// Answers the question about unsaved changes.
    Unsaved {
        answer: Answer,
    },
    Quit,
    /// Remembers the size of the window and its parts.
    Window(WindowSettings),
    OpenLink {
        link: String,
    },

    // Repos
    FilterRepos {
        text: String,
        kind: String,
    },
    OpenRepo {
        id: String,
    },
    /// Tries again after an error, or asks the server for changes.
    Reload,
    RefreshSites,
    AddRepo {
        address: String,
    },
    RemoveRepo {
        id: String,
    },
    Favourite {
        id: String,
    },

    // Models and curves
    Search {
        text: String,
    },
    Show {
        phone: usize,
        #[serde(default)]
        add: bool,
    },
    ToggleTarget {
        name: String,
    },
    Remove {
        key: Key,
    },
    Retry {
        key: Key,
    },
    Side {
        key: Key,
        side: Side,
    },
    Sample {
        key: Key,
        sample: Sample,
    },
    Variant {
        key: Key,
        variant: usize,
    },
    Offset {
        key: Key,
        offset: f64,
    },
    Hide {
        key: Key,
    },
    Pin {
        key: Key,
    },
    Recolor {
        key: Key,
    },
    /// Makes a curve the baseline, or stops that. Without a key there is no baseline any more.
    Baseline {
        #[serde(default)]
        key: Option<Key>,
    },
    /// The same with an adjustable target as it was before its adjustments.
    PlainBaseline {
        key: Key,
    },
    /// Subtracts a target from a measurement. An empty name means none.
    Compensate {
        key: Key,
        target: String,
    },
    /// Shows the adjustments of this target.
    AdjustTarget {
        key: Key,
    },
    /// Changes one adjustment of a target.
    Adjust {
        key: Key,
        id: String,
        value: f64,
    },
    /// Changes all adjustments to those of a preset, or to 0 without a name.
    AdjustPreset {
        key: Key,
        #[serde(default)]
        name: Option<String>,
    },

    // The graph
    Area {
        left: f64,
        top: f64,
        width: f64,
        height: f64,
        /// Room that a number below the graph needs.
        #[serde(default)]
        label: f64,
    },
    Zoom {
        zoom: Zoom,
    },
    /// Shows the preference bounds of the open repo.
    Bounds {
        on: bool,
    },
    /// Shows the names of the curves on the graph.
    Labels {
        on: bool,
    },
    /// Shows measurements from the user's own files.
    AddFiles {
        files: Vec<String>,
        #[serde(default)]
        target: bool,
    },
    /// Saves a measurement or target as text.
    SaveCurve {
        key: Key,
        file: String,
    },
    /// Shows the average of all headphones under this name, or hides it.
    Average {
        #[serde(default)]
        name: Option<String>,
    },
    /// Saves the graph as a picture, PNG or SVG.
    ExportImage {
        file: String,
        /// A remark to write below the graph.
        #[serde(default)]
        note: String,
    },
    /// Width and height of names in the font of the interface.
    LabelSizes {
        sizes: BTreeMap<String, (f64, f64)>,
    },
    /// Without a scale, the repo's own is used.
    Scale {
        scale: Option<Scale>,
    },
    Normalization {
        mode: NormalizationMode,
        #[serde(default)]
        value: Option<f64>,
    },
    Smoothing {
        level: f64,
    },
    SampleRate {
        rate: f64,
    },

    // The equalizer
    Equalize {
        key: Key,
    },
    EqualizerVariant {
        variant: usize,
    },
    /// Chooses the target by its name. An empty name means none.
    EqualizerTarget {
        name: String,
    },
    NewEq,
    OpenEq {
        path: String,
    },
    RenameEq {
        name: String,
    },
    SaveEq,
    ChangeBand {
        band: usize,
        #[serde(flatten)]
        change: BandChange,
        /// Number of the drag that this change belongs to.
        #[serde(default)]
        gesture: Option<u32>,
    },
    /// Moves a band to a place on the graph.
    DragBand {
        band: usize,
        x: f64,
        y: f64,
        gesture: u32,
    },
    /// Changes the selected band, or the given one, by a number of steps.
    Nudge {
        #[serde(default)]
        band: Option<usize>,
        knob: Knob,
        steps: f64,
        #[serde(default)]
        fine: bool,
    },
    AddBand,
    /// Adds a peak at a place on the graph.
    AddPoint {
        x: f64,
        y: f64,
    },
    RemoveBand {
        band: usize,
    },
    BandCount {
        count: usize,
    },
    SelectBand {
        band: Option<usize>,
    },
    Preamp {
        #[serde(default)]
        auto: Option<bool>,
        #[serde(default)]
        db: Option<f64>,
    },
    Flat,
    Sort,
    Undo,
    Redo,
    /// Searches for bands that bring the headphone close to the target, and replaces the present ones.
    AutoEq {
        limits: squig_core::autoeq::Options,
    },
    CancelAutoEq,
    /// Replaces the bands with those in a file for Equalizer APO.
    ImportEq {
        file: String,
    },
    /// Writes the open EQ, or one from the library, to a file for other programs.
    ExportEq {
        file: String,
        format: Format,
        #[serde(default)]
        path: Option<String>,
    },

    // The library
    /// Shows the EQs in one model's folder, or all of them.
    LibraryModel {
        #[serde(default)]
        folder: Option<String>,
    },
    /// Opens an EQ of any model in the equalizer.
    OpenSaved {
        path: String,
    },
    /// Opens the apply dialog for an EQ in the library.
    ApplySaved {
        path: String,
    },
    RenameSaved {
        path: String,
        name: String,
    },
    DuplicateSaved {
        path: String,
    },
    /// Moves an EQ to the trash.
    DeleteSaved {
        path: String,
    },

    // EasyEffects
    Poll,
    StartEffects,
    ToggleEffects,
    /// Opens the apply dialog.
    PrepareApply,
    CancelApply,
    /// Turns the live preview on or off.
    Preview {
        on: bool,
    },
    /// Decides what happens with the effects of a preview that never ended.
    InterruptedPreview {
        restore: bool,
    },
    Apply {
        name: String,
        /// Number of the device in the dialog's list, to load the EQ automatically for it.
        #[serde(default)]
        device: Option<usize>,
    },
    Restore {
        backup: String,
    },

    // Listening
    PlaySound,
    StopSound,
    /// Chooses what is played.
    Sound {
        kind: SoundKind,
        #[serde(default)]
        file: Option<String>,
    },
    /// The volume goes from 0 to 1. The balance is in dB, positive for the right side.
    SoundLevel {
        #[serde(default)]
        volume: Option<f64>,
        #[serde(default)]
        balance: Option<f64>,
    },
    Tone {
        #[serde(default)]
        frequency: Option<f64>,
        #[serde(default)]
        from: Option<f64>,
        #[serde(default)]
        to: Option<f64>,
        #[serde(default)]
        sweep: Option<bool>,
    },
    SeekSound {
        seconds: f64,
    },

    // Preferences
    OpenPreferences,
    ClearBackups,
    ClearCache,
    /// Changes where EQs are saved. The existing ones are moved or stay where they are.
    LibraryFolder {
        folder: String,
        #[serde(rename = "move")]
        move_eqs: bool,
    },
    AutoEqLimits {
        limits: squig_core::autoeq::Options,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SoundKind {
    Tone,
    Noise,
    File,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_requests_of_the_interface() {
        let read = |text: &str| serde_json::from_str::<Action>(text).unwrap();
        assert_eq!(
            read(r#"{"action":"show","phone":3}"#),
            Action::Show {
                phone: 3,
                add: false
            }
        );
        assert_eq!(
            read(r#"{"action":"changeBand","band":1,"type":"LSQ","gesture":4}"#),
            Action::ChangeBand {
                band: 1,
                change: BandChange {
                    kind: Some(squig_core::FilterKind::LowShelf),
                    ..BandChange::default()
                },
                gesture: Some(4)
            }
        );
        assert_eq!(
            read(r#"{"action":"scale","scale":"crin"}"#),
            Action::Scale {
                scale: Some(Scale::Crinacle)
            }
        );
        assert_eq!(
            read(r#"{"action":"sample","key":1,"sample":2}"#),
            Action::Sample {
                key: 1,
                sample: Sample::One(2)
            }
        );
        assert_eq!(
            read(r#"{"action":"page","page":"equalizer"}"#),
            Action::Page {
                page: Page::Equalizer
            }
        );
        assert_eq!(read(r#"{"action":"newEq"}"#), Action::NewEq);
        assert_eq!(
            read(r#"{"action":"normalization","mode":"hz","value":500}"#),
            Action::Normalization {
                mode: NormalizationMode::Hz,
                value: Some(500.0)
            }
        );
    }
}
