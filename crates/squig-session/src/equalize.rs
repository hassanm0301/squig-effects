// SPDX-License-Identifier: GPL-3.0-or-later
//! Editing and saving an EQ, and the lines that the graph shows.

use crate::action::{Action, Format, Page};
use crate::editor::{BandChange, Editor, FREQUENCY, MAX_BANDS, source};
use crate::graph::{
    Baseline, Compensation, EQ_KEY, Item, Key, Kind, Line, Load, Weight, item_lines,
};
use crate::session::{Session, Tone};
use crate::text::{self, Text};
use squig_core::autoeq::{self, Options};
use squig_core::color::curve_color;
use squig_core::customize::Values;
use squig_core::grid::nearest_index;
use squig_core::{Band, Curve, FilterKind, apo, filter};
use squig_easyfx::EqSettings;
use squig_library::{Library, SavedEq};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use url::Url;

const NEW_NAME: &str = "My EQ";

/// Largest file to import. Real ones have a few hundred bytes.
const MAX_IMPORT: u64 = 1024 * 1024;

/// File dialogs give addresses instead of paths.
pub(crate) fn local_path(file: &str) -> PathBuf {
    let from_address = |url: Url| (url.scheme() == "file").then(|| url.to_file_path().ok());
    Url::parse(file)
        .ok()
        .and_then(from_address)
        .flatten()
        .unwrap_or_else(|| PathBuf::from(file))
}

fn read_text(path: &Path) -> io::Result<String> {
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path)?;
    file.take(MAX_IMPORT).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// What a saved EQ sends to EasyEffects.
pub(crate) fn saved_settings(eq: &SavedEq, sample_rate: f64) -> EqSettings {
    EqSettings {
        preamp: if eq.preamp.auto {
            filter::auto_preamp(&eq.bands, sample_rate)
        } else {
            eq.preamp.db
        },
        bands: eq.bands.clone(),
    }
}

impl Session {
    /// A copy of an item for the equalizer, which does not follow *Browse* any more.
    pub(crate) fn adopt(&mut self, item: &Item) -> Item {
        let mut copy = item.clone();
        copy.key = self.number();
        copy.request = 0;
        copy.offset = 0.0;
        copy
    }

    /// Fetches the measurements that the equalizer does not have yet.
    pub(crate) fn load_missing(&mut self) {
        let missing: Vec<Key> = self
            .editor
            .iter_mut()
            .flat_map(Editor::items_mut)
            .filter(|item| matches!(item.load, Load::Loading) && item.request == 0)
            .map(|item| item.key)
            .collect();
        for key in missing {
            self.load(key);
        }
        let parent = self.editor.as_ref().map(|editor| editor.parent.key);
        if let Some(parent) = parent {
            self.load_compensation(parent);
        }
    }

    /// Brings back what an EQ was made for.
    pub(crate) fn set_context(&mut self, eq: &SavedEq) {
        let file = Some(&eq.target_file).filter(|file| !file.is_empty());
        self.set_equalizer_target(&eq.target, file.cloned(), Some(&eq.target_adjustments));
        let look = self.look();
        if let Some(Editor { parent, .. }) = &mut self.editor
            && !eq.compensation.is_empty()
            && parent
                .compensation
                .as_ref()
                .is_none_or(|c| c.name != eq.compensation)
        {
            parent.compensation = Some(Compensation {
                name: eq.compensation.clone(),
                curve: None,
            });
            parent.prepare(&look);
            let key = parent.key;
            self.load_compensation(key);
        }
    }

    pub(crate) fn equalize(&mut self, key: Key) {
        let Some(item) = self.graph.get(key).filter(|i| !i.is_target()).cloned() else {
            return;
        };
        let is_open = |editor: &Editor| editor.has_parent(&item);
        if self.editor.as_ref().is_some_and(is_open) {
            self.page = Page::Equalizer;
            return;
        }
        if !self.may_leave(Action::Equalize { key }) {
            return;
        }
        let Some(source) = source(&item.repo, &item) else {
            return;
        };
        let target = self.graph.items.iter().find(|i| i.is_target()).cloned();
        let target = target.map(|target| self.adopt(&target));
        let parent = self.adopt(&item);
        let color = self.graph.free_color(false, &[]);
        let name = self.free_name(&source);
        let mut editor = Editor::new(parent, source, target, name, color);
        editor.entries = self.library.eqs(&editor.source);
        let newest = editor.entries.first().cloned();
        if let Some(entry) = &newest {
            editor.open(entry);
        }
        self.editor = Some(editor);
        self.page = Page::Equalizer;
        self.load_missing();
        if let Some(entry) = newest {
            self.set_context(&entry.eq);
        }
    }

