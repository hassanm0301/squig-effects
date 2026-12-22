// SPDX-License-Identifier: GPL-3.0-or-later
//! The user's EQs: one folder with a subfolder for each database, and in there one for each model.

use crate::files::write_atomic;
use crate::names::{MAX_NAME, clean};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use squig_core::customize::Values;
use squig_core::{Band, apo};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use time::OffsetDateTime;

const FORMAT: u32 = 1;
const EXTENSION: &str = ".squigeq.json";
const REPO_FILE: &str = "repo.json";

#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    #[error("{}: {source}", .path.display())]
    File { path: PathBuf, source: io::Error },
    #[error("{}: not an EQ", .0.display())]
    NotAnEq(PathBuf),
    #[error("{}: made by a newer version", .0.display())]
    TooNew(PathBuf),
    #[error("the name {0:?} is in use")]
    NameInUse(String),
    /// The folder belongs to EasyEffects or holds backups.
    #[error("{}: reserved for something else", .0.display())]
    Reserved(PathBuf),
    #[error("{}: a copy differs from the original", .0.display())]
    BadCopy(PathBuf),
}

type Result<T> = std::result::Result<T, LibraryError>;

trait At<T> {
    fn at(self, path: &Path) -> Result<T>;
}

impl<T> At<T> for io::Result<T> {
    fn at(self, path: &Path) -> Result<T> {
        self.map_err(|source| LibraryError::File {
            path: path.to_owned(),
            source,
        })
    }
}

/// The file format.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedEq {
    format: u32,
    pub name: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub modified: OffsetDateTime,
    pub source: Source,
    /// Name of the target the EQ was made for. Empty if there was none.
    #[serde(default)]
    pub target: String,
    /// Address of the target if it is a file on this computer.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub target_file: String,
    /// How the target was adjusted.
    #[serde(default, skip_serializing_if = "Values::is_empty")]
    pub target_adjustments: Values,
    /// Name of the target that was subtracted from the measurement. Empty if there was none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub compensation: String,
    pub preamp: Preamp,
    pub bands: Vec<Band>,
}

/// The measurement an EQ was made for.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Source {
    /// ID of the database, which is also the name of its folder.
    pub repo: String,
    /// Name of the database, for reading.
    #[serde(skip)]
    pub repo_name: String,
    pub url: String,
    pub brand: String,
    pub model: String,
    /// Name of the measurement file, which tells variants of a model apart.
    pub file: String,
}

impl Source {
    pub fn full_name(&self) -> String {
        format!("{} {}", self.brand, self.model).trim().to_owned()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Preamp {
    pub auto: bool,
    pub db: f64,
}

impl SavedEq {
    pub fn new(name: &str, source: Source, target: &str, preamp: Preamp, bands: Vec<Band>) -> Self {
        let now = now();
        Self {
            format: FORMAT,
            name: name.to_owned(),
            created: now,
            modified: now,
            source,
            target: target.to_owned(),
            target_file: String::new(),
            target_adjustments: Values::new(),
            compensation: String::new(),
            preamp,
            bands,
        }
    }
}

fn now() -> OffsetDateTime {
    let now = OffsetDateTime::now_utc();
    now.replace_nanosecond(0).unwrap_or(now)
}

/// A saved EQ and its place.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    pub eq: SavedEq,
}

/// Everything in the library, sorted by name.
#[derive(Debug, Clone, PartialEq)]
pub struct RepoFolder {
    pub id: String,
    pub name: String,
    pub url: String,
    pub models: Vec<ModelFolder>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelFolder {
    pub name: String,
    pub path: PathBuf,
    pub eqs: Vec<Model>,
}

/// An EQ file in a model's folder.
#[derive(Debug, Clone, PartialEq)]
pub enum Model {
    Eq(Box<Entry>),
    /// Made by a newer version of the app.
    TooNew(PathBuf),
}

#[derive(Debug, Serialize, Deserialize)]
struct RepoFile {
    format: u32,
    url: String,
    name: String,
}

#[derive(Debug, Clone)]
pub struct Library {
    root: PathBuf,
}

impl Library {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Saves an EQ under its name. An EQ that is already in `path` is replaced and, if its name has changed,
    /// renamed. Any other EQ with this name is an error.
    pub fn save(&self, eq: &SavedEq, path: Option<&Path>) -> Result<Entry> {
        let folder = match path.and_then(Path::parent) {
            Some(folder) => folder.to_owned(),
            None => self.model_folder(&eq.source)?,
        };
        let new_path = eq_path(&folder, &eq.name)?;
        if new_path.exists() && path != Some(&new_path) {
            return Err(LibraryError::NameInUse(eq.name.clone()));
        }
        self.write_repo_file(&eq.source)?;
        let mut eq = eq.clone();
        eq.modified = now();
        write_eq(&new_path, &eq)?;
        if let Some(old) = path.filter(|old| *old != new_path) {
            remove_eq(old)?;
        }
        Ok(Entry { path: new_path, eq })
    }

