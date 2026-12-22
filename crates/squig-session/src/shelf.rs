// SPDX-License-Identifier: GPL-3.0-or-later
//! The *Library* page: every saved EQ, whatever model it is for.

use crate::action::{Action, Page};
use crate::editor::{Editor, find_variant, phone_item};
use crate::equalize::saved_settings;
use crate::graph::Kind;
use crate::session::{Session, Tone};
use crate::text::{self, Text};
use serde_json::{Value, json};
use squig_core::{Band, filter};
use squig_easyfx::preset_name;
use squig_library::names::{MAX_NAME, clean};
use squig_library::{Entry, Library, LibraryError, Model, ModelFolder, RepoFolder, Source};
use squig_repo::{OpenRepo, Phone, PhoneBook, Repo, RepoConfig, Variant, own};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use time::format_description::well_known::Rfc3339;

/// Points of the small curve beside an EQ.
const POINTS: usize = 61;
/// The small curve reaches at least this far up and down, in dB.
const LEAST_RANGE: f64 = 6.0;

#[derive(Default)]
pub(crate) struct Shelf {
    repos: Vec<RepoFolder>,
    /// The model whose EQs are listed. Without one, all are.
    folder: Option<PathBuf>,
    /// The library was read at least once.
    ready: bool,
    request: u32,
    /// An EQ whose repo is on its way.
    opening: Option<(u32, String)>,
    /// The list has to be made again.
    pub changed: bool,
}

/// File name without extension for exporting an EQ.
pub(crate) fn export_name(source: &Source, name: &str) -> String {
    clean(&format!("{} - {name}", source.full_name()), MAX_NAME)
}

/// The curve of an EQ as places in a box of width and height 1.
fn small_curve(bands: &[Band], sample_rate: f64) -> Vec<[f64; 2]> {
    let share = |n: usize| n as f64 / (POINTS - 1) as f64;
    let freqs: Vec<f64> = (0..POINTS)
        .map(|n| 20.0 * 1000_f64.powf(share(n)))
        .collect();
    let levels = filter::response(&freqs, bands, sample_rate);
    let range = levels.iter().fold(LEAST_RANGE, |max, l| max.max(l.abs()));
    let round = |value: f64| (value * 1000.0).round() / 1000.0;
    levels
        .iter()
        .enumerate()
        .map(|(n, level)| [round(share(n)), round(0.5 - level / range / 2.0)])
        .collect()
}

fn eq_row(entry: &Entry, sample_rate: f64) -> Value {
    let eq = &entry.eq;
    json!({
        "path": entry.path,
        "name": eq.name,
        "model": eq.source.full_name(),
        "target": eq.target,
        "modified": eq.modified.format(&Rfc3339).unwrap_or_default(),
        "bands": eq.bands.iter().filter(|b| b.is_active()).count(),
        "curve": small_curve(&eq.bands, sample_rate),
        "exportName": export_name(&eq.source, &eq.name),
        "tooNew": false,
    })
}

fn too_new_row(path: &Path) -> Value {
    let name = path.file_name().and_then(|n| n.to_str());
    let name = name.and_then(|n| n.split('.').next()).unwrap_or_default();
    json!({"path": path, "name": name, "tooNew": true})
}

impl Shelf {
    fn models(&self) -> impl Iterator<Item = &ModelFolder> {
        self.repos.iter().flat_map(|repo| &repo.models)
    }
}

impl Session {
    pub(crate) fn library_view(&self) -> Value {
        let rate = self.sample_rate();
        let shelf = &self.shelf;
        let repos: Vec<Value> = shelf
            .repos
            .iter()
            .map(|repo| {
                let models: Vec<Value> = repo
                    .models
                    .iter()
                    .map(|m| json!({"name": m.name, "path": m.path, "count": m.eqs.len()}))
                    .collect();
                json!({"id": repo.id, "name": repo.name, "models": models})
            })
            .collect();
        let chosen = |model: &&ModelFolder| match &shelf.folder {
            Some(folder) => model.path == *folder,
            None => true,
        };
        let mut eqs: Vec<&Model> = shelf.models().filter(chosen).flat_map(|m| &m.eqs).collect();
        eqs.sort_by_key(|model| match model {
            Model::Eq(entry) => std::cmp::Reverse(Some(entry.eq.modified)),
            Model::TooNew(_) => std::cmp::Reverse(None),
        });
        let eqs: Vec<Value> = eqs
            .into_iter()
            .map(|model| match model {
                Model::Eq(entry) => eq_row(entry, rate),
                Model::TooNew(path) => too_new_row(path),
            })
            .collect();
        json!({
            "ready": shelf.ready,
            "repos": repos,
            "folder": shelf.folder,
            "count": shelf.models().map(|m| m.eqs.len()).sum::<usize>(),
            "eqs": eqs,
            "opening": shelf.opening.as_ref().map(|(_, path)| path),
        })
    }

    /// Reads the library again. Small files, but there may be many.
    pub(crate) fn read_library(&mut self) {
        let request = self.number();
        self.shelf.request = request;
        let library = self.library.clone();
        self.job(
            move || library.list(),
            move |session, repos| {
                let shelf = &mut session.shelf;
                if shelf.request != request {
                    return;
                }
                shelf.repos = repos;
                shelf.ready = true;
                shelf.changed = true;
                let folder = shelf.folder.take();
                shelf.folder = folder.filter(|f| shelf.models().any(|m| m.path == *f));
            },
        );
    }

    pub(crate) fn show_folder(&mut self, folder: Option<String>) {
        self.shelf.folder = folder.map(PathBuf::from);
        self.shelf.changed = true;
    }