    fn free_name(&self, source: &squig_library::Source) -> String {
        self.library
            .free_name(source, NEW_NAME)
            .unwrap_or_else(|_| NEW_NAME.to_owned())
    }

    pub(crate) fn set_equalizer_variant(&mut self, index: usize) {
        let key = self.number();
        let look = self.look();
        let Some(editor) = &mut self.editor else {
            return;
        };
        let Kind::Phone { phone, variant } = &mut editor.parent.kind else {
            return;
        };
        if index >= phone.variants.len() || index == *variant {
            return;
        }
        *variant = index;
        let parent = &mut editor.parent;
        parent.key = key;
        parent.name = crate::editor::phone_name(&parent.kind);
        parent.load = Load::Loading;
        parent.prepare(&look);
        if let Some(source) = source(&Arc::clone(&parent.repo), parent) {
            editor.source = source;
        }
        self.load(key);
    }

    /// Without values the target gets those it has on *Browse*.
    pub(crate) fn set_equalizer_target(
        &mut self,
        name: &str,
        file: Option<String>,
        values: Option<&Values>,
    ) {
        let look = self.look();
        let Some(editor) = &self.editor else {
            return;
        };
        let repo = Arc::clone(&editor.parent.repo);
        // The site may have changed which targets can be adjusted since the EQ was saved.
        let values = values
            .filter(|_| repo.config.customizer.start(name).is_some())
            .cloned()
            .or_else(|| self.first_values(&repo, name));
        if let Some(target) = self.editor.as_mut().and_then(|e| e.target.as_mut())
            && target.name == name
            && (file.is_none() || target.file == file)
        {
            target.adjustments = values;
            target.prepare(&look);
            return;
        }
        let target = if name.is_empty() {
            None
        } else if let Some(shown) = self
            .shown_target(&repo, name)
            .filter(|shown| file.is_none() || shown.file == file)
            .cloned()
        {
            Some(self.adopt(&shown))
        } else {
            let color = self.graph.free_color(true, &[]);
            let name = name.to_owned();
            let mut item = Item::new(self.number(), Kind::Target, name, repo, color);
            item.file = file;
            Some(item)
        };
        let target = target.map(|mut target| {
            target.adjustments = values;
            target.prepare(&look);
            target
        });
        if let Some(editor) = &mut self.editor {
            editor.target = target;
        }
        self.load_missing();
    }

    pub(crate) fn new_eq(&mut self) {
        if !self.may_leave(Action::NewEq) {
            return;
        }
        let Some(source) = self.editor.as_ref().map(|e| e.source.clone()) else {
            return;
        };
        let name = self.free_name(&source);
        if let Some(editor) = &mut self.editor {
            editor.start_new(name);
        }
    }

    pub(crate) fn open_eq(&mut self, path: String) {
        if !self.may_leave(Action::OpenEq { path: path.clone() }) {
            return;
        }
        match Library::load(Path::new(&path)) {
            Ok(entry) => {
                if let Some(editor) = &mut self.editor {
                    editor.open(&entry);
                }
                self.set_context(&entry.eq);
            }
            Err(error) => self.say(Tone::Error, Text::from(&error)),
        }
    }

    /// Returns whether the EQ is safe.
    pub(crate) fn save_eq(&mut self) -> bool {
        if self.moving {
            self.say(Tone::Error, text::LIBRARY_BUSY);
            return false;
        }
        let rate = self.sample_rate();
        let Some(editor) = &mut self.editor else {
            return true;
        };
        if editor.name.trim().is_empty() {
            self.say(Tone::Error, text::EQ_NO_NAME);
            return false;
        }
        match self
            .library
            .save(&editor.to_save(rate), editor.path.as_deref())
        {
            Ok(entry) => {
                editor.was_saved(&entry);
                editor.entries = self.library.eqs(&editor.source);
                self.say(Tone::Good, Text::with(text::EQ_SAVED, &[&entry.eq.name]));
                self.read_library();
                true
            }
            Err(error) => {
                self.say(Tone::Error, Text::from(&error));
                false
            }
        }
    }

    pub(crate) fn edit(&mut self, action: Action) {
        let rate = self.sample_rate();
        let Some(editor) = &mut self.editor else {
            return;
        };
        match action {
            Action::RenameEq { name } => editor.name = name,
            Action::ChangeBand {
                band,
                change,
                gesture,
            } => editor.change_band(band, &change, gesture),
            Action::Nudge {
                band,
                knob,
                steps,
                fine,
            } if steps.is_finite() => {
                if let Some(band) = band.or(editor.selected) {
                    editor.nudge(band, knob, steps, fine);
                }
            }
            Action::AddBand => editor.add_band(None),
            Action::RemoveBand { band } => editor.remove_band(band),
            Action::BandCount { count } => editor.set_count(count),
            Action::SelectBand { band } => {
                editor.selected = band.filter(|&n| n < editor.content.bands.len());
            }
            Action::Preamp { auto, db } => editor.set_preamp(auto, db, rate),
            Action::Flat => editor.flatten(),
            Action::Sort => editor.sort(),
            Action::Undo => editor.undo(),
            Action::Redo => editor.redo(),
            _ => {}
        }
    }

