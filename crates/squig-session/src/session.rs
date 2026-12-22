// SPDX-License-Identifier: GPL-3.0-or-later

use crate::action::{Action, Answer, NormalizationMode, Page};
use crate::browse::Sites;
use crate::editor::Editor;
use crate::effects::Effects;
use crate::graph::{Graph, Item, Key, Kind, Load, Look, readout};
use crate::image::Render;
use crate::listening::Listening;
use crate::output::{ApplyDialog, BackupRow, Preferences};
use crate::shelf::Shelf;
use crate::text::{self, Text};
use crate::view::{Section, Views};
use serde::Serialize;
use squig_audio::Speaker;
use squig_core::Normalization;
use squig_core::customize::Values;
use squig_easyfx::EasyEffects;
use squig_library::folders::Folders;
use squig_library::{Library, NormalizationChoice, Settings};
use squig_repo::config::without_target;
use squig_repo::{Http, RepoError};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

const MAX_MESSAGES: usize = 3;

/// The result of work on another thread.
pub struct Event(Box<dyn FnOnce(&mut Session) + Send>);

impl Event {
    pub(crate) fn new(run: impl FnOnce(&mut Session) + Send + 'static) -> Self {
        Self(Box::new(run))
    }
}

type Post = Arc<dyn Fn(Event) + Send + Sync>;

/// What a session needs from outside.
pub struct Setup {
    pub folders: Folders,
    pub http: Http,
    /// Missing with sample data.
    pub easyeffects: Option<EasyEffects>,
    /// A squig.link address to open.
    pub link: Option<String>,
    /// Moves a file to the trash.
    pub trash: Trash,
    pub render: Render,
    pub speaker: Speaker,
}

pub type Trash = fn(&Path) -> io::Result<()>;

