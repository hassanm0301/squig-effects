// SPDX-License-Identifier: GPL-3.0-or-later
//! Opening a database and loading curves from it.

use crate::config::{Engine, RepoConfig, config_script, without_target};
use crate::error::RepoError;
use crate::http::{DAY, Http, MONTH};
use crate::phonebook::{PhoneBook, Samples, Variant};
use crate::site::{Repo, SITE_LIST, parse_site_list};
use squig_core::{Curve, Measurement, MeasurementError};
use url::Url;

/// Downloads the list of squig.link databases.
pub fn load_site_list(http: &Http) -> Result<Vec<Repo>, RepoError> {
    let url = Url::parse(SITE_LIST).map_err(|e| RepoError::BadSiteList(e.to_string()))?;
    parse_site_list(&http.get(&url, DAY)?.body)
}

/// A database with its configuration and list of models.
#[derive(Debug, Clone)]
pub struct OpenRepo {
    pub repo: Repo,
    pub config: RepoConfig,
    pub book: PhoneBook,
    /// The server could not be reached and older copies were used.
    pub stale: bool,
    /// Address of the page after redirects. File names are relative to it.
    page: Url,
}

/// The curves of one model, target or pair of bounds.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub channels: Vec<Channel>,
    pub stale: bool,
}

/// One side of a headphone, measured once or more.
#[derive(Debug, Clone, PartialEq)]
pub struct Channel {
    /// `L`, `R`, or empty for a target.
    pub side: String,
    /// Raw curves. Never empty.
    pub samples: Vec<Curve>,
}

impl OpenRepo {
    /// A database whose lists are already known.
    pub fn with(repo: Repo, config: RepoConfig, book: PhoneBook) -> Self {
        Self {
            page: repo.url.clone(),
            repo,
            config,
            book,
            stale: false,
        }
    }

    pub fn open(http: &Http, repo: &Repo) -> Result<Self, RepoError> {
        let page = http.get(&repo.url, DAY)?;
        let mut stale = page.stale;
        let html = String::from_utf8_lossy(&page.body);
        let config = match config_script(&html) {
            Some(script) => {
                let script = http.get(&join(&page.url, &script)?, DAY)?;
                stale |= script.stale;
                RepoConfig::parse(&String::from_utf8_lossy(&script.body))
            }
            None => RepoConfig::default(),
        };
        let book = http.get(&join(&page.url, &config.phone_book)?, DAY)?;
        stale |= book.stale;
        let book = PhoneBook::parse(&book.body)?;
        Ok(Self {
            repo: repo.clone(),
            config,
            book,
            stale,
            page: page.url,
        })
    }

    /// Makes the next [`OpenRepo::open`] ask the server again.
    pub fn expire(&self, http: &Http) {
        http.expire(&self.repo.url);
        if let Ok(book) = join(&self.page, &self.config.phone_book) {
            http.expire(&book);
        }
    }

    /// Loads every channel and sample of a model.
    pub fn load_phone(&self, http: &Http, variant: &Variant) -> Result<Loaded, RepoError> {
        let numbered = |count: u32| -> Vec<(String, String)> {
            (1..=count)
                .map(|n| (variant.file.clone(), n.to_string()))
                .collect()
        };
        let plain = vec![(variant.file.clone(), String::new())];
        let samples = match &variant.samples {
            Samples::Files(files) => files.iter().map(|f| (f.clone(), String::new())).collect(),
            Samples::Count(count) => numbered(*count),
            Samples::Default if self.config.samples > 1 => numbered(self.config.samples),
            Samples::Default => plain.clone(),
            Samples::Own => return crate::own::load_phone(&variant.file),
        };
        match self.load_sides(http, &self.config.phone_folder, &samples) {
            Err(RepoError::NotFound(_)) if samples != plain => {
                self.load_sides(http, &self.config.phone_folder, &plain)
            }
            result => result,
        }
        .map_err(|error| match error {
            RepoError::NotFound(_) => RepoError::NotFound(variant.file.clone()),
            other => other,
        })
    }

