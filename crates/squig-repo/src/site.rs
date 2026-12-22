// SPDX-License-Identifier: GPL-3.0-or-later
//! The list of squig.link sites and their databases.

use crate::error::RepoError;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use url::Url;

pub const SITE_LIST: &str = "https://squig.link/squigsites.json";

/// One measurement database.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Repo {
    /// Short name made from the address. Also the name of its library folder.
    pub id: String,
    pub name: String,
    /// `IEMs`, `Headphones`, `Earbuds` or `5128`. Empty for a repo added by address.
    #[serde(default)]
    pub kind: String,
    pub url: Url,
}

impl Repo {
    /// A repo that is not on the list, from any address on its site.
    pub fn from_address(text: &str) -> Result<Self, RepoError> {
        let url = page_address(text)?;
        Ok(Self {
            id: repo_id(&url),
            name: display_name(&url),
            kind: String::new(),
            url,
        })
    }

    /// Whether an address leads to this repo.
    pub fn is_at(&self, other: &Url) -> bool {
        repo_id(&self.url) == repo_id(other)
    }
}

/// Turns what a user pastes into the address of a database page: no query, ending in a slash.
pub fn page_address(text: &str) -> Result<Url, RepoError> {
    let text = text.trim();
    let bad = || RepoError::BadAddress(text.to_owned());
    let with_scheme = if text.contains("://") {
        text.to_owned()
    } else {
        format!("https://{text}")
    };
    let mut url = Url::parse(&with_scheme).map_err(|_| bad())?;
    if !matches!(url.scheme(), "http" | "https") || !url.host_str().is_some_and(is_host) {
        return Err(bad());
    }
    url.set_query(None);
    url.set_fragment(None);
    // Credentials in an address are never needed and must not end up in a request.
    let _ = url.set_username("");
    let _ = url.set_password(None);
    let path = url.path().to_owned();
    if !path.ends_with('/') {
        let last = path.rsplit('/').next().unwrap_or_default();
        let folder = if last.contains('.') {
            &path[..path.len() - last.len()]
        } else {
            &path
        };
        url.set_path(&format!("{}/", folder.trim_end_matches('/')));
    }
    Ok(url)
}

fn is_host(host: &str) -> bool {
    host == "localhost" || host.contains('.') || host.starts_with('[')
}

/// `earphonesarchive-headphones` for `https://earphonesarchive.squig.link/headphones/`.
pub fn repo_id(url: &Url) -> String {
    let host = url
        .host_str()
        .unwrap_or_default()
        .trim_start_matches("www.");
    let mut text = format!("{host}{}", url.path()).to_lowercase();
    if let Some(rest) = text.strip_prefix("squig.link/lab/") {
        text = rest.to_owned();
    } else {
        text = text.replacen(".squig.link", "", 1);
    }
    let mut id = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            id.push(c);
        } else if !id.ends_with('-') && !id.is_empty() {
            id.push('-');
        }
    }
    let id = id.trim_end_matches('-');
    if id.is_empty() {
        "repo".to_owned()
    } else {
        id.to_owned()
    }
}

