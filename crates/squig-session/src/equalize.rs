// SPDX-License-Identifier: GPL-3.0-or-later
//! Editing and saving an EQ, and the lines that the graph shows.

use crate::action::{Action, Page};
use crate::editor::{Editor, source};
use crate::graph::{EQ_KEY, Item, Key, Kind, Line, Load, Weight, item_lines};
use crate::session::{Session, Tone};
use crate::text::{self, Text};
use squig_core::color::curve_color;
use squig_core::{Curve, Normalization};
use squig_library::Library;
use std::path::Path;
use std::sync::Arc;

const NEW_NAME: &str = "My EQ";

impl Session {
    /// A copy of an item for the equalizer, which does not follow *Browse* any more.
    fn adopt(&mut self, item: &Item) -> Item {
        let mut copy = item.clone();
        copy.key = self.number();
        copy.request = 0;
        copy.offset = 0.0;
        copy
    }

    /// Fetches the measurements that the equalizer does not have yet.
    fn load_missing(&mut self) {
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
            self.set_equalizer_target(&entry.eq.target);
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

    pub(crate) fn set_equalizer_target(&mut self, name: &str) {
        let Some(editor) = &self.editor else {
            return;
        };
        if editor.target.as_ref().is_some_and(|t| t.name == name) {
            return;
        }
        let repo = Arc::clone(&editor.parent.repo);
        let target = if name.is_empty() {
            None
        } else if let Some(shown) = self.shown_target(&repo, name).cloned() {
            Some(self.adopt(&shown))
        } else {
            let color = self.graph.free_color(true, &[]);
            Some(Item::new(
                self.number(),
                Kind::Target,
                name.to_owned(),
                repo,
                color,
            ))
        };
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
                self.set_equalizer_target(&entry.eq.target);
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

    /// The equalized curve, if there is an EQ to show.
    fn eq_curve(&self) -> Option<Curve> {
        let look = self.look();
        let middle = match look.normalization {
            Normalization::Db(phon) => phon,
            Normalization::Hz(_) => 60.0,
        };
        let editor = self.editor.as_ref()?;
        Some(editor.curve(&look, self.sample_rate(), middle))
    }

    /// Whether the graph on *Browse* shows the headphone that is being equalized.
    pub(crate) fn eq_is_on_graph(&self) -> bool {
        let editor = self.editor.as_ref();
        editor.is_some_and(|editor| self.graph.phones().any(|item| editor.has_parent(item)))
    }

    /// The curve that is drawn as a straight line.
    pub(crate) fn baseline(&self) -> Option<Curve> {
        match self.graph.baseline? {
            EQ_KEY => self.eq_curve(),
            key => self.graph.get(key)?.average(),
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
        let mut lines = Vec::new();
        if let (Page::Equalizer, Some(editor)) = (self.page, &self.editor) {
            let average = |item: &Item| {
                let line = Line::new(item.key, item.name.clone(), item.color(), item.average()?);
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
        }
        if let Some(baseline) = self.baseline() {
            for line in &mut lines {
                line.curve = line.curve.minus(&baseline);
            }
        }
        lines
    }
}