    /// Loads a target by its name without the word "Target".
    pub fn load_target(&self, http: &Http, name: &str) -> Result<Loaded, RepoError> {
        let name = match self.config.engine {
            Engine::CrinGraph => name,
            Engine::ModernGraphTool => without_target(name),
        };
        let file = format!("{name} Target");
        let mut found = None;
        for folder in &self.config.target_folders {
            found = self.load_file(http, folder, &file)?;
            if found.is_some() {
                break;
            }
        }
        let (curve, stale) = found.ok_or(RepoError::NotFound(file))?;
        Ok(Loaded {
            channels: vec![Channel {
                side: String::new(),
                samples: vec![curve],
            }],
            stale,
        })
    }

    /// Loads the preference bounds around a target. The files are relative to it.
    pub fn load_bounds(&self, http: &Http, target: &str) -> Result<Loaded, RepoError> {
        let bounds = self
            .config
            .bounds
            .as_ref()
            .ok_or_else(|| RepoError::NotFound("preference bounds".to_owned()))?;
        let mut loaded = self.load_sides(
            http,
            &bounds.folder,
            &[(bounds.name.clone(), String::new())],
        )?;
        let base = self.load_target(http, target)?;
        loaded.stale |= base.stale;
        let base = base.channels.first().and_then(|c| c.samples.first());
        let samples = loaded.channels.iter_mut().flat_map(|c| &mut c.samples);
        for (curve, base) in samples.zip(base.into_iter().cycle()) {
            *curve = curve.plus(base);
        }
        Ok(loaded)
    }

    fn load_sides(
        &self,
        http: &Http,
        folder: &str,
        samples: &[(String, String)],
    ) -> Result<Loaded, RepoError> {
        let results: Vec<_> = std::thread::scope(|scope| {
            let threads: Vec<_> = self
                .config
                .channels
                .iter()
                .flat_map(|side| samples.iter().map(move |sample| (side, sample)))
                .map(|(side, (file, number))| {
                    let name = format!("{file} {side}{number}");
                    (
                        side,
                        scope.spawn(move || self.load_file(http, folder, &name)),
                    )
                })
                .collect();
            threads
                .into_iter()
                .map(|(side, thread)| (side, thread.join()))
                .collect()
        });
        let mut loaded = Loaded {
            channels: Vec::new(),
            stale: false,
        };
        for (side, result) in results {
            let result = result.unwrap_or_else(|_| Err(RepoError::NotFound(side.clone())))?;
            let Some((curve, stale)) = result else {
                continue;
            };
            loaded.stale |= stale;
            match loaded.channels.iter_mut().find(|c| c.side == *side) {
                Some(channel) => channel.samples.push(curve),
                None => {
                    loaded.channels.push(Channel {
                        side: side.clone(),
                        samples: vec![curve],
                    });
                }
            }
        }
        if loaded.channels.is_empty() {
            let name = samples.first().map(|s| s.0.clone()).unwrap_or_default();
            return Err(RepoError::NotFound(name));
        }
        Ok(loaded)
    }

    /// Loads one file. A missing file is `None`, because sites often have only one channel.
    fn load_file(
        &self,
        http: &Http,
        folder: &str,
        name: &str,
    ) -> Result<Option<(Curve, bool)>, RepoError> {
        let url = join(&self.page, &format!("{folder}{}.txt", escape(name)))?;
        let file = match http.get(&url, MONTH) {
            Ok(file) => file,
            Err(RepoError::NotFound(_)) => return Ok(None),
            Err(error) => return Err(error),
        };
        match Measurement::parse(name, &file.body) {
            Ok(measurement) => Ok(Some((measurement.to_curve(), file.stale))),
            // Some servers answer with a page instead of "not found".
            Err(MeasurementError::TooFewRows { rows: 0, .. })
                if file.body.trim_ascii_start().starts_with(b"<") =>
            {
                Ok(None)
            }
            Err(error) => Err(error.into()),
        }
    }
}

