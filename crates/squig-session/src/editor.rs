// SPDX-License-Identifier: GPL-3.0-or-later
//! The EQ that is being edited, with undo.

use crate::action::Knob;
use crate::graph::{Item, Key, Kind, Look, eq_response};
use squig_core::grid::nearest_index;
use squig_core::{Band, Curve, FilterKind, filter};
use squig_easyfx::EqSettings;
use squig_library::{Entry, Preamp, SavedEq, Source};
use squig_repo::OpenRepo;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const MAX_BANDS: usize = squig_core::autoeq::MAX_BANDS;
pub const FREQUENCY: (f64, f64) = (20.0, 20000.0);
/// What EasyEffects allows.
pub const GAIN: (f64, f64) = (-36.0, 36.0);
pub const Q: (f64, f64) = (0.05, 100.0);
pub const PREAMP: (f64, f64) = (-36.0, 36.0);

const UNDO_STEPS: usize = 200;
/// Changes of one value that follow each other this closely are one step.
const SAME_STEP: Duration = Duration::from_millis(800);

/// Octave centres, as on a graphic equalizer.
const START_FREQUENCIES: [f64; 10] = [
    32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
const START_Q: f64 = 1.41;

/// The part that undo covers.
#[derive(Debug, Clone, PartialEq)]
pub struct Content {
    pub bands: Vec<Band>,
    pub auto_preamp: bool,
    pub preamp: f64,
}

impl Content {
    pub fn start() -> Self {
        Self {
            bands: START_FREQUENCIES
                .iter()
                .map(|&f| Band::new(FilterKind::Peak, f, 0.0, START_Q))
                .collect(),
            auto_preamp: true,
            preamp: 0.0,
        }
    }
}

struct Step {
    content: Content,
    label: String,
    at: Instant,
}

/// Change of one band. Missing values stay as they are.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Deserialize)]
#[serde(default)]
pub struct BandChange {
    pub enabled: Option<bool>,
    #[serde(rename = "type")]
    pub kind: Option<FilterKind>,
    pub freq: Option<f64>,
    pub gain: Option<f64>,
    pub q: Option<f64>,
}

pub struct Editor {
    pub source: Source,
    /// The headphone itself. Independent of what *Browse* shows.
    pub parent: Item,
    pub target: Option<Item>,
    pub name: String,
    /// The file, once the EQ is saved.
    pub path: Option<PathBuf>,
    pub content: Content,
    saved: (String, Content),
    created: Option<SavedEq>,
    undo: Vec<Step>,
    redo: Vec<Content>,
    /// The band that the keyboard moves.
    pub selected: Option<usize>,
    pub color: i32,
    pub hidden: bool,
    /// The other EQs of this model.
    pub entries: Vec<Entry>,
}

/// Where a headphone comes from, as written into EQ files.
pub fn source(repo: &OpenRepo, item: &Item) -> Option<Source> {
    let Kind::Phone { phone, .. } = &item.kind else {
        return None;
    };
    Some(Source {
        repo: repo.repo.id.clone(),
        repo_name: repo.repo.name.clone(),
        url: repo.repo.url.to_string(),
        brand: phone.brand.clone(),
        model: phone.name.clone(),
        file: item.variant()?.file.clone(),
    })
}

fn round(value: f64, places: i32) -> f64 {
    let factor = 10_f64.powi(places);
    (value * factor).round() / factor + 0.0
}

/// Whole Hz are fine enough above the bass.
fn round_frequency(freq: f64) -> f64 {
    round(freq, if freq < 100.0 { 1 } else { 0 })
}

/// Brings a band into the range that EasyEffects allows.
pub fn within_limits(band: Band) -> Band {
    let clamp = |value: f64, (low, high): (f64, f64)| {
        if value.is_finite() {
            value.clamp(low, high)
        } else {
            low.max(0.0)
        }
    };
    Band {
        freq: clamp(band.freq, FREQUENCY),
        gain: clamp(band.gain, GAIN),
        q: clamp(band.q, Q),
        ..band
    }
}

impl Editor {
    pub fn new(
        parent: Item,
        source: Source,
        target: Option<Item>,
        name: String,
        color: i32,
    ) -> Self {
        let content = Content::start();
        Self {
            source,
            parent,
            target,
            saved: (name.clone(), content.clone()),
            name,
            path: None,
            content,
            created: None,
            undo: Vec::new(),
            redo: Vec::new(),
            selected: None,
            color,
            hidden: false,
            entries: Vec::new(),
        }
    }

    /// Starts over with another EQ of the same model.
    pub fn open(&mut self, entry: &Entry) {
        let content = Content {
            bands: entry.eq.bands.iter().copied().map(within_limits).collect(),
            auto_preamp: entry.eq.preamp.auto,
            preamp: entry.eq.preamp.db,
        };
        self.reset(entry.eq.name.clone(), content);
        self.path = Some(entry.path.clone());
        self.created = Some(entry.eq.clone());
    }

    pub fn start_new(&mut self, name: String) {
        self.reset(name, Content::start());
        self.path = None;
        self.created = None;
    }

    fn reset(&mut self, name: String, content: Content) {
        self.saved = (name.clone(), content.clone());
        self.name = name;
        self.content = content;
        self.undo.clear();
        self.redo.clear();
        self.selected = None;
    }

    pub fn is_dirty(&self) -> bool {
        self.name != self.saved.0 || self.content != self.saved.1
    }

    /// Goes back to the saved state.
    pub fn discard(&mut self) {
        (self.name, self.content) = self.saved.clone();
        self.undo.clear();
        self.redo.clear();
        self.keep_selection();
    }

    pub fn is_saved(&self, entry: &Entry) -> bool {
        self.path.as_deref() == Some(&entry.path)
    }

    /// The EQ as it goes into the library.
    pub fn to_save(&self, sample_rate: f64) -> SavedEq {
        let target = self.target.as_ref().map_or("", |t| t.name.as_str());
        let preamp = Preamp {
            auto: self.content.auto_preamp,
            db: self.preamp(sample_rate),
        };
        let bands = self.content.bands.clone();
        let mut eq = SavedEq::new(self.name.trim(), self.source.clone(), target, preamp, bands);
        if let Some(created) = &self.created {
            eq.created = created.created;
        }
        let target_file = self.target.as_ref().and_then(|t| t.file.clone());
        eq.target_file = target_file.unwrap_or_default();
        let adjustments = self.target.as_ref().and_then(|t| t.adjustments.clone());
        eq.target_adjustments = adjustments.unwrap_or_default();
        let compensation = self.parent.compensation.as_ref();
        eq.compensation = compensation.map(|c| c.name.clone()).unwrap_or_default();
        eq
    }

    pub fn was_saved(&mut self, entry: &Entry) {
        self.name.clone_from(&entry.eq.name);
        self.path = Some(entry.path.clone());
        self.created = Some(entry.eq.clone());
        self.saved = (self.name.clone(), self.content.clone());
    }

    /// The gain in front of the filters, in dB.
    pub fn preamp(&self, sample_rate: f64) -> f64 {
        if self.content.auto_preamp {
            self.safe_preamp(sample_rate)
        } else {
            self.content.preamp
        }
    }

    /// The highest preamp that cannot clip.
    pub fn safe_preamp(&self, sample_rate: f64) -> f64 {
        filter::auto_preamp(&self.content.bands, sample_rate)
    }

    pub fn settings(&self, sample_rate: f64) -> EqSettings {
        EqSettings {
            preamp: self.preamp(sample_rate),
            bands: self.content.bands.clone(),
        }
    }

    /// The curve with the given bands. Without a measurement it is the EQ alone, around the middle of the graph.
    pub fn curve(&self, bands: &[Band], look: &Look, sample_rate: f64) -> Curve {
        let scale = self.parent.repo.config.smoothing_scale;
        let response = eq_response(bands, sample_rate, look.smoothing, scale);
        match self.parent.average() {
            Some(average) => average.plus(&response),
            None => response.shifted(look.middle()),
        }
    }

    /// Changes the EQ and remembers the state before. Changes with the same label are one step if they come
    /// from the same gesture or follow each other quickly.
    pub fn edit(&mut self, label: &str, gesture: Option<u32>, change: impl FnOnce(&mut Content)) {
        let before = self.content.clone();
        change(&mut self.content);
        if self.content == before {
            return;
        }
        let label = match gesture {
            Some(number) => format!("{label} #{number}"),
            None => label.to_owned(),
        };
        self.redo.clear();
        let now = Instant::now();
        if let Some(last) = self.undo.last_mut().filter(|last| {
            last.label == label
                && !label.is_empty()
                && (gesture.is_some() || now - last.at < SAME_STEP)
        }) {
            last.at = now;
            return;
        }
        if self.undo.len() == UNDO_STEPS {
            self.undo.remove(0);
        }
        self.undo.push(Step {
            content: before,
            label,
            at: now,
        });
    }

    pub fn undo(&mut self) {
        if let Some(step) = self.undo.pop() {
            let now = std::mem::replace(&mut self.content, step.content);
            self.redo.push(now);
            // The next change must not be added to an older step.
            if let Some(last) = self.undo.last_mut() {
                last.label.clear();
            }
            self.keep_selection();
        }
    }

    pub fn redo(&mut self) {
        if let Some(content) = self.redo.pop() {
            let before = std::mem::replace(&mut self.content, content);
            self.undo.push(Step {
                content: before,
                label: String::new(),
                at: Instant::now(),
            });
            self.keep_selection();
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn keep_selection(&mut self) {
        let count = self.content.bands.len();
        self.selected = self.selected.filter(|&n| n < count);
    }

    pub fn change_band(&mut self, index: usize, change: &BandChange, gesture: Option<u32>) {
        let what = match change {
            BandChange { freq: Some(_), .. } => "move",
            BandChange { gain: Some(_), .. } => "gain",
            BandChange { q: Some(_), .. } => "q",
            _ => "",
        };
        let label = if what.is_empty() {
            String::new()
        } else {
            format!("{what} {index}")
        };
        self.edit(&label, gesture, |content| {
            let Some(band) = content.bands.get_mut(index) else {
                return;
            };
            let new = within_limits(Band {
                enabled: change.enabled.unwrap_or(band.enabled),
                kind: change.kind.unwrap_or(band.kind),
                freq: change.freq.unwrap_or(band.freq),
                gain: change.gain.unwrap_or(band.gain),
                q: change.q.unwrap_or(band.q),
            });
            *band = Band {
                freq: round_frequency(new.freq),
                gain: round(new.gain, 2),
                q: round(new.q, 3),
                ..new
            };
        });
    }

    /// Changes a band by steps, as with the arrow keys.
    pub fn nudge(&mut self, index: usize, knob: Knob, steps: f64, fine: bool) {
        let Some(band) = self.content.bands.get(index) else {
            return;
        };
        let mut change = BandChange::default();
        match knob {
            Knob::Freq => {
                let octaves = steps / if fine { 96.0 } else { 24.0 };
                let mut freq = round_frequency(band.freq * octaves.exp2());
                if freq == band.freq {
                    freq += steps.signum() * if freq < 100.0 { 0.1 } else { 1.0 };
                }
                change.freq = Some(freq);
            }
            Knob::Gain => change.gain = Some(band.gain + steps * if fine { 0.1 } else { 0.5 }),
            Knob::Q => {
                let doublings = steps / if fine { 32.0 } else { 8.0 };
                change.q = Some(round(band.q * doublings.exp2(), 2));
            }
        }
        self.change_band(index, &change, None);
    }

    /// Replaces all bands, for example with those of a file.
    pub fn replace_bands(&mut self, bands: &[Band]) {
        let bands: Vec<Band> = bands
            .iter()
            .take(MAX_BANDS)
            .copied()
            .map(within_limits)
            .collect();
        self.edit("", None, |content| content.bands = bands);
        self.selected = None;
    }

    /// The EQ got another name or place in the library.
    pub fn was_moved(&mut self, entry: &Entry) {
        if self.name == self.saved.0 {
            self.name.clone_from(&entry.eq.name);
        }
        self.saved.0.clone_from(&entry.eq.name);
        self.path = Some(entry.path.clone());
        self.created = Some(entry.eq.clone());
    }

    /// The gain with which a band brings the smoothed curve to `wanted` dB at its frequency.
    pub fn gain_for(&self, band: Band, wanted: f64, sample_rate: f64, smoothing: f64) -> f64 {
        let scale = self.parent.repo.config.smoothing_scale;
        let at = nearest_index(band.freq);
        // A shelf has half of its gain at its frequency.
        let shelf = band.kind != FilterKind::Peak;
        let mut gain = wanted * if shelf { 2.0 } else { 1.0 };
        for _ in 0..3 {
            let band = Band {
                gain: gain.clamp(GAIN.0, GAIN.1),
                enabled: true,
                ..band
            };
            let effect = eq_response(&[band], sample_rate, smoothing, scale).levels()[at];
            // Smoothing flattens narrow bands, so they need more.
            if effect.abs() < 0.05 || (effect > 0.0) != (wanted > 0.0) {
                break;
            }
            gain = (band.gain * wanted / effect).clamp(GAIN.0, GAIN.1);
        }
        round(gain.clamp(GAIN.0, GAIN.1), 1)
    }

    /// Adds a band, at a given place or in the widest gap between the others.
    pub fn add_band(&mut self, place: Option<(f64, f64)>) {
        if self.content.bands.len() >= MAX_BANDS {
            return;
        }
        let (freq, gain) = place.unwrap_or_else(|| (widest_gap(&self.content.bands), 0.0));
        let band = within_limits(Band::new(
            FilterKind::Peak,
            round_frequency(freq),
            round(gain, 1),
            if place.is_some() { 1.0 } else { START_Q },
        ));
        self.edit("", None, |content| content.bands.push(band));
        if place.is_some() {
            self.selected = Some(self.content.bands.len() - 1);
        }
    }

    pub fn remove_band(&mut self, index: usize) {
        self.edit("", None, |content| {
            if index < content.bands.len() {
                content.bands.remove(index);
            }
        });
        self.selected = match self.selected {
            Some(n) if n == index => None,
            Some(n) if n > index => Some(n - 1),
            other => other,
        };
    }

    /// Adds or removes bands at the end.
    pub fn set_count(&mut self, count: usize) {
        let count = count.clamp(1, MAX_BANDS);
        self.edit("count", None, |content| {
            content.bands.truncate(count);
            while content.bands.len() < count {
                let freq = round_frequency(widest_gap(&content.bands));
                let band = Band::new(FilterKind::Peak, freq, 0.0, START_Q);
                content.bands.push(band);
            }
        });
        self.keep_selection();
    }

    /// Sets every gain to 0.
    pub fn flatten(&mut self) {
        self.edit("", None, |content| {
            for band in &mut content.bands {
                band.gain = 0.0;
            }
        });
    }

    /// Orders the bands by frequency.
    pub fn sort(&mut self) {
        self.edit("", None, |content| {
            content.bands.sort_by(|a, b| a.freq.total_cmp(&b.freq));
        });
        self.selected = None;
    }

    pub fn set_preamp(&mut self, auto: Option<bool>, db: Option<f64>, sample_rate: f64) {
        // Turning the automatic off keeps the value that it had.
        let start = self.preamp(sample_rate);
        let label = if db.is_some() { "preamp" } else { "" };
        self.edit(label, None, |content| {
            if let Some(auto) = auto {
                content.auto_preamp = auto;
                content.preamp = start;
            }
            if let Some(db) = db.filter(|db| db.is_finite()) {
                content.auto_preamp = false;
                content.preamp = round(db.clamp(PREAMP.0, PREAMP.1), 1);
            }
        });
    }

    /// The parent and the target, if they have this key.
    pub fn items_mut(&mut self) -> impl Iterator<Item = &mut Item> {
        std::iter::once(&mut self.parent).chain(&mut self.target)
    }

    pub fn has_parent(&self, item: &Item) -> bool {
        self.parent.is_same(item)
    }
}

/// Middle of the widest free part of the frequency axis.
fn widest_gap(bands: &[Band]) -> f64 {
    let mut edges: Vec<f64> = bands.iter().map(|b| b.freq.clamp(20.0, 20000.0)).collect();
    if edges.is_empty() {
        return 1000.0;
    }
    edges.extend([20.0, 20000.0]);
    edges.sort_by(f64::total_cmp);
    edges
        .windows(2)
        .max_by(|a, b| (a[1] / a[0]).total_cmp(&(b[1] / b[0])))
        .map_or(1000.0, |gap| (gap[0] * gap[1]).sqrt())
}

/// The name shown for a variant of a model.
pub fn phone_name(kind: &Kind) -> String {
    match kind {
        Kind::Phone { phone, variant } => {
            let label = phone.variants.get(*variant).map_or("", |v| &v.label);
            format!("{} {label}", phone.brand).trim().to_owned()
        }
        Kind::Target | Kind::Bounds => String::new(),
    }
}

/// The model that a saved EQ was made for, if the repo still has it.
pub fn find_variant(repo: &OpenRepo, source: &Source) -> Option<Kind> {
    let (phone, variant) = repo.book.find_file(&source.file).or_else(|| {
        let same = |p: &&squig_repo::Phone| p.brand == source.brand && p.name == source.model;
        Some((repo.book.phones().find(same)?, 0))
    })?;
    Some(Kind::Phone {
        phone: phone.clone(),
        variant,
    })
}

/// An item for a headphone in a repo.
pub fn phone_item(key: Key, repo: &Arc<OpenRepo>, kind: Kind, color: i32) -> Item {
    let name = phone_name(&kind);
    Item::new(key, kind, name, Arc::clone(repo), color)
}

#[cfg(test)]
mod tests {
    use super::*;
    use squig_repo::{Phone, PhoneBook, Repo, RepoConfig, Variant};

    fn editor() -> Editor {
        let repo = Arc::new(OpenRepo::with(
            Repo::from_address("example.org").unwrap(),
            RepoConfig::default(),
            PhoneBook::default(),
        ));
        let phone = Phone {
            brand: "Aurora".into(),
            name: "One".into(),
            variants: vec![Variant {
                label: "One (Foam)".into(),
                file: "Aurora One Foam".into(),
                ..Variant::default()
            }],
            ..Phone::default()
        };
        let item = phone_item(7, &repo, Kind::Phone { phone, variant: 0 }, 0);
        assert_eq!(item.name, "Aurora One (Foam)");
        let source = source(&repo, &item).unwrap();
        Editor::new(item, source, None, "EQ".into(), 1)
    }

    fn gain(db: f64) -> BandChange {
        BandChange {
            gain: Some(db),
            ..BandChange::default()
        }
    }

    #[test]
    fn a_gesture_is_one_undo_step() {
        let mut editor = editor();
        for db in 1..50 {
            editor.change_band(2, &gain(f64::from(db) / 10.0), Some(1));
        }
        editor.change_band(2, &gain(8.0), Some(2));
        assert!(editor.is_dirty());
        editor.undo();
        assert_eq!(editor.content.bands[2].gain, 4.9);
        editor.undo();
        assert!(!editor.is_dirty() && !editor.can_undo());
        editor.redo();
        editor.redo();
        assert_eq!(editor.content.bands[2].gain, 8.0);
        assert!(!editor.can_redo());
    }

    #[test]
    fn quick_changes_of_one_value_are_one_step() {
        let mut editor = editor();
        editor.change_band(0, &gain(1.0), None);
        editor.change_band(0, &gain(2.0), None);
        editor.change_band(1, &gain(2.0), None);
        editor.undo();
        assert_eq!(editor.content.bands[0].gain, 2.0);
        editor.undo();
        assert_eq!(editor.content.bands[0].gain, 0.0);
    }

    #[test]
    fn remembers_at_least_100_steps() {
        let mut editor = editor();
        for n in 0..150 {
            editor.change_band(0, &gain(f64::from(n) / 10.0 + 0.1), Some(n as u32));
        }
        let mut steps = 0;
        while editor.can_undo() {
            editor.undo();
            steps += 1;
        }
        assert_eq!(steps, 150);
    }

    #[test]
    fn new_bands_fill_the_widest_gap() {
        let mut editor = editor();
        editor.set_count(1);
        editor.set_count(3);
        let freqs: Vec<f64> = editor.content.bands.iter().map(|b| b.freq).collect();
        assert_eq!(freqs[0], 32.0);
        assert!(freqs[1] > 500.0 && freqs[1] < 1000.0);
        editor.set_count(50);
        assert_eq!(editor.content.bands.len(), MAX_BANDS);
        editor.add_band(Some((1000.0, 3.0)));
        assert_eq!(editor.content.bands.len(), MAX_BANDS);
    }

    #[test]
    fn keeps_the_selection_on_its_band() {
        let mut editor = editor();
        editor.selected = Some(4);
        editor.remove_band(1);
        assert_eq!(editor.selected, Some(3));
        editor.remove_band(3);
        assert_eq!(editor.selected, None);
        editor.add_band(Some((1234.4, 2.04)));
        assert_eq!(editor.selected, Some(8));
        assert_eq!(editor.content.bands[8].freq, 1234.0);
        assert_eq!(editor.content.bands[8].gain, 2.0);
    }

    #[test]
    fn preamp_follows_the_bands_until_it_is_set() {
        let mut editor = editor();
        editor.change_band(5, &gain(6.0), None);
        let safe = editor.preamp(48000.0);
        assert!((-6.8..=-6.0).contains(&safe), "{safe}");
        editor.set_preamp(Some(false), None, 48000.0);
        assert_eq!(editor.preamp(48000.0), safe);
        editor.set_preamp(None, Some(-2.0), 48000.0);
        assert_eq!(editor.preamp(48000.0), -2.0);
        assert!(editor.preamp(48000.0) > editor.safe_preamp(48000.0));
        editor.set_preamp(Some(true), None, 48000.0);
        assert_eq!(editor.preamp(48000.0), safe);
    }

    #[test]
    fn limits_what_easyeffects_does_not_allow() {
        let band = within_limits(Band::new(FilterKind::Peak, 5.0, 99.0, f64::NAN));
        assert_eq!((band.freq, band.gain, band.q), (20.0, 36.0, 0.05));
    }
}