    pub fn load(path: &Path) -> Result<Entry> {
        let text = fs::read(path).at(path)?;
        let value: serde_json::Value =
            serde_json::from_slice(&text).map_err(|_| LibraryError::NotAnEq(path.to_owned()))?;
        if value["format"].as_u64().is_some_and(|f| f > FORMAT.into()) {
            return Err(LibraryError::TooNew(path.to_owned()));
        }
        let eq =
            serde_json::from_value(value).map_err(|_| LibraryError::NotAnEq(path.to_owned()))?;
        Ok(Entry {
            path: path.to_owned(),
            eq,
        })
    }

    pub fn rename(&self, path: &Path, name: &str) -> Result<Entry> {
        let mut entry = Self::load(path)?;
        name.trim().clone_into(&mut entry.eq.name);
        self.save(&entry.eq, Some(path))
    }

    /// Copies an EQ to a free name such as *My EQ (2)*.
    pub fn duplicate(&self, path: &Path) -> Result<Entry> {
        let mut entry = Self::load(path)?;
        let folder = path.parent().unwrap_or(&self.root);
        entry.eq.name = free_name(folder, &entry.eq.name)?;
        entry.eq.created = now();
        let target = eq_path(folder, &entry.eq.name)?;
        entry.eq.modified = now();
        write_eq(&target, &entry.eq)?;
        Ok(Entry {
            path: target,
            eq: entry.eq,
        })
    }

    /// Removes an EQ with the given function, which should move files to the trash. Folders that become empty
    /// are removed.
    pub fn delete(&self, path: &Path, remove: impl Fn(&Path) -> io::Result<()>) -> Result<()> {
        Self::load(path)?;
        remove(path).at(path)?;
        let text = text_path(path);
        if text.exists() {
            remove(&text).at(&text)?;
        }
        // Fails if the folder holds anything else, which is what should happen.
        if let Some(folder) = path.parent().filter(|folder| *folder != self.root) {
            let _ = fs::remove_dir(folder);
        }
        Ok(())
    }

    /// The EQs of one model, newest first.
    pub fn eqs(&self, source: &Source) -> Vec<Entry> {
        let Ok(folder) = self.model_folder(source) else {
            return Vec::new();
        };
        let mut eqs: Vec<_> = read_models(&folder)
            .into_iter()
            .filter_map(|model| match model {
                Model::Eq(entry) => Some(*entry),
                Model::TooNew(_) => None,
            })
            .collect();
        eqs.sort_by_key(|entry| std::cmp::Reverse(entry.eq.modified));
        eqs
    }