fn join(page: &Url, path: &str) -> Result<Url, RepoError> {
    let url = page
        .join(path)
        .map_err(|_| RepoError::BadAddress(path.to_owned()))?;
    match url.scheme() {
        "http" | "https" => Ok(url),
        _ => Err(RepoError::BadAddress(path.to_owned())),
    }
}

/// Protects characters in a file name that would end the path of an address.
fn escape(name: &str) -> String {
    let bytes = name.as_bytes();
    let is_hex = |i: usize| bytes.get(i).is_some_and(u8::is_ascii_hexdigit);
    let mut escaped = String::with_capacity(name.len());
    for (i, c) in name.char_indices() {
        match c {
            '?' => escaped.push_str("%3F"),
            '#' => escaped.push_str("%23"),
            '%' if !(is_hex(i + 1) && is_hex(i + 2)) => escaped.push_str("%25"),
            c => escaped.push(c),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::{Request, Response, Transport, TransportError};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    /// A small site kept in memory. Records what was asked for.
    #[derive(Clone, Default)]
    struct Site {
        files: Arc<HashMap<String, (u16, String)>>,
        asked: Arc<Mutex<Vec<String>>>,
    }

    impl Site {
        fn new(files: &[(&str, &str)]) -> Self {
            let files = files
                .iter()
                .map(|(path, body)| {
                    (
                        format!("https://a.squig.link/{path}"),
                        (200, (*body).to_owned()),
                    )
                })
                .collect();
            Self {
                files: Arc::new(files),
                asked: Arc::default(),
            }
        }

        fn http(&self) -> Http {
            Http::with_transport(Box::new(self.clone()), None)
        }
    }

    impl Transport for Site {
        fn fetch(&self, request: &Request) -> Result<Response, TransportError> {
            self.asked.lock().unwrap().push(request.url.clone());
            let (status, body) = self
                .files
                .get(&request.url)
                .cloned()
                .unwrap_or((404, String::new()));
            Ok(Response {
                status,
                url: request.url.clone(),
                body: body.into(),
                ..Response::default()
            })
        }
    }

    const PAGE: &str = r#"<script src="config.js"></script>"#;

    fn open(site: &Site) -> OpenRepo {
        OpenRepo::open(&site.http(), &Repo::from_address("a.squig.link").unwrap()).unwrap()
    }

    #[test]
    fn opens_a_cringraph_site() {
        let site = Site::new(&[
            ("", PAGE),
            (
                "config.js",
                r#"const DIR = "data/", targets = [{type:"N", files:["DF"]}];"#,
            ),
            (
                "data/phone_book.json",
                r##"[{"name":"B","phones":["One #1 50%?"]}]"##,
            ),
            ("data/One%20%231%2050%25%3F%20R.txt", "20 1\n20000 1"),
            ("data/targets/DF%20Target.txt", "20 2\n20000 2"),
            ("data/Old%20Target.txt", "20 3\n20000 3"),
        ]);
        let repo = open(&site);
        let phone = repo.book.phones().next().unwrap();
        let loaded = repo.load_phone(&site.http(), &phone.variants[0]).unwrap();
        assert_eq!(loaded.channels.len(), 1);
        assert_eq!(loaded.channels[0].side, "R");
        assert_eq!(loaded.channels[0].samples[0], Curve::flat(1.0));
        let target = repo.load_target(&site.http(), "DF").unwrap();
        assert_eq!(target.channels[0].samples[0], Curve::flat(2.0));
        let old = repo.load_target(&site.http(), "Old").unwrap();
        assert_eq!(old.channels[0].samples[0], Curve::flat(3.0));
        assert_eq!(
            repo.load_target(&site.http(), "None"),
            Err(RepoError::NotFound("None Target".into()))
        );
    }

    #[test]
    fn loads_numbered_samples() {
        let site = Site::new(&[
            ("", PAGE),
            ("config.js", "const num_samples = 3;"),
            (
                "data/phone_book.json",
                r#"[{"name":"B","phones":["One","Two"]}]"#,
            ),
            ("data/One%20L1.txt", "20 1\n20000 1"),
            ("data/One%20L2.txt", "20 2\n20000 2"),
            ("data/One%20R1.txt", "20 3\n20000 3"),
            ("data/Two%20L.txt", "20 4\n20000 4"),
        ]);
        let repo = open(&site);
        let phones: Vec<_> = repo.book.phones().collect();
        let one = repo
            .load_phone(&site.http(), &phones[0].variants[0])
            .unwrap();
        assert_eq!(
            (one.channels[0].samples.len(), one.channels[1].samples.len()),
            (2, 1)
        );
        let two = repo
            .load_phone(&site.http(), &phones[1].variants[0])
            .unwrap();
        assert_eq!(two.channels[0].samples, [Curve::flat(4.0)]);
    }

    #[test]
    fn opens_a_modern_site() {
        let site = Site::new(&[
            ("", PAGE),
            (
                "config.js",
                r#"const CONFIG = { PATH: { PHONE_MEASUREMENT: "./data/phones" } };"#,
            ),
            (
                "data/phone_book.json",
                r#"[{"name":"B","phones":[{"name":"X","file":"B X"}]}]"#,
            ),
            ("data/phones/B%20X%20L.txt", "20 1\n20000 1"),
            ("data/target/%E2%88%86%20DF%20Target.txt", "20 2\n20000 2"),
        ]);
        let repo = open(&site);
        let phone = repo.book.phones().next().unwrap();
        assert!(repo.load_phone(&site.http(), &phone.variants[0]).is_ok());
        assert!(repo.load_target(&site.http(), "∆ DF").is_ok());
        assert!(repo.load_target(&site.http(), "∆ DF Target").is_ok());
    }

    #[test]
    fn pages_instead_of_errors_count_as_missing() {
        let site = Site::new(&[
            ("", PAGE),
            ("config.js", ""),
            (
                "data/phone_book.json",
                r#"[{"name":"B","phones":["One","Two"]}]"#,
            ),
            ("data/One%20L.txt", "<!doctype html>"),
            ("data/One%20R.txt", "20 1\n20000 1"),
            ("data/Two%20L.txt", "20 1"),
        ]);
        let repo = open(&site);
        let phones: Vec<_> = repo.book.phones().collect();
        let one = repo
            .load_phone(&site.http(), &phones[0].variants[0])
            .unwrap();
        assert_eq!(one.channels.len(), 1);
        let two = repo.load_phone(&site.http(), &phones[1].variants[0]);
        assert!(matches!(two, Err(RepoError::Measurement(_))));
    }

    #[test]
    fn a_refusal_is_reported_as_such() {
        let mut site = Site::new(&[("", PAGE), ("config.js", "")]);
        let mut files = (*site.files).clone();
        files.insert(
            "https://a.squig.link/data/phone_book.json".into(),
            (403, String::new()),
        );
        site.files = Arc::new(files);
        let result = OpenRepo::open(&site.http(), &Repo::from_address("a.squig.link").unwrap());
        assert_eq!(result.unwrap_err(), RepoError::Forbidden);
    }

    #[test]
    fn fetches_nothing_unasked() {
        let site = Site::new(&[
            ("", PAGE),
            (
                "config.js",
                r#"const targets = [{type:"N", files:["DF"]}], init_phones = ["One"];"#,
            ),
            ("data/phone_book.json", r#"[{"name":"B","phones":["One"]}]"#),
        ]);
        open(&site);
        assert_eq!(site.asked.lock().unwrap().len(), 3);
    }
}
