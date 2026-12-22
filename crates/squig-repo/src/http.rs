// SPDX-License-Identifier: GPL-3.0-or-later
//! Downloads with a cache and limits that keep the load on other people's servers low.

use crate::error::RepoError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use squig_library::files::write_atomic;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use url::Url;

/// Lists and settings of a site.
pub const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// Measurements, which hardly ever change.
pub const MONTH: Duration = Duration::from_secs(30 * 24 * 60 * 60);

const MAX_BYTES: u64 = 8 * 1024 * 1024;
const PER_HOST: usize = 4;
const RETRY_AFTER: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Default)]
pub struct Request {
    pub url: String,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Response {
    pub status: u16,
    /// Address after redirects.
    pub url: String,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportError {
    Timeout,
    TooLarge,
    Unreachable(String),
}

/// The part that talks to the network, so that tests and sample data can replace it.
pub trait Transport: Send + Sync {
    fn fetch(&self, request: &Request) -> Result<Response, TransportError>;
}

/// The real network.
pub struct Network {
    agent: ureq::Agent,
}

impl Default for Network {
    fn default() -> Self {
        let config = ureq::Agent::config_builder()
            .user_agent(concat!("squig-effects/", env!("CARGO_PKG_VERSION")))
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(20)))
            .max_redirects(5)
            .http_status_as_error(false)
            .build();
        Self {
            agent: config.into(),
        }
    }
}

impl Transport for Network {
    fn fetch(&self, request: &Request) -> Result<Response, TransportError> {
        use ureq::ResponseExt as _;

        let translate = |e: ureq::Error| match e {
            ureq::Error::Timeout(_) => TransportError::Timeout,
            ureq::Error::BodyExceedsLimit(_) => TransportError::TooLarge,
            other => TransportError::Unreachable(other.to_string()),
        };
        let mut call = self.agent.get(&request.url);
        if let Some(etag) = &request.etag {
            call = call.header("If-None-Match", etag);
        }
        if let Some(date) = &request.last_modified {
            call = call.header("If-Modified-Since", date);
        }
        let mut response = call.call().map_err(translate)?;
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned)
        };
        let (etag, last_modified) = (header("etag"), header("last-modified"));
        let url = response.get_uri().to_string();
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .with_config()
            .limit(MAX_BYTES)
            .read_to_vec()
            .map_err(translate)?;
        Ok(Response {
            status,
            url,
            etag,
            last_modified,
            body,
        })
    }
}

/// A downloaded or cached file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    pub body: Vec<u8>,
    /// Address after redirects.
    pub url: Url,
    /// Taken from the cache because the server could not be reached.
    pub stale: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    address: String,
    url: String,
    status: u16,
    etag: Option<String>,
    last_modified: Option<String>,
    /// Seconds since 1970 when the server last confirmed the file.
    checked: u64,
}

pub struct Http {
    transport: Box<dyn Transport>,
    cache: Option<PathBuf>,
    hosts: Mutex<HashMap<String, Arc<Limit>>>,
    total: Option<Limit>,
}

impl Http {
    /// Uses the network, and keeps files in `cache`.
    pub fn new(cache: PathBuf) -> Self {
        Self::with_transport(Box::new(Network::default()), Some(cache))
    }

    pub fn with_transport(transport: Box<dyn Transport>, cache: Option<PathBuf>) -> Self {
        Self {
            transport,
            cache,
            hosts: Mutex::default(),
            total: None,
        }
    }

    /// Also limits the number of requests to all hosts together.
    #[must_use]
    pub fn with_total_limit(mut self, requests: usize) -> Self {
        self.total = Some(Limit::new(requests));
        self
    }