    pub fn list(&self) -> Vec<RepoFolder> {
        let mut repos: Vec<_> = folders(&self.root)
            .into_iter()
            .filter_map(|(id, path)| {
                let models: Vec<_> = folders(&path)
                    .into_iter()
                    .filter_map(|(name, path)| {
                        let eqs = read_models(&path);
                        (!eqs.is_empty()).then_some(ModelFolder { name, path, eqs })
                    })
                    .collect();
                if models.is_empty() {
                    return None;
                }
                let about: Option<RepoFile> = fs::read(path.join(REPO_FILE))
                    .ok()
                    .and_then(|text| serde_json::from_slice(&text).ok());
                let (name, url) = about.map_or_else(
                    || (id.clone(), String::new()),
                    |about| (about.name, about.url),
                );
                Some(RepoFolder {
                    id,
                    name,
                    url,
                    models,
                })
            })
            .collect();
        repos.sort_by_key(|repo| repo.name.to_lowercase());
        repos
    }

    /// A name such as *My EQ (2)* that no EQ of this model has.
    pub fn free_name(&self, source: &Source, name: &str) -> Result<String> {
        free_name(&self.model_folder(source)?, name)
    }

    /// Whether a new EQ with this name would replace another one.
    pub fn has(&self, source: &Source, name: &str) -> bool {
        self.model_folder(source)
            .and_then(|folder| eq_path(&folder, name))
            .is_ok_and(|path| path.exists())
    }

    /// The folder of a model. If cleaning turned another name into the same one, a part of the hash of the
    /// name is added.
    fn model_folder(&self, source: &Source) -> Result<PathBuf> {
        let repo = self.root.join(clean(&source.repo, MAX_NAME));
        Ok(distinct(
            &source.full_name(),
            |name| repo.join(name),
            |folder| {
                read_models(folder).first().is_none_or(|model| match model {
                    Model::Eq(entry) => entry.eq.source.full_name() == source.full_name(),
                    Model::TooNew(_) => true,
                })
            },
        ))
    }

    fn write_repo_file(&self, source: &Source) -> Result<()> {
        let path = self
            .root
            .join(clean(&source.repo, MAX_NAME))
            .join(REPO_FILE);
        if path.exists() {
            return Ok(());
        }
        let about = RepoFile {
            format: FORMAT,
            url: source.url.clone(),
            name: source.repo_name.clone(),
        };
        write_json(&path, &about)
    }

    /// Checks whether a folder can hold the library.
    pub fn check_root(root: &Path, reserved: &[PathBuf]) -> Result<()> {
        fs::create_dir_all(root).at(root)?;
        let real = fs::canonicalize(root).at(root)?;
        for folder in reserved {
            let folder = fs::canonicalize(folder).unwrap_or_else(|_| folder.clone());
            if real.starts_with(&folder) || folder.starts_with(&real) {
                return Err(LibraryError::Reserved(root.to_owned()));
            }
        }
        let probe = real.join(".squig-probe");
        write_atomic(&probe, b"").at(root)?;
        fs::remove_file(&probe).at(root)
    }

