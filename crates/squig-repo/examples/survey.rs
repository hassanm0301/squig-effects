// SPDX-License-Identifier: GPL-3.0-or-later
//! Opens every database on squig.link and loads one model from each, to find sites that the app
//! cannot read. Run it rarely: it asks other people's servers for about 750 files.
//!
//! `cargo run --release -p squig-repo --example survey -- CACHE_FOLDER`

use squig_repo::repo::load_site_list;
use squig_repo::{Http, OpenRepo, Repo, RepoError};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A single model may be listed without a file, so a few are tried before giving up on a database.
const MODELS: usize = 3;
const WORKERS: usize = 4;

fn main() -> ExitCode {
    let Some(cache) = std::env::args().nth(1).map(PathBuf::from) else {
        eprintln!("usage: survey CACHE_FOLDER");
        return ExitCode::from(2);
    };
    let http = Http::new(cache).with_total_limit(WORKERS);
    let repos = match load_site_list(&http) {
        Ok(repos) => repos,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..WORKERS {
            scope.spawn(|| {
                while let Some(repo) = repos.get(next.fetch_add(1, Ordering::Relaxed)) {
                    match check(&http, repo) {
                        Ok(summary) => println!("ok    {:<34} {summary}", repo.id),
                        Err(error) => {
                            println!("FAIL  {:<34} {error}", repo.id);
                            if let Ok(mut failures) = failures.lock() {
                                failures.push(format!("{} ({})", repo.url, error));
                            }
                        }
                    }
                }
            });
        }
    });
    let failures = failures.into_inner().unwrap_or_default();
    println!(
        "\n{} of {} databases work",
        repos.len() - failures.len(),
        repos.len()
    );
    for failure in &failures {
        println!("  {failure}");
    }
    ExitCode::SUCCESS
}

fn check(http: &Http, repo: &Repo) -> Result<String, RepoError> {
    let open = OpenRepo::open(http, repo)?;
    let mut result = Err(RepoError::NotFound("no models listed".to_owned()));
    let mut tried = 0;
    for phone in open.book.phones().take(MODELS) {
        tried += 1;
        result = open.load_phone(http, &phone.variants[0]);
        if !matches!(result, Err(RepoError::NotFound(_))) {
            break;
        }
    }
    let loaded = result?;
    let first_target = open.config.targets.iter().flat_map(|g| &g.targets).next();
    let target = match first_target.map(|name| open.load_target(http, name)) {
        None => "none listed",
        Some(Ok(_)) => "ok",
        Some(Err(_)) => "missing",
    };
    Ok(format!(
        "{:?}, {} models, channels {}, samples {}, model {tried}, target {target}",
        open.config.engine,
        open.book.phones().count(),
        loaded
            .channels
            .iter()
            .map(|c| c.side.as_str())
            .collect::<String>(),
        loaded
            .channels
            .iter()
            .map(|c| c.samples.len())
            .max()
            .unwrap_or(0),
    ))
}