    /// Returns a file from the cache if it was checked within `keep`, otherwise from the server.
    pub fn get(&self, url: &Url, keep: Duration) -> Result<Fetched, RepoError> {
        let key = cache_key(url);
        let cached = self.read_cache(&key);
        if let Some((entry, body)) = &cached {
            // A missing file is remembered too, but not for as long as a present one.
            let keep = if entry.status == 200 {
                keep
            } else {
                keep.min(DAY)
            };
            let age = now().checked_sub(entry.checked);
            if age.is_some_and(|age| age < keep.as_secs()) {
                return finish(url, entry, body.clone(), false);
            }
        }

        let mut request = Request {
            url: url.to_string(),
            ..Request::default()
        };
        if let Some((entry, _)) = cached.as_ref().filter(|(entry, _)| entry.status == 200) {
            request.etag.clone_from(&entry.etag);
            request.last_modified.clone_from(&entry.last_modified);
        }
        let outcome = self.fetch_with_retry(url, &request);

        match (outcome, cached) {
            (Ok(response), Some((mut entry, body))) if response.status == 304 => {
                entry.checked = now();
                self.write_cache(&key, &entry, None);
                finish(url, &entry, body, false)
            }
            (Ok(response), _) if matches!(response.status, 200 | 404 | 410) => {
                let entry = Entry {
                    address: url.to_string(),
                    url: response.url,
                    status: response.status,
                    etag: response.etag,
                    last_modified: response.last_modified,
                    checked: now(),
                };
                let body = if entry.status == 200 {
                    response.body
                } else {
                    Vec::new()
                };
                self.write_cache(&key, &entry, Some(&body));
                finish(url, &entry, body, false)
            }
            // A refusal is respected even when an older copy exists.
            (Ok(response), _) if matches!(response.status, 401 | 403) => Err(RepoError::Forbidden),
            (Err(TransportError::TooLarge), _) => Err(RepoError::TooLarge(url.to_string())),
            (outcome, Some((entry, body))) if entry.status == 200 => {
                tracing::warn!(%url, ?outcome, "using the cached copy");
                finish(url, &entry, body, true)
            }
            (Ok(response), _) => Err(RepoError::Server(response.status)),
            (Err(TransportError::Timeout), _) => {
                Err(RepoError::Offline("the server took too long".to_owned()))
            }
            (Err(TransportError::Unreachable(reason)), _) => Err(RepoError::Offline(reason)),
        }
    }

    /// Makes the next [`Http::get`] of this address ask the server again.
    pub fn expire(&self, url: &Url) {
        let key = cache_key(url);
        if let Some((mut entry, _)) = self.read_cache(&key) {
            entry.checked = 0;
            self.write_cache(&key, &entry, None);
        }
    }

    fn fetch_with_retry(&self, url: &Url, request: &Request) -> Result<Response, TransportError> {
        let host = {
            let mut hosts = self.hosts.lock().unwrap_or_else(PoisonError::into_inner);
            let name = url.host_str().unwrap_or_default().to_owned();
            Arc::clone(
                hosts
                    .entry(name)
                    .or_insert_with(|| Arc::new(Limit::new(PER_HOST))),
            )
        };
        let _host = host.enter();
        let _total = self.total.as_ref().map(Limit::enter);
        let first = self.transport.fetch(request);
        let retry = match &first {
            Ok(response) => response.status >= 500,
            Err(error) => *error == TransportError::Timeout,
        };
        if !retry {
            return first;
        }
        std::thread::sleep(RETRY_AFTER);
        self.transport.fetch(request)
    }

    fn read_cache(&self, key: &str) -> Option<(Entry, Vec<u8>)> {
        let folder = self.cache.as_ref()?;
        let entry = std::fs::read(folder.join(format!("{key}.json"))).ok()?;
        let entry = serde_json::from_slice(&entry).ok()?;
        let body = std::fs::read(folder.join(format!("{key}.body"))).ok()?;
        Some((entry, body))
    }

    /// The cache is only a convenience, so problems with it are logged and ignored.
    fn write_cache(&self, key: &str, entry: &Entry, body: Option<&[u8]>) {
        let Some(folder) = &self.cache else { return };
        let write = || -> std::io::Result<()> {
            if let Some(body) = body {
                write_atomic(&folder.join(format!("{key}.body")), body)?;
            }
            write_atomic(
                &folder.join(format!("{key}.json")),
                &serde_json::to_vec(entry)?,
            )
        };
        if let Err(error) = write() {
            tracing::warn!(%error, "could not write to the cache");
        }
    }
}

fn finish(url: &Url, entry: &Entry, body: Vec<u8>, stale: bool) -> Result<Fetched, RepoError> {
    if entry.status != 200 {
        return Err(RepoError::NotFound(url.to_string()));
    }
    let url = Url::parse(&entry.url).unwrap_or_else(|_| url.clone());
    Ok(Fetched { body, url, stale })
}

/// Total size of the cache in bytes.
pub fn cache_size(folder: &Path) -> u64 {
    let Ok(files) = std::fs::read_dir(folder) else {
        return 0;
    };
    files
        .flatten()
        .filter_map(|f| f.metadata().ok())
        .map(|m| m.len())
        .sum()
}