    /// What a band must add at a place on the graph so that the equalized curve goes through it.
    fn wanted(&self, bands: &[Band], x: f64, y: f64) -> Option<(f64, f64)> {
        let editor = self.editor.as_ref()?;
        let plot = self.plot();
        if !(x.is_finite() && y.is_finite()) {
            return None;
        }
        let freq = plot.freq_at(x).clamp(FREQUENCY.0, FREQUENCY.1);
        let at = nearest_index(freq);
        let mut level = plot.level_at(y);
        if let Some(baseline) = self.baseline() {
            level += baseline.levels()[at];
        }
        let without = editor.curve(bands, &self.look(), self.sample_rate());
        Some((freq, level - without.levels()[at]))
    }

    /// Moves a band so that its point is under the pointer.
    pub(crate) fn drag_band(&mut self, index: usize, x: f64, y: f64, gesture: u32) {
        let Some(editor) = &self.editor else {
            return;
        };
        let mut others = editor.content.bands.clone();
        let Some(band) = others.get_mut(index) else {
            return;
        };
        let old = *band;
        band.enabled = false;
        let Some((freq, wanted)) = self.wanted(&others, x, y) else {
            return;
        };
        let (rate, smoothing) = (self.sample_rate(), self.look().smoothing);
        if let Some(editor) = &mut self.editor {
            let gain = editor.gain_for(Band { freq, ..old }, wanted, rate, smoothing);
            let change = BandChange {
                freq: Some(freq),
                gain: Some(gain),
                ..BandChange::default()
            };
            editor.selected = Some(index);
            editor.change_band(index, &change, Some(gesture));
        }
    }

    pub(crate) fn add_point(&mut self, x: f64, y: f64) {
        let Some(editor) = &self.editor else {
            return;
        };
        let Some((freq, wanted)) = self.wanted(&editor.content.bands, x, y) else {
            return;
        };
        let (rate, smoothing) = (self.sample_rate(), self.look().smoothing);
        if let Some(editor) = &mut self.editor {
            let band = Band::new(FilterKind::Peak, freq, 0.0, 1.0);
            let gain = editor.gain_for(band, wanted, rate, smoothing);
            editor.add_band(Some((freq, gain)));
        }
    }

    pub(crate) fn auto_eq(&mut self, limits: Options) {
        let Some(editor) = &self.editor else {
            return;
        };
        let target = editor.target.as_ref().and_then(Item::average);
        let Some((from, to)) = editor.parent.average().zip(target) else {
            return;
        };
        self.cancel_auto_eq();
        let request = self.number();
        let cancel = Arc::new(AtomicBool::new(false));
        self.search = Some((request, Arc::clone(&cancel)));
        let limits = limits.clamped();
        self.job(
            move || autoeq::search(&from, &to, &limits, &|| cancel.load(Ordering::Relaxed)),
            move |session, result| {
                if session.search.as_ref().is_none_or(|(r, _)| *r != request) {
                    return;
                }
                session.search = None;
                match (result, &mut session.editor) {
                    (Ok(bands), _) if bands.is_empty() => {
                        session.say(Tone::Info, text::AUTOEQ_NOTHING);
                    }
                    (Ok(bands), Some(editor)) => editor.replace_bands(&bands),
                    _ => {}
                }
            },
        );
    }