    /// Copies the library to another folder. `switch` is called when every copy is complete, to save the new
    /// place. The originals are deleted only if that succeeds.
    pub fn move_to(&self, root: &Path, switch: impl FnOnce() -> io::Result<()>) -> Result<Library> {
        let mut files = Vec::new();
        for (_, repo) in folders(&self.root) {
            files.extend(Some(repo.join(REPO_FILE)).filter(|path| path.is_file()));
            for (_, model) in folders(&repo) {
                files.extend(library_files(&model));
            }
        }
        let mut copies = Vec::new();
        let copied = files.iter().try_for_each(|file| {
            let Ok(name) = file.strip_prefix(&self.root) else {
                return Ok(());
            };
            let copy = root.join(name);
            let contents = fs::read(file).at(file)?;
            if copy.exists() {
                // The same library may have been copied before. Anything else is left alone.
                if fs::read(&copy).at(&copy)? == contents || name.ends_with(REPO_FILE) {
                    return Ok(());
                }
                return Err(LibraryError::NameInUse(name.display().to_string()));
            }
            write_atomic(&copy, &contents).at(&copy)?;
            copies.push(copy.clone());
            if fs::read(&copy).at(&copy)? != contents {
                return Err(LibraryError::BadCopy(copy));
            }
            Ok(())
        });
        let switched = copied.and_then(|()| switch().at(root));
        if let Err(error) = switched {
            for copy in copies {
                let _ = fs::remove_file(&copy);
                remove_empty_folders(&copy, root);
            }
            return Err(error);
        }
        for file in &files {
            match fs::remove_file(file) {
                Ok(()) => remove_empty_folders(file, &self.root),
                Err(error) => tracing::warn!("{} stays: {error}", file.display()),
            }
        }
        Ok(Library::new(root.to_owned()))
    }
}

/// Removes the folders above a file, up to the root, as long as they are empty.
fn remove_empty_folders(file: &Path, root: &Path) {
    let folders = file.ancestors().skip(1);
    for folder in folders.take_while(|folder| *folder != root && folder.starts_with(root)) {
        if fs::remove_dir(folder).is_err() {
            break;
        }
    }
}

/// Subfolders with names that are not hidden, sorted.
fn folders(folder: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut folders: Vec<_> = entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| Some((entry.file_name().into_string().ok()?, entry.path())))
        .filter(|(name, _)| !name.starts_with('.'))
        .collect();
    folders.sort_by_key(|(name, _)| name.to_lowercase());
    folders
}

/// Files in a model's folder that the app wrote.
fn library_files(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let eqs = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| is_eq(path));
    eqs.flat_map(|path| [text_path(&path), path])
        .filter(|path| path.is_file())
        .collect()
}

fn read_models(folder: &Path) -> Vec<Model> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut models: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| is_eq(path))
        .filter_map(|path| match Library::load(&path) {
            Ok(entry) => Some(Model::Eq(Box::new(entry))),
            Err(LibraryError::TooNew(path)) => Some(Model::TooNew(path)),
            Err(error) => {
                tracing::warn!("skipped {error}");
                None
            }
        })
        .collect();
    models.sort_by_key(|model| match model {
        Model::Eq(entry) => entry.eq.name.to_lowercase(),
        Model::TooNew(path) => path.to_string_lossy().to_lowercase(),
    });
    models
}

fn is_eq(path: &Path) -> bool {
    path.to_str().is_some_and(|path| path.ends_with(EXTENSION))
}

/// The Equalizer APO text next to an EQ.
fn text_path(path: &Path) -> PathBuf {
    let path = path.to_string_lossy();
    PathBuf::from(format!(
        "{}.txt",
        path.strip_suffix(EXTENSION).unwrap_or(&path)
    ))
}

fn write_eq(path: &Path, eq: &SavedEq) -> Result<()> {
    write_json(path, eq)?;
    let text = text_path(path);
    write_atomic(&text, apo::export(eq.preamp.db, &eq.bands).as_bytes()).at(&text)
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let text = serde_json::to_vec_pretty(value)
        .map_err(io::Error::from)
        .at(path)?;
    write_atomic(path, &text).at(path)
}

fn remove_eq(path: &Path) -> Result<()> {
    fs::remove_file(path).at(path)?;
    let text = text_path(path);
    if text.exists() {
        fs::remove_file(&text).at(&text)?;
    }
    Ok(())
}

/// The file of an EQ with this name, whether it exists or not.
fn eq_path(folder: &Path, name: &str) -> Result<PathBuf> {
    // Room for the hash, a number and the extension within the usual limit of 255 bytes.
    Ok(distinct(
        name,
        |name| folder.join(format!("{name}{EXTENSION}")),
        |path| !path.exists() || Library::load(path).is_ok_and(|entry| entry.eq.name == name),
    ))
}

fn free_name(folder: &Path, name: &str) -> Result<String> {
    // *My EQ (2)* continues with *My EQ (3)*.
    let (base, mut number) = name
        .strip_suffix(')')
        .and_then(|rest| rest.rsplit_once(" ("))
        .and_then(|(base, number)| Some((base, number.parse::<u32>().ok()?)))
        .unwrap_or((name, 1));
    let mut candidate = name.to_owned();
    while eq_path(folder, &candidate)?.exists() {
        number = number.saturating_add(1);
        candidate = format!("{base} ({number})");
    }
    Ok(candidate)
}