    /// Reads an EQ, or tells the user why that is not possible.
    fn saved(&mut self, path: &str) -> Option<Entry> {
        match Library::load(Path::new(path)) {
            Ok(entry) => Some(entry),
            Err(error) => {
                self.say(Tone::Error, Text::from(&error));
                self.read_library();
                None
            }
        }
    }

    pub(crate) fn open_saved(&mut self, path: String) {
        if !self.may_leave(Action::OpenSaved { path: path.clone() }) {
            return;
        }
        let Some(entry) = self.saved(&path) else {
            return;
        };
        let source = &entry.eq.source;
        if self
            .editor
            .as_ref()
            .is_some_and(|e| e.source.repo == source.repo && e.source.file == source.file)
        {
            if let Some(editor) = &mut self.editor {
                editor.open(&entry);
            }
            self.page = Page::Equalizer;
            return self.set_context(&entry.eq);
        }
        let editor = self.editor.iter().map(|e| &e.parent.repo);
        let graph = self.graph.items.iter().map(|item| &item.repo);
        let known = self.sites.repo.iter().chain(editor).chain(graph);
        let known = known.into_iter().find(|repo| repo.repo.id == source.repo);
        if let Some(repo) = known.cloned() {
            return self.edit_saved(&repo, &entry);
        }
        let listed = self.repos().into_iter().find(|r| r.id == source.repo);
        let repo = match listed.map_or_else(|| Repo::from_address(&source.url), Ok) {
            Ok(repo) => repo,
            Err(error) => return self.say(Tone::Error, Text::from(&error)),
        };
        let request = self.number();
        self.shelf.opening = Some((request, path));
        self.shelf.changed = true;
        let http = Arc::clone(&self.http);
        self.job(
            move || {
                let opened = OpenRepo::open(&http, &repo);
                // Without its repo, the EQ can still be edited and applied.
                opened.unwrap_or_else(|error| {
                    tracing::info!("{}: {error}", repo.id);
                    OpenRepo::with(repo, RepoConfig::default(), PhoneBook::default())
                })
            },
            move |session, repo| {
                let shelf = &mut session.shelf;
                if shelf.opening.as_ref().is_none_or(|(r, _)| *r != request) {
                    return;
                }
                shelf.opening = None;
                shelf.changed = true;
                session.edit_saved(&Arc::new(repo), &entry);
            },
        );
    }

    /// Opens an EQ in the equalizer, with the measurement it was made for.
    fn edit_saved(&mut self, repo: &Arc<OpenRepo>, entry: &Entry) {
        let mut source = entry.eq.source.clone();
        source.repo_name.clone_from(&repo.repo.name);
        // The site may have dropped the model or changed its name since.
        let kind = find_variant(repo, &source).unwrap_or_else(|| Kind::Phone {
            phone: Phone {
                brand: source.brand.clone(),
                name: source.model.clone(),
                variants: vec![if own::is_address(&source.file) {
                    own::variant(&source.model, &source.file)
                } else {
                    Variant {
                        label: source.model.clone(),
                        file: source.file.clone(),
                        ..Variant::default()
                    }
                }],
                ..Phone::default()
            },
            variant: 0,
        });
        let color = self.graph.free_color(false, &[]);
        let parent = phone_item(self.number(), repo, kind, color);
        let shown = self.graph.phones().find(|item| item.is_same(&parent));
        let parent = match shown.cloned() {
            Some(item) => self.adopt(&item),
            None => parent,
        };
        let mut editor = Editor::new(parent, source, None, entry.eq.name.clone(), color);
        editor.entries = self.library.eqs(&editor.source);
        editor.open(entry);
        self.editor = Some(editor);
        self.page = Page::Equalizer;
        self.load_missing();
        self.set_context(&entry.eq);
    }

    pub(crate) fn apply_saved(&mut self, path: &str) {
        let rate = self.sample_rate();
        if let Some(Entry { eq, .. }) = self.saved(path) {
            let name = preset_name(&eq.source.full_name(), &eq.name);
            self.ask_to_apply(name, saved_settings(&eq, rate));
        }
    }

    pub(crate) fn rename_saved(&mut self, path: &str, name: &str) {
        if name.trim().is_empty() {
            return self.say(Tone::Error, text::EQ_NO_NAME);
        }
        let path = Path::new(path);
        let result = self.library.rename(path, name);
        if let (Ok(entry), Some(editor)) = (&result, &mut self.editor)
            && editor.path.as_deref() == Some(path)
        {
            editor.was_moved(entry);
        }
        self.library_changed(result.map(|_| ()));
    }

    pub(crate) fn duplicate_saved(&mut self, path: &str) {
        let result = self.library.duplicate(Path::new(path));
        self.library_changed(result.map(|_| ()));
    }

    pub(crate) fn delete_saved(&mut self, path: &str) {
        let Some(entry) = self.saved(path) else {
            return;
        };
        let result = self.library.delete(&entry.path, self.trash);
        if result.is_ok() {
            if let Some(editor) = &mut self.editor
                && editor.path.as_ref() == Some(&entry.path)
            {
                editor.path = None;
            }
            self.say(Tone::Good, Text::with(text::EQ_DELETED, &[&entry.eq.name]));
        }
        self.library_changed(result);
    }

    /// Shows the library as it is after a change.
    fn library_changed(&mut self, result: Result<(), LibraryError>) {
        if let Err(error) = result {
            self.say(Tone::Error, Text::from(&error));
        }
        if let Some(editor) = &mut self.editor {
            editor.entries = self.library.eqs(&editor.source);
        }
        self.read_library();
    }
}