    pub(crate) fn cancel_auto_eq(&mut self) {
        if let Some((_, cancel)) = self.search.take() {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    pub(crate) fn import_eq(&mut self, file: &str) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let path = local_path(file);
        let text = match read_text(&path) {
            Ok(text) => text,
            Err(error) => {
                let args = [&*path.display().to_string(), &error.to_string()];
                return self.say(Tone::Error, Text::with(text::FILE_ERROR, &args));
            }
        };
        let found = apo::import(&text);
        let count = found.bands.len();
        if count == 0 {
            return self.say(Tone::Error, text::IMPORT_NOTHING);
        }
        editor.replace_bands(&found.bands);
        let detail = if count > MAX_BANDS {
            let args = [&*count.to_string(), &MAX_BANDS.to_string()];
            Some(Text::with(text::IMPORT_TOO_MANY, &args))
        } else if found.skipped > 0 {
            let skipped = found.skipped.to_string();
            Some(Text::with(text::IMPORT_SKIPPED, &[&skipped]))
        } else {
            None
        };
        let tone = if detail.is_some() {
            Tone::Info
        } else {
            Tone::Good
        };
        let used = count.min(MAX_BANDS).to_string();
        self.say_with(tone, Text::with(text::IMPORTED, &[&used]), detail, None);
    }

    /// Writes an EQ for other programs: the open one, or one of the library.
    pub(crate) fn export_eq(&mut self, file: &str, format: Format, saved: Option<&str>) {
        let rate = self.sample_rate();
        let settings = match (saved, &self.editor) {
            (Some(path), _) => match Library::load(Path::new(path)) {
                Ok(entry) => saved_settings(&entry.eq, rate),
                Err(error) => return self.say(Tone::Error, Text::from(&error)),
            },
            (None, Some(editor)) => editor.settings(rate),
            (None, None) => return,
        };
        let text = match format {
            Format::Apo => apo::export(settings.preamp, &settings.bands),
            Format::Graphic => apo::export_graphic_eq(&settings.bands, rate),
        };
        let path = local_path(file);
        let name = path.display().to_string();
        match std::fs::write(&path, text) {
            Ok(()) => self.say(Tone::Good, Text::with(text::EXPORTED, &[&name])),
            Err(error) => {
                let text = Text::with(text::FILE_ERROR, &[&name, &error.to_string()]);
                self.say(Tone::Error, text);
            }
        }
    }

    /// The equalized curve, if there is an EQ to show.
    fn eq_curve(&self) -> Option<Curve> {
        let editor = self.editor.as_ref()?;
        Some(editor.curve(&editor.content.bands, &self.look(), self.sample_rate()))
    }

    /// Whether the graph on *Browse* shows the headphone that is being equalized.
    pub(crate) fn eq_is_on_graph(&self) -> bool {
        let editor = self.editor.as_ref();
        editor.is_some_and(|editor| self.graph.phones().any(|item| editor.has_parent(item)))
    }

    pub(crate) fn shown_baseline(&self) -> Option<Baseline> {
        // Nobody could edit the equalized curve as a straight line.
        let eq = Some(Baseline::Curve(EQ_KEY));
        let hidden = self.page == Page::Equalizer && self.graph.baseline == eq;
        self.graph.baseline.filter(|_| !hidden)
    }

    /// The curve that is drawn as a straight line.
    pub(crate) fn baseline(&self) -> Option<Curve> {
        match self.shown_baseline()? {
            Baseline::Curve(EQ_KEY) => self.eq_curve(),
            Baseline::Curve(key) if self.is_average(key) => self.average_curve(),
            Baseline::Curve(key) => self.graph.get(key)?.average(),
            Baseline::Plain(key) => self.graph.get(key)?.plain(),
        }
    }

    fn eq_line(&self) -> Option<Line> {
        let editor = self.editor.as_ref()?;
        let name = format!("{} ({})", editor.parent.name, editor.name);
        let color = curve_color(editor.color, 0.0).hex();
        Some(Line::new(EQ_KEY, name, color, self.eq_curve()?))
    }

    /// Every line on the graph, back to front.
    pub(crate) fn lines(&self) -> Vec<Line> {
        let bounds = self.graph.bounds.iter();
        let mut lines: Vec<Line> = bounds.flat_map(item_lines).collect();
        if let (Page::Equalizer, Some(editor)) = (self.page, &self.editor) {
            let average = |item: &Item| {
                let line = Line::new(item.key, item.label(), item.color(), item.average()?);
                Some(line)
            };
            if let Some(line) = editor.target.as_ref().and_then(average) {
                lines.push(line.dashed());
            }
            if let Some(line) = average(&editor.parent) {
                lines.push(line.weight(Weight::Dim));
            }
            if let Some(line) = self.eq_line() {
                lines.push(line.weight(Weight::Strong));
            }
        } else if self.page != Page::Equalizer {
            let shown = |targets: bool| {
                let items = self.graph.items.iter();
                items.filter(move |i| !i.hidden && i.is_target() == targets)
            };
            lines.extend(shown(true).chain(shown(false)).flat_map(item_lines));
            let hidden = self.editor.as_ref().is_none_or(|e| e.hidden);
            if !hidden && self.eq_is_on_graph() {
                lines.extend(self.eq_line());
            }
            lines.extend(self.average_line());
        }
        if let Some(baseline) = self.baseline() {
            for line in &mut lines {
                line.curve = line.curve.minus(&baseline);
            }
        }
        lines
    }
}