/// Turns a name into a path. `is_same` tells whether something that is already there belongs to this name.
fn distinct(
    name: &str,
    to_path: impl Fn(&str) -> PathBuf,
    is_same: impl Fn(&Path) -> bool,
) -> PathBuf {
    let cleaned = clean(name, MAX_NAME);
    let path = to_path(&cleaned);
    if is_same(&path) {
        return path;
    }
    let hash = Sha256::digest(name.as_bytes());
    to_path(&format!("{cleaned} ({:02x}{:02x})", hash[0], hash[1]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use squig_core::FilterKind;

    fn library() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::new(dir.path().join("library"));
        (dir, library)
    }

    fn eq(name: &str, model: &str) -> SavedEq {
        let source = Source {
            repo: "site-headphones".into(),
            repo_name: "Site".into(),
            url: "https://site.squig.link/headphones/".into(),
            brand: "Brand".into(),
            model: model.into(),
            file: format!("Brand {model}"),
        };
        let preamp = Preamp {
            auto: true,
            db: -3.0,
        };
        let bands = vec![Band::new(FilterKind::Peak, 105.0, 3.0, 0.7)];
        SavedEq::new(name, source, "DF Target", preamp, bands)
    }

    #[test]
    fn follows_the_folder_layout() {
        let (_dir, library) = library();
        let entry = library.save(&eq("My EQ", "One/Two"), None).unwrap();
        let folder = library.root().join("site-headphones/Brand One_Two");
        assert_eq!(entry.path, folder.join("My EQ.squigeq.json"));
        let text = fs::read_to_string(folder.join("My EQ.txt")).unwrap();
        assert!(text.contains("Filter 1: ON PK Fc 105 Hz Gain 3"), "{text}");
        let about = fs::read_to_string(library.root().join("site-headphones/repo.json")).unwrap();
        assert!(about.contains("\"name\": \"Site\""));

        let list = library.list();
        assert_eq!((list[0].name.as_str(), list[0].models.len()), ("Site", 1));
        assert_eq!(library.eqs(&entry.eq.source)[0].path, entry.path);
    }

    #[test]
    fn different_names_never_share_a_place() {
        let (_dir, library) = library();
        let first = library.save(&eq("A/B", "M/1"), None).unwrap();
        let second = library.save(&eq("A_B", "M/1"), None).unwrap();
        let third = library.save(&eq("A/B", "M_1"), None).unwrap();
        assert_ne!(first.path, second.path);
        assert_ne!(first.path.parent(), third.path.parent());
        // The same names find the same places again.
        assert!(library.has(&first.eq.source, "A/B"));
        assert!(library.has(&second.eq.source, "A_B"));
        assert_eq!(library.eqs(&first.eq.source).len(), 2);
        assert_eq!(library.eqs(&third.eq.source).len(), 1);
    }

    #[test]
    fn saving_again_replaces_and_renames() {
        let (_dir, library) = library();
        let mut entry = library.save(&eq("One", "M"), None).unwrap();
        assert!(matches!(
            library.save(&eq("One", "M"), None),
            Err(LibraryError::NameInUse(_))
        ));
        entry.eq.bands.clear();
        let entry = library.save(&entry.eq, Some(&entry.path)).unwrap();
        let entry = library.rename(&entry.path, " Two ").unwrap();
        assert_eq!(entry.eq.name, "Two");
        assert_eq!(
            fs::read_dir(entry.path.parent().unwrap()).unwrap().count(),
            2
        );

        let copy = library.duplicate(&entry.path).unwrap();
        let copy = library.duplicate(&copy.path).unwrap();
        assert_eq!(copy.eq.name, "Two (3)");
        assert!(matches!(
            library.rename(&copy.path, "Two"),
            Err(LibraryError::NameInUse(_))
        ));
    }

    #[test]
    fn deletes_only_its_own_files() {
        let (_dir, library) = library();
        let entry = library.save(&eq("One", "M"), None).unwrap();
        let folder = entry.path.parent().unwrap();
        let note = folder.join("note.md");
        fs::write(&note, "mine").unwrap();
        library.delete(&entry.path, |p| fs::remove_file(p)).unwrap();
        assert!(note.exists());
        assert_eq!(fs::read_dir(folder).unwrap().count(), 1);
        assert!(library.list().is_empty());
        assert!(library.delete(&note, |p| fs::remove_file(p)).is_err());

        let entry = library.save(&eq("One", "N"), None).unwrap();
        library.delete(&entry.path, |p| fs::remove_file(p)).unwrap();
        assert!(!entry.path.parent().unwrap().exists());
    }

    #[test]
    fn newer_files_are_shown_but_not_opened() {
        let (_dir, library) = library();
        let entry = library.save(&eq("One", "M"), None).unwrap();
        let folder = entry.path.parent().unwrap();
        fs::write(folder.join("New.squigeq.json"), r#"{"format": 2}"#).unwrap();
        fs::write(folder.join("Bad.squigeq.json"), "{").unwrap();
        let list = library.list();
        assert_eq!(list[0].models[0].eqs.len(), 2);
        assert!(matches!(list[0].models[0].eqs[0], Model::TooNew(_)));
        assert!(folder.join("Bad.squigeq.json").exists());
    }

    #[test]
    fn moves_only_after_everything_is_copied() {
        let (dir, library) = library();
        library.save(&eq("One", "M"), None).unwrap();
        library.save(&eq("Two", "N"), None).unwrap();
        let note = library.root().join("note.md");
        fs::write(&note, "mine").unwrap();
        let new = dir.path().join("new");

        // Saving the setting fails: everything stays where it was.
        let failed = library.move_to(&new, || Err(io::Error::other("full")));
        assert!(failed.is_err());
        assert_eq!(library.list()[0].models.len(), 2);
        assert!(!new.join("site-headphones").exists());

        // Something else has the same name: nothing is replaced.
        let other = new.join("site-headphones/Brand M/One.txt");
        fs::create_dir_all(other.parent().unwrap()).unwrap();
        fs::write(&other, "other").unwrap();
        assert!(library.move_to(&new, || Ok(())).is_err());
        assert_eq!(fs::read(&other).unwrap(), b"other");
        assert_eq!(library.list()[0].models.len(), 2);
        fs::remove_file(&other).unwrap();

        let moved = library.move_to(&new, || Ok(())).unwrap();
        assert_eq!(moved.list()[0].models.len(), 2);
        assert_eq!(moved.list()[0].name, "Site");
        assert!(note.exists());
        assert!(!library.root().join("site-headphones").exists());
    }

    #[test]
    fn refuses_reserved_roots() {
        let dir = tempfile::tempdir().unwrap();
        let reserved = dir.path().join("easyeffects");
        fs::create_dir(&reserved).unwrap();
        let check = |path: &Path| Library::check_root(path, std::slice::from_ref(&reserved));
        assert!(matches!(
            check(&reserved.join("eqs")),
            Err(LibraryError::Reserved(_))
        ));
        assert!(matches!(check(dir.path()), Err(LibraryError::Reserved(_))));
        check(&dir.path().join("library")).unwrap();
        assert!(matches!(
            check(Path::new("/proc/library")),
            Err(LibraryError::File { .. })
        ));
    }

    #[test]
    fn long_names_fit() {
        let (_dir, library) = library();
        let long = "水".repeat(200);
        let entry = library.save(&eq(&long, &long), None).unwrap();
        assert_eq!(entry.eq.name, long);
        let copy = library.duplicate(&entry.path).unwrap();
        assert_ne!(copy.path, entry.path);
    }
}