/// Deletes the files that [`Http`] wrote and nothing else.
pub fn clear_cache(folder: &Path) -> std::io::Result<()> {
    let Ok(files) = std::fs::read_dir(folder) else {
        return Ok(());
    };
    for file in files.flatten() {
        let path = file.path();
        let ours = path
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(is_cache_key)
            && path.extension().is_some_and(|e| e == "json" || e == "body");
        if ours {
            std::fs::remove_file(path)?;
        }
    }
    Ok(())
}

/// Hash of the address without the parts that sites add to defeat caches.
fn cache_key(url: &Url) -> String {
    let mut url = url.clone();
    url.set_query(None);
    url.set_fragment(None);
    Sha256::digest(url.as_str())
        .iter()
        .fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

fn is_cache_key(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Lets a limited number of threads through at once.
struct Limit {
    free: Mutex<usize>,
    freed: Condvar,
}

impl Limit {
    fn new(count: usize) -> Self {
        Self {
            free: Mutex::new(count),
            freed: Condvar::new(),
        }
    }

    fn enter(&self) -> Permit<'_> {
        let mut free = self.free.lock().unwrap_or_else(PoisonError::into_inner);
        while *free == 0 {
            free = self
                .freed
                .wait(free)
                .unwrap_or_else(PoisonError::into_inner);
        }
        *free -= 1;
        Permit(self)
    }
}

struct Permit<'a>(&'a Limit);

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        *self.0.free.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        self.0.freed.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};

    type Answer = Box<dyn Fn(&Request, usize) -> Result<Response, TransportError> + Send + Sync>;

    struct Fake {
        calls: Arc<AtomicUsize>,
        answer: Answer,
    }

    impl Transport for Fake {
        fn fetch(&self, request: &Request) -> Result<Response, TransportError> {
            let n = self.calls.fetch_add(1, Ordering::SeqCst);
            (self.answer)(request, n)
        }
    }

    fn http(
        cache: &Path,
        answer: impl Fn(&Request, usize) -> Result<Response, TransportError> + Send + Sync + 'static,
    ) -> (Http, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let fake = Fake {
            calls: Arc::clone(&calls),
            answer: Box::new(answer),
        };
        (
            Http::with_transport(Box::new(fake), Some(cache.to_owned())),
            calls,
        )
    }

    fn ok(body: &str) -> Response {
        Response {
            status: 200,
            url: "https://a.org/x".into(),
            etag: Some("\"1\"".into()),
            last_modified: None,
            body: body.into(),
        }
    }

    fn status(status: u16) -> Response {
        Response { status, ..ok("") }
    }

    fn url() -> Url {
        Url::parse("https://a.org/x?123").unwrap()
    }

    #[test]
    fn asks_only_once_while_fresh() {
        let dir = tempfile::tempdir().unwrap();
        let (http, calls) = http(dir.path(), |_, _| Ok(ok("hi")));
        assert_eq!(http.get(&url(), DAY).unwrap().body, b"hi");
        let other_query = Url::parse("https://a.org/x?456").unwrap();
        assert_eq!(http.get(&other_query, DAY).unwrap().body, b"hi");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(cache_size(dir.path()) > 2);
    }

    #[test]
    fn asks_whether_an_old_file_changed() {
        let dir = tempfile::tempdir().unwrap();
        let (http, calls) = http(dir.path(), |request, n| match n {
            0 => Ok(ok("hi")),
            _ => {
                assert_eq!(request.etag.as_deref(), Some("\"1\""));
                Ok(status(304))
            }
        });
        http.get(&url(), DAY).unwrap();
        http.expire(&url());
        assert_eq!(
            http.get(&url(), DAY).unwrap(),
            Fetched {
                body: b"hi".to_vec(),
                url: Url::parse("https://a.org/x").unwrap(),
                stale: false
            }
        );
        http.get(&url(), DAY).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn uses_the_old_copy_when_offline() {
        let dir = tempfile::tempdir().unwrap();
        let (http, _) = http(dir.path(), |_, n| match n {
            0 => Ok(ok("hi")),
            1 => Err(TransportError::Unreachable("dns".into())),
            _ => Ok(status(503)),
        });
        http.get(&url(), DAY).unwrap();
        for _ in 0..2 {
            http.expire(&url());
            let fetched = http.get(&url(), DAY).unwrap();
            assert!(fetched.stale);
            assert_eq!(fetched.body, b"hi");
        }
    }

    #[test]
    fn respects_a_refusal() {
        let dir = tempfile::tempdir().unwrap();
        let (http, calls) = http(dir.path(), |_, n| {
            Ok(if n == 0 { ok("hi") } else { status(403) })
        });
        http.get(&url(), DAY).unwrap();
        http.expire(&url());
        assert_eq!(http.get(&url(), DAY), Err(RepoError::Forbidden));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn remembers_missing_files() {
        let dir = tempfile::tempdir().unwrap();
        let (http, calls) = http(dir.path(), |_, _| Ok(status(404)));
        for _ in 0..3 {
            assert!(matches!(
                http.get(&url(), MONTH),
                Err(RepoError::NotFound(_))
            ));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn retries_once() {
        let dir = tempfile::tempdir().unwrap();
        let (http, calls) = http(dir.path(), |_, n| match n {
            0 => Err(TransportError::Timeout),
            _ => Ok(ok("hi")),
        });
        assert!(http.get(&url(), DAY).is_ok());
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        let (http, calls) = self::http(&dir.path().join("2"), |_, _| Ok(status(500)));
        assert_eq!(http.get(&url(), DAY), Err(RepoError::Server(500)));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn keeps_to_four_requests_per_host() {
        let dir = tempfile::tempdir().unwrap();
        let running = Arc::new(AtomicUsize::new(0));
        let most = Arc::new(AtomicUsize::new(0));
        let (r, m) = (Arc::clone(&running), Arc::clone(&most));
        let (http, _) = http(dir.path(), move |_, _| {
            m.fetch_max(r.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(20));
            r.fetch_sub(1, Ordering::SeqCst);
            Ok(ok("hi"))
        });
        std::thread::scope(|scope| {
            for i in 0..12 {
                let http = &http;
                let url = Url::parse(&format!("https://a.org/{i}")).unwrap();
                scope.spawn(move || http.get(&url, DAY).unwrap());
            }
        });
        assert_eq!(most.load(Ordering::SeqCst), 4);
    }

    #[test]
    fn clears_only_its_own_files() {
        let dir = tempfile::tempdir().unwrap();
        let (http, _) = http(dir.path(), |_, _| Ok(ok("hi")));
        http.get(&url(), DAY).unwrap();
        std::fs::write(dir.path().join("notes.json"), "mine").unwrap();
        clear_cache(dir.path()).unwrap();
        let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().flatten().collect();
        assert_eq!(left.len(), 1);
        clear_cache(&dir.path().join("missing")).unwrap();
    }

    /// Serves canned answers on a local port and returns the requests it saw.
    fn serve(answers: Vec<Vec<u8>>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let thread = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for answer in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = Vec::new();
                let mut buffer = [0; 1024];
                while !request.ends_with(b"\r\n\r\n") {
                    let n = stream.read(&mut buffer).unwrap();
                    request.extend_from_slice(&buffer[..n]);
                }
                requests.push(String::from_utf8(request).unwrap());
                let _ = stream.write_all(&answer);
            }
            requests
        });
        (address, thread)
    }

    #[test]
    fn talks_real_http() {
        let (address, server) = serve(vec![
            b"HTTP/1.1 302 Found\r\nLocation: /b/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
            b"HTTP/1.1 200 OK\r\nETag: \"e\"\r\nContent-Length: 2\r\nConnection: close\r\n\r\nhi".to_vec(),
        ]);
        let response = Network::default()
            .fetch(&Request {
                url: format!("{address}/a"),
                etag: Some("\"old\"".into()),
                last_modified: None,
            })
            .unwrap();
        assert_eq!(
            (response.status, response.body.as_slice()),
            (200, b"hi".as_slice())
        );
        assert_eq!(response.url, format!("{address}/b/"));
        assert_eq!(response.etag.as_deref(), Some("\"e\""));
        let requests = server.join().unwrap();
        let first = requests[0].to_lowercase();
        assert!(first.contains(concat!(
            "user-agent: squig-effects/",
            env!("CARGO_PKG_VERSION")
        )));
        assert!(first.contains("if-none-match: \"old\""));
    }

    #[test]
    fn refuses_huge_files() {
        let length = MAX_BYTES + 10;
        let mut answer =
            format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n")
                .into_bytes();
        answer.resize(answer.len() + length as usize, b'x');
        let (address, _server) = serve(vec![answer]);
        let result = Network::default().fetch(&Request {
            url: address,
            ..Request::default()
        });
        assert_eq!(result.unwrap_err(), TransportError::TooLarge);
    }
}