fn display_name(url: &Url) -> String {
    let host = url
        .host_str()
        .unwrap_or_default()
        .trim_start_matches("www.");
    let host = host.strip_suffix(".squig.link").unwrap_or(host);
    match url.path().trim_matches('/') {
        "" => host.to_owned(),
        path => format!("{host}/{path}"),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Site {
    username: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    url_type: String,
    #[serde(default)]
    alt_domain: String,
    #[serde(default)]
    dbs: Vec<Database>,
}

#[derive(Deserialize)]
struct Database {
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    folder: String,
}

/// Reads `squigsites.json`. Entries that make no sense are left out.
pub fn parse_site_list(json: &[u8]) -> Result<Vec<Repo>, RepoError> {
    let bad = |e: serde_json::Error| RepoError::BadSiteList(e.to_string());
    let entries: Vec<serde_json::Value> = serde_json::from_slice(json).map_err(bad)?;
    let mut ids = HashSet::new();
    let mut repos = Vec::new();
    for entry in entries {
        let Ok(site) = serde_json::from_value::<Site>(entry) else {
            continue;
        };
        let base = match site.url_type.as_str() {
            "root" => "https://squig.link".to_owned(),
            "labFolder" => format!("https://squig.link/lab/{}", site.username),
            "altDomain" => site.alt_domain.trim_end_matches('/').to_owned(),
            _ => format!("https://{}.squig.link", site.username),
        };
        for database in site.dbs {
            let folder = database.folder.trim_matches('/');
            let Ok(url) = page_address(&format!("{base}/{folder}")) else {
                continue;
            };
            let plain = repo_id(&url);
            if repos.iter().any(|r: &Repo| r.url == url) {
                continue;
            }
            let mut id = plain.clone();
            let mut number = 2;
            while !ids.insert(id.clone()) {
                id = format!("{plain}-{number}");
                number += 1;
            }
            let name = if site.name.trim().is_empty() {
                &site.username
            } else {
                &site.name
            };
            repos.push(Repo {
                id,
                name: name.trim().to_owned(),
                kind: database.kind,
                url,
            });
        }
    }
    if repos.is_empty() {
        return Err(RepoError::BadSiteList("it is empty".to_owned()));
    }
    Ok(repos)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(url: &str) -> String {
        repo_id(&Url::parse(url).unwrap())
    }

    #[test]
    fn makes_ids() {
        assert_eq!(
            id("https://earphonesarchive.squig.link/headphones/"),
            "earphonesarchive-headphones"
        );
        assert_eq!(id("https://aden.squig.link/"), "aden");
        assert_eq!(id("https://squig.link/"), "squig-link");
        assert_eq!(
            id("https://squig.link/headphones/"),
            "squig-link-headphones"
        );
        assert_eq!(id("https://squig.link/lab/hana/"), "hana");
        assert_eq!(
            id("https://graph.hangout.audio/iem/5128/"),
            "graph-hangout-audio-iem-5128"
        );
        assert_eq!(
            id("https://www.example.org/Some%20Path/"),
            "example-org-some-20path"
        );
    }

    #[test]
    fn cleans_addresses() {
        let clean = |t: &str| page_address(t).map(String::from).ok();
        assert_eq!(
            clean("aden.squig.link").unwrap(),
            "https://aden.squig.link/"
        );
        assert_eq!(
            clean("https://a.squig.link/headphones/?share=X_Y#z").unwrap(),
            "https://a.squig.link/headphones/"
        );
        assert_eq!(
            clean("https://a.org/x/index.html").unwrap(),
            "https://a.org/x/"
        );
        assert_eq!(clean("https://a.org/x").unwrap(), "https://a.org/x/");
        assert_eq!(
            clean("https://me:secret@a.org/x").unwrap(),
            "https://a.org/x/"
        );
        assert_eq!(clean("file:///etc/passwd"), None);
        assert_eq!(clean("just words"), None);
        assert_eq!(clean("word"), None);
        assert_eq!(clean(""), None);
    }

    #[test]
    fn reads_every_kind_of_site() {
        let json = r#"[
            {"username":"aden","name":"aden","urlType":"subdomain",
             "dbs":[{"type":"IEMs","folder":"/"},{"type":"Headphones","folder":"/headphones/"}]},
            {"username":"hana","name":"Hana","urlType":"labFolder","dbs":[{"type":"IEMs","folder":"/"}]},
            {"username":"super","name":"Super* Review","urlType":"root","dbs":[{"type":"IEMs","folder":"/"}]},
            {"username":"crin","name":"Crin","urlType":"altDomain","altDomain":"https://graph.example.audio",
             "dbs":[{"type":"5128","folder":"/iem/5128/"}]},
            {"username":"aden","name":"aden","urlType":"subdomain","dbs":[{"type":"IEMs","folder":"/"}]},
            {"broken": true}
        ]"#;
        let repos = parse_site_list(json.as_bytes()).unwrap();
        let urls: Vec<&str> = repos.iter().map(|r| r.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://aden.squig.link/",
                "https://aden.squig.link/headphones/",
                "https://squig.link/lab/hana/",
                "https://squig.link/",
                "https://graph.example.audio/iem/5128/",
            ]
        );
        assert_eq!(repos[1].kind, "Headphones");
        assert_eq!(repos[2].name, "Hana");
    }

    #[test]
    fn keeps_ids_apart() {
        let json = r#"[
            {"username":"a","urlType":"subdomain","dbs":[{"type":"","folder":"/b/"}]},
            {"username":"a-b","urlType":"labFolder","dbs":[{"type":"","folder":"/"}]}
        ]"#;
        let repos = parse_site_list(json.as_bytes()).unwrap();
        assert_eq!(
            (repos[0].id.as_str(), repos[1].id.as_str()),
            ("a-b", "a-b-2")
        );
    }

    #[test]
    fn rejects_other_files() {
        assert!(parse_site_list(b"<html>").is_err());
        assert!(parse_site_list(b"[]").is_err());
    }

    #[test]
    fn accepts_custom_repos() {
        let repo = Repo::from_address("graph.example.org/iems/?share=A").unwrap();
        assert_eq!(
            (repo.name.as_str(), repo.id.as_str()),
            ("graph.example.org/iems", "graph-example-org-iems")
        );
        assert!(repo.is_at(&Url::parse("http://www.graph.example.org/iems/").unwrap()));
    }
}