/// Where downloads are kept.
pub fn cache_folder(folders: &Folders) -> PathBuf {
    folders.cache.join("squig-effects")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Tone {
    Good,
    Info,
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Message {
    pub id: u32,
    pub tone: Tone,
    #[serde(flatten)]
    pub text: Text,
    /// A second sentence.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<Text>,
    /// Label of the button.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub button: Option<&'static str>,
    #[serde(skip)]
    action: Option<Action>,
}

pub struct Session {
    pub(crate) folders: Folders,
    pub(crate) http: Arc<Http>,
    pub(crate) post: Post,
    /// Number of results that are still on their way.
    pub(crate) running: usize,
    next: u32,

    pub(crate) settings: Settings,
    pub(crate) library: Library,
    /// The library is on its way to another folder.
    pub(crate) moving: bool,

    pub(crate) page: Page,
    pub(crate) messages: Vec<Message>,
    /// What to do once the user has decided about unsaved changes.
    pub(crate) waiting: Option<Action>,
    pub(crate) quit: bool,

    pub(crate) sites: Sites,
    pub(crate) graph: Graph,
    /// The adjustments that targets had last, by repo and target.
    pub(crate) adjusted: BTreeMap<(String, String), Values>,
    prepared_for: Option<Look>,
    pub(crate) editor: Option<Editor>,
    /// The running AutoEQ search: its number, and a switch that stops it.
    pub(crate) search: Option<(u32, Arc<AtomicBool>)>,
    pub(crate) shelf: Shelf,
    pub(crate) effects: Effects,
    /// Backup of a live preview that never ended.
    pub(crate) interrupted: Option<BackupRow>,
    pub(crate) apply: Option<ApplyDialog>,
    pub(crate) preferences: Preferences,
    pub(crate) views: Views,
    pub(crate) trash: Trash,
    pub(crate) render: Render,
    pub(crate) speaker: Speaker,
    pub(crate) listening: Listening,
}

impl Session {
    /// `post` is called on other threads. It must bring the event to the thread of the session.
    pub fn new(setup: Setup, post: impl Fn(Event) + Send + Sync + 'static) -> Self {
        let folders = setup.folders;
        let (settings, broken) = Settings::load(&settings_path(&folders));
        let library = Library::new(
            settings
                .library
                .clone()
                .unwrap_or_else(|| default_library(&folders)),
        );
        let mut session = Self {
            folders,
            http: Arc::new(setup.http),
            post: Arc::new(post),
            running: 0,
            next: 1,
            settings,
            library,
            moving: false,
            page: Page::Browse,
            messages: Vec::new(),
            waiting: None,
            quit: false,
            sites: Sites::default(),
            graph: Graph::default(),
            adjusted: BTreeMap::new(),
            prepared_for: None,
            editor: None,
            search: None,
            shelf: Shelf::default(),
            trash: setup.trash,
            render: setup.render,
            speaker: setup.speaker,
            listening: Listening::default(),
            effects: Effects::new(setup.easyeffects),
            interrupted: None,
            apply: None,
            preferences: Preferences::default(),
            views: Views::default(),
        };
        if let Some(path) = broken {
            let text = Text::with(text::SETTINGS_BROKEN, &[&path.display().to_string()]);
            session.say(Tone::Error, text);
        }
        session.start(setup.link);
        session.refresh();
        session
    }

    pub fn window(&self) -> &squig_library::WindowSettings {
        &self.settings.window
    }

    /// Reads and handles a request of the interface.
    pub fn handle_json(&mut self, request: &str) {
        match serde_json::from_str(request) {
            Ok(action) => self.handle(action),
            Err(error) => tracing::error!("{request}: {error}"),
        }
    }

    pub fn handle(&mut self, action: Action) {
        self.run(action);
        self.refresh();
    }

    pub fn receive(&mut self, event: Event) {
        (event.0)(self);
        self.refresh();
    }

    /// Whether work is still running on other threads.
    pub fn is_busy(&self) -> bool {
        self.running > 0
    }

    /// The parts of the window that changed since the last call, as JSON.
    pub fn take_changes(&mut self) -> Vec<(Section, String)> {
        self.views.take_changes()
    }

    /// The points of a line on the graph, in pixels.
    pub fn line(&self, index: usize) -> &[(f64, f64)] {
        self.graph.lines.get(index).map_or(&[], |line| &line.points)
    }

    /// What the graph shows at a point, as JSON. Empty outside of the graph.
    pub fn readout(&self, x: f64, y: f64) -> String {
        let plot = self.plot();
        readout(&self.graph.lines, &plot, x, y)
            .and_then(|readout| serde_json::to_string(&readout).ok())
            .unwrap_or_default()
    }

    /// Runs work on another thread and hands its result back.
    pub(crate) fn job<T: Send + 'static>(
        &mut self,
        work: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&mut Self, T) + Send + 'static,
    ) {
        self.running += 1;
        let post = Arc::clone(&self.post);
        std::thread::spawn(move || {
            let result = work();
            post(Event::new(move |session| {
                session.running -= 1;
                done(session, result);
            }));
        });
    }

    /// The same for work with EasyEffects. Returns whether there is an EasyEffects to talk to.
    pub(crate) fn ask_effects<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(&EasyEffects, &mut Option<squig_easyfx::Preview>) -> T + Send + 'static,
        done: impl FnOnce(&mut Self, T) + Send + 'static,
    ) -> bool {
        let post = Arc::clone(&self.post);
        let sent = self.effects.send(move |easyeffects, preview| {
            let result = work(easyeffects, preview);
            post(Event::new(move |session| {
                session.running -= 1;
                done(session, result);
            }));
        });
        self.running += usize::from(sent);
        sent
    }

    /// A number that was never used before.
    pub(crate) fn number(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }

    pub(crate) fn say(&mut self, tone: Tone, text: impl Into<Text>) {
        self.say_with(tone, text.into(), None, None);
    }

    pub(crate) fn say_with(
        &mut self,
        tone: Tone,
        text: Text,
        detail: Option<Text>,
        button: Option<(&'static str, Action)>,
    ) {
        // The same message again only moves to the end.
        self.messages
            .retain(|m| m.text != text || m.detail != detail);
        if self.messages.len() == MAX_MESSAGES {
            self.messages.remove(0);
        }
        let id = self.number();
        let (button, action) = button.unzip();
        self.messages.push(Message {
            id,
            tone,
            text,
            detail,
            button,
            action,
        });
    }

    pub(crate) fn save_settings(&mut self) {
        if let Err(error) = self.settings.save(&settings_path(&self.folders)) {
            let text = Text::with(text::SETTINGS_NOT_SAVED, &[&error.to_string()]);
            self.say(Tone::Error, text);
        }
    }

    pub(crate) fn look(&self) -> Look {
        let chosen = &self.settings.graph;
        let config = self.sites.repo.as_ref().map(|repo| &repo.config);
        Look {
            smoothing: chosen.smoothing,
            normalization: match chosen.normalization {
                NormalizationChoice::Fixed(normalization) => normalization,
                NormalizationChoice::Repo => config.map(|c| c.normalization).unwrap_or_default(),
            },
            scale: chosen
                .scale
                .or_else(|| config.map(|c| c.scale))
                .unwrap_or_default(),
            zoom: self.graph.zoom,
        }
    }

    pub(crate) fn sample_rate(&self) -> f64 {
        self.settings.graph.sample_rate
    }

    pub(crate) fn plot(&self) -> squig_core::plot::Plot {
        self.graph.plot(&self.look(), self.baseline().is_some())
    }

    /// Every headphone and target that exists, including those of the equalizer.
    pub(crate) fn items_mut(&mut self) -> impl Iterator<Item = &mut Item> {
        let editor = self.editor.iter_mut().flat_map(Editor::items_mut);
        let graph = &mut self.graph;
        graph
            .items
            .iter_mut()
            .chain(&mut graph.bounds)
            .chain(editor)
    }

    /// Fetches the measurement of an item.
    pub(crate) fn load(&mut self, key: Key) {
        let request = self.number();
        let Some(item) = self.items_mut().find(|i| i.key == key) else {
            return;
        };
        item.request = request;
        item.load = Load::Loading;
        let (repo, name, kind) = (Arc::clone(&item.repo), item.name.clone(), item.kind.clone());
        let file = item.file.clone();
        let http = Arc::clone(&self.http);
        self.job(
            move || match &kind {
                Kind::Phone { phone, variant } => match phone.variants.get(*variant) {
                    Some(variant) => repo.load_phone(&http, variant),
                    None => Err(RepoError::NotFound(name)),
                },
                Kind::Target => match file {
                    Some(file) => squig_repo::own::load_target(&file),
                    None => repo.load_target(&http, without_target(&name)),
                },
                Kind::Bounds => repo.load_bounds(&http, &name),
            },
            move |session, result: Result<_, RepoError>| {
                let look = session.look();
                let item = session.items_mut().find(|i| i.request == request);
                if let Some(item) = item {
                    item.load = match result {
                        Ok(loaded) => Load::Ready(loaded.channels),
                        Err(error) => Load::Failed(Text::from(&error)),
                    };
                    item.prepare(&look);
                }
            },
        );
    }

    /// Brings everything up to date that follows from the rest.
    fn refresh(&mut self) {
        let look = self.look();
        let changed = self.prepared_for.is_none_or(|old| {
            old.smoothing != look.smoothing || old.normalization != look.normalization
        });
        if changed {
            self.items_mut().for_each(|item| item.prepare(&look));
        }
        self.prepared_for = Some(look);
        let (lines, plot) = (self.lines(), self.plot());
        self.graph.draw(lines, &plot);
        self.follow_with_preview();
        self.update_views();
    }

    /// Returns whether an action can go on. If there are unsaved changes, the user is asked first.
    pub(crate) fn may_leave(&mut self, action: Action) -> bool {
        if self.editor.as_ref().is_some_and(Editor::is_dirty) {
            self.waiting = Some(action);
            return false;
        }
        true
    }

    pub(crate) fn run(&mut self, action: Action) {
        match action {
            Action::Page { page } => self.go_to(page),
            Action::Dismiss { id } => self.messages.retain(|m| m.id != id),
            Action::MessageButton { id } => {
                if let Some(index) = self.messages.iter().position(|m| m.id == id)
                    && let Some(action) = self.messages.remove(index).action
                {
                    self.run(action);
                }
            }
            Action::Unsaved { answer } => self.answer_unsaved(answer),
            Action::Quit => {
                if !self.may_leave(Action::Quit) {
                } else if self.effects.previewing {
                    self.stop_preview(true);
                } else {
                    self.quit = true;
                }
            }
            Action::Window(window) => {
                if self.settings.window != window {
                    self.settings.window = window;
                    self.save_settings();
                }
            }

            Action::OpenLink { link } => self.open_link(&link),
            Action::FilterRepos { text, kind } => self.filter_repos(text, kind),
            Action::OpenRepo { id } => self.open_listed(&id),
            Action::Reload => self.reload(),
            Action::RefreshSites => self.refresh_sites(),
            Action::AddRepo { address } => self.add_repo(&address),
            Action::RemoveRepo { id } => self.remove_repo(&id),
            Action::Favourite { id } => self.toggle_favourite(id),
            Action::Search { text } => self.search(text),
            Action::Show { phone, add } => self.show_phone(phone, add),
            Action::ToggleTarget { name } => self.toggle_target(&name),
            Action::Remove { key } if self.is_average(key) => self.show_average(None),
            Action::Remove { key } => self.graph.remove(key),
            Action::Retry { key } => self.load(key),
            Action::Side { .. }
            | Action::Sample { .. }
            | Action::Variant { .. }
            | Action::Offset { .. }
            | Action::Hide { .. }
            | Action::Pin { .. }
            | Action::Recolor { .. }
            | Action::Baseline { .. }
            | Action::PlainBaseline { .. } => self.change_curve(&action),
            Action::Compensate { key, target } => self.compensate(key, target),
            Action::AdjustTarget { key } => self.graph.adjusting = Some(key),
            Action::Adjust { key, id, value } => self.adjust_one(key, &id, value),
            Action::AdjustPreset { key, name } => self.adjust_preset(key, name.as_deref()),

            Action::Area {
                left,
                top,
                width,
                height,
                label,
            } => {
                self.graph.area = [left, top, width, height];
                self.graph.label_width = label;
            }
            Action::Zoom { zoom } => self.graph.zoom = zoom,
            Action::Bounds { on } => self.toggle_bounds(on),
            Action::Labels { on } => {
                self.settings.graph.labels = on;
                self.save_settings();
            }
            Action::AddFiles { files, target } => self.add_files(&files, target),
            Action::SaveCurve { key, file } => self.save_curve(key, &file),
            Action::Average { name } => self.show_average(name),
            Action::ExportImage { file, note } => self.export_image(&file, &note),
            Action::LabelSizes { sizes } => self.graph.label_sizes = sizes,
            Action::Scale { scale } => {
                self.settings.graph.scale = scale;
                self.save_settings();
            }
            Action::Normalization { mode, value } => self.set_normalization(mode, value),
            Action::Smoothing { level } if level.is_finite() => {
                self.settings.graph.smoothing = level.clamp(0.0, 20.0);
                self.save_settings();
            }
            Action::SampleRate { rate } if rate.is_finite() => {
                self.settings.graph.sample_rate = rate.clamp(44100.0, 384_000.0);
                self.save_settings();
            }
            Action::Smoothing { .. } | Action::SampleRate { .. } => {}

            Action::Equalize { key } => self.equalize(key),
            Action::EqualizerVariant { variant } => self.set_equalizer_variant(variant),
            Action::EqualizerTarget { name } => self.set_equalizer_target(&name, None, None),
            Action::NewEq => self.new_eq(),
            Action::OpenEq { path } => self.open_eq(path),
            Action::SaveEq => {
                self.save_eq();
            }
            Action::RenameEq { .. }
            | Action::ChangeBand { .. }
            | Action::Nudge { .. }
            | Action::AddBand
            | Action::RemoveBand { .. }
            | Action::BandCount { .. }
            | Action::SelectBand { .. }
            | Action::Preamp { .. }
            | Action::Flat
            | Action::Sort
            | Action::Undo
            | Action::Redo => self.edit(action),
            Action::DragBand {
                band,
                x,
                y,
                gesture,
            } => self.drag_band(band, x, y, gesture),
            Action::AddPoint { x, y } => self.add_point(x, y),
            Action::AutoEq { limits } => self.auto_eq(limits),
            Action::CancelAutoEq => self.cancel_auto_eq(),
            Action::ImportEq { file } => self.import_eq(&file),
            Action::ExportEq { file, format, path } => {
                self.export_eq(&file, format, path.as_deref());
            }

            Action::LibraryModel { folder } => self.show_folder(folder),
            Action::OpenSaved { path } => self.open_saved(path),
            Action::ApplySaved { path } => self.apply_saved(&path),
            Action::RenameSaved { path, name } => self.rename_saved(&path, &name),
            Action::DuplicateSaved { path } => self.duplicate_saved(&path),
            Action::DeleteSaved { path } => self.delete_saved(&path),

            Action::Poll => self.poll_effects(),
            Action::StartEffects => self.start_effects(),
            Action::ToggleEffects => self.toggle_effects(),
            Action::PrepareApply => self.prepare_apply(),
            Action::CancelApply => self.apply = None,
            Action::Preview { on: true } => self.start_preview(),
            Action::Preview { on: false } => self.stop_preview(false),
            Action::InterruptedPreview { restore } => self.end_interrupted(restore),
            Action::Apply { name, device } => self.apply(&name, device),
            Action::Restore { backup } => self.restore(&backup),

            Action::PlaySound
            | Action::StopSound
            | Action::Sound { .. }
            | Action::SoundLevel { .. }
            | Action::Tone { .. }
            | Action::SeekSound { .. } => self.listen(action),

            Action::OpenPreferences => self.read_preferences(),
            Action::ClearBackups => self.clear_backups(),
            Action::ClearCache => self.clear_cache(),
            Action::LibraryFolder { folder, move_eqs } => self.move_library(folder, move_eqs),
            Action::AutoEqLimits { limits } => {
                self.settings.autoeq = limits.clamped();
                self.save_settings();
            }
        }
    }

    fn go_to(&mut self, page: Page) {
        self.page = page;
        if page == Page::Library {
            self.read_library();
        }
        if page == Page::Equalizer && self.editor.is_none() {
            let key = self.graph.phones().next().map(|item| item.key);
            if let Some(key) = key {
                self.equalize(key);
            }
        }
    }

    fn answer_unsaved(&mut self, answer: Answer) {
        let Some(action) = self.waiting.take() else {
            return;
        };
        let go_on = match answer {
            Answer::Save => self.save_eq(),
            Answer::Discard => {
                if let Some(editor) = &mut self.editor {
                    editor.discard();
                }
                true
            }
            Answer::Cancel => false,
        };
        if go_on {
            self.run(action);
        }
    }

    fn set_normalization(&mut self, mode: NormalizationMode, value: Option<f64>) {
        let value = value.filter(|v| v.is_finite());
        self.settings.graph.normalization = match mode {
            NormalizationMode::Repo => NormalizationChoice::Repo,
            NormalizationMode::Db => {
                let phon = value.unwrap_or(60.0).clamp(0.0, 100.0);
                NormalizationChoice::Fixed(Normalization::Db(phon))
            }
            NormalizationMode::Hz => {
                let freq = value.unwrap_or(500.0).clamp(20.0, 20000.0);
                NormalizationChoice::Fixed(Normalization::Hz(freq))
            }
        };
        self.save_settings();
    }
}

pub(crate) fn settings_path(folders: &Folders) -> PathBuf {
    folders.config.join("squig-effects/settings.toml")
}

pub(crate) fn default_library(folders: &Folders) -> PathBuf {
    folders.data.join("squig-effects/library")
}
