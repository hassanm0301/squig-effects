// SPDX-License-Identifier: GPL-3.0-or-later
//! Measurement files on this computer. Those that are shown belong to the repo that is open, so that its targets
//! and its way of drawing curves apply to them.

use crate::equalize::local_path;
use crate::graph::{Item, Key, Kind, Load};
use crate::session::{Session, Tone};
use crate::text::{self, Text};
use squig_core::grid;
use squig_library::names::{MAX_NAME, clean};
use squig_repo::{Brand, Loaded, OpenRepo, Phone, RepoError, own};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What a file turned out to be.
enum Found {
    Phone(Phone),
    /// Name and address.
    Target(String, String),
}

fn read(path: &Path, target: bool) -> Result<(Found, Loaded), RepoError> {
    if target {
        let (name, address) = own::target(path)?;
        let loaded = own::load_target(&address)?;
        return Ok((Found::Target(name, address), loaded));
    }
    let phone = own::phone(path)?;
    let loaded = own::load_phone(&phone.variants[0].file)?;
    Ok((Found::Phone(phone), loaded))
}

/// Lists a file with the models of its repo.
fn list(repo: &mut OpenRepo, phone: &Phone) {
    let brands = &mut repo.book.brands;
    if brands.last().is_none_or(|brand| !brand.name.is_empty()) {
        // The interface has a name for it.
        brands.push(Brand {
            name: String::new(),
            phones: Vec::new(),
        });
    }
    if let Some(brand) = brands.last_mut()
        && !brand.phones.contains(phone)
    {
        brand.phones.push(phone.clone());
    }
}

impl Session {
    pub(crate) fn add_files(&mut self, files: &[String], target: bool) {
        let Some(repo) = &self.sites.repo else {
            return;
        };
        let id = repo.repo.id.clone();
        let paths: Vec<PathBuf> = files.iter().map(|file| local_path(file)).collect();
        self.job(
            move || paths.iter().map(|p| read(p, target)).collect::<Vec<_>>(),
            move |session, results| {
                let Some(repo) = session.sites.repo.clone().filter(|r| r.repo.id == id) else {
                    return;
                };
                for result in results {
                    match result {
                        Ok((found, loaded)) => session.show_own(&repo, found, loaded),
                        Err(error) => session.say(Tone::Error, Text::from(&error)),
                    }
                }
            },
        );
    }

    fn show_own(&mut self, repo: &Arc<OpenRepo>, found: Found, loaded: Loaded) {
        let is_target = matches!(found, Found::Target(..));
        let (kind, name, file) = match found {
            Found::Target(name, _) if repo.config.has_target(&name) => {
                return self.say(Tone::Error, Text::with(text::TARGET_EXISTS, &[&name]));
            }
            Found::Target(name, address) => (Kind::Target, name, Some(address)),
            Found::Phone(phone) => {
                self.sites
                    .own
                    .retain(|(id, p)| (id, p) != (&repo.repo.id, &phone));
                self.sites.own.push((repo.repo.id.clone(), phone.clone()));
                let repo = self.with_own(OpenRepo::clone(repo));
                self.set_repo(repo);
                let name = phone.name.clone();
                (Kind::Phone { phone, variant: 0 }, name, None)
            }
        };
        let color = self.free_color(is_target);
        let mut item = Item::new(self.number(), kind, name, Arc::clone(repo), color);
        item.file = file;
        item.load = Load::Ready(loaded.channels);
        // The file may have changed since it was added.
        let look = self.look();
        for old in self.items_mut().filter(|old| old.is_same(&item)) {
            old.file.clone_from(&item.file);
            old.load.clone_from(&item.load);
            old.prepare(&look);
        }
        if self.graph.items.iter().all(|old| !old.is_same(&item)) {
            item.prepare(&look);
            self.graph.items.push(item);
            self.graph.tidy();
        }
    }

    /// The name for saving a curve as text, without its ending. `None` if the site does not want that.
    pub(crate) fn curve_file(&self, key: Key) -> Option<String> {
        let may_save = |item: &Item| item.is_own() || item.repo.config.downloads;
        if let Some(average) = self.graph.average.as_ref().filter(|a| a.key == key) {
            let all = self.averaged().all(may_save);
            return all.then(|| clean(&average.name, MAX_NAME));
        }
        let item = self.graph.get(key).filter(|item| may_save(item))?;
        let mut name = format!("{} {}", item.label(), item.shown_part());
        if let Some(compensation) = &item.compensation {
            name = format!("{name} - Comp {}", compensation.name);
        }
        Some(clean(&name, MAX_NAME))
    }

    /// Writes a curve as it is shown, in the form that every graph website reads.
    pub(crate) fn save_curve(&mut self, key: Key, file: &str) {
        if self.curve_file(key).is_none() {
            return;
        }
        let curve = match self.graph.get(key) {
            Some(item) => item.shown(),
            None => self.average_curve(),
        };
        let Some(curve) = curve else {
            return;
        };
        let rows = grid().iter().zip(curve.levels());
        let rows: String = rows
            .map(|(f, level)| format!("{f:.2}\t{level:.3}\n"))
            .collect();
        let path = local_path(file);
        let name = path.display().to_string();
        match std::fs::write(&path, format!("Frequency\tdB\n{rows}")) {
            Ok(()) => self.say(Tone::Good, Text::with(text::CURVE_SAVED, &[&name])),
            Err(error) => {
                let text = Text::with(text::FILE_ERROR, &[&name, &error.to_string()]);
                self.say(Tone::Error, text);
            }
        }
    }

    /// The repo with the files that were added to it before.
    pub(crate) fn with_own(&self, mut repo: OpenRepo) -> OpenRepo {
        for (id, phone) in &self.sites.own {
            if *id == repo.repo.id {
                list(&mut repo, phone);
            }
        }
        repo
    }
}
