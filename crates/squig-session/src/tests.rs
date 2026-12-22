// SPDX-License-Identifier: GPL-3.0-or-later
use crate::sample::{self, SampleSite};
use crate::{Event, Section, Session, Setup};
use serde_json::{Value, json};
use squig_easyfx::EasyEffects;
use squig_easyfx::fake::Fake;
use squig_library::folders::Folders;
use squig_repo::Http;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;
use tempfile::TempDir;

/// A session with sample data and a stand-in for EasyEffects.
struct Bench {
    session: Session,
    events: Receiver<Event>,
    views: BTreeMap<Section, Value>,
    fake: Option<Fake>,
    dir: TempDir,
}

impl Bench {
    fn new() -> Self {
        Self::start(tempfile::tempdir().unwrap(), true, None)
    }

    fn start(dir: TempDir, with_effects: bool, link: Option<&str>) -> Self {
        let folders = Folders::below(dir.path());
        let fake = with_effects.then(|| Fake::start(&folders));
        let program = fake.as_ref().map(|fake| fake.program("8.3.3"));
        let (sender, events) = channel();
        let setup = Setup {
            http: Http::with_transport(Box::new(SampleSite), None),
            easyeffects: Some(EasyEffects::with_program(&folders, program)),
            folders,
            link: link.map(str::to_owned),
        };
        let session = Session::new(setup, move |event| {
            let _ = sender.send(event);
        });
        let mut bench = Self {
            session,
            events,
            views: BTreeMap::new(),
            fake,
            dir,
        };
        bench.settle();
        bench
    }

    /// Stops the session and starts it again with the same files.
    fn restart(self) -> Self {
        let Self { dir, .. } = self;
        let _ = std::fs::remove_dir_all(dir.path().join("run"));
        Self::start(dir, true, None)
    }

    fn settle(&mut self) {
        while self.session.is_busy() {
            let event = self.events.recv_timeout(Duration::from_secs(10)).unwrap();
            self.session.receive(event);
        }
        for (section, text) in self.session.take_changes() {
            self.views
                .insert(section, serde_json::from_str(&text).unwrap());
        }
    }

    fn send(&mut self, action: Value) {
        self.session.handle(serde_json::from_value(action).unwrap());
        self.settle();
    }

    fn open_sample(&mut self) {
        self.send(json!({"action": "openRepo", "id": "sample"}));
    }

    fn view(&self, section: Section) -> &Value {
        &self.views[&section]
    }

    fn messages(&self) -> Vec<String> {
        let messages = self.view(Section::Status)["messages"].as_array().unwrap();
        messages
            .iter()
            .map(|m| m["text"].as_str().unwrap().to_owned())
            .collect()
    }

    fn line_names(&self) -> Vec<String> {
        let lines = self.view(Section::Graph)["lines"].as_array().unwrap();
        lines
            .iter()
            .map(|l| l["name"].as_str().unwrap().to_owned())
            .collect()
    }

    fn rows(&self) -> &Vec<Value> {
        self.view(Section::Curves)["rows"].as_array().unwrap()
    }

    fn key(&self, name: &str) -> u64 {
        let row = self.rows().iter().find(|r| r["name"] == name);
        row.unwrap_or_else(|| panic!("no {name}"))["key"]
            .as_u64()
            .unwrap()
    }

    /// Number of a model in the open repo.
    fn phone(&self, name: &str) -> usize {
        let rows = self.view(Section::Models)["rows"].as_array().unwrap();
        let row = rows.iter().find(|r| r["name"] == name).unwrap();
        row["phone"].as_u64().unwrap() as usize
    }

    fn eq(&self) -> &Value {
        self.view(Section::Equalizer)
    }

    fn library(&self) -> PathBuf {
        self.dir.path().join("data/squig-effects/library")
    }
}

#[test]
fn opens_a_share_link() {
    let bench = Bench::start(tempfile::tempdir().unwrap(), true, Some(sample::LINK));
    assert_eq!(bench.view(Section::Repo)["name"], "Sample Lab");
    assert_eq!(
        bench.line_names(),
        [
            "Studio",
            "Aurora One (Leather Pads) (L)",
            "Aurora One (Leather Pads) (R)"
        ]
    );
    assert!(bench.messages().is_empty(), "{:?}", bench.messages());
    let settings =
        squig_library::Settings::load(&bench.dir.path().join("config/squig-effects/settings.toml"));
    assert_eq!(settings.0.last_repo, "https://sample.squig.link/");
}

#[test]
fn shows_what_a_site_shows_first() {
    let mut bench = Bench::new();
    assert_eq!(bench.view(Section::Repo)["name"], Value::Null);
    bench.open_sample();
    assert_eq!(bench.rows().len(), 2);
    // The next start opens the same repo.
    let bench = bench.restart();
    assert_eq!(bench.view(Section::Repo)["name"], "Sample Lab");
}

#[test]
fn shows_one_model_or_several() {
    let mut bench = Bench::new();
    bench.open_sample();
    let (tide, moss) = (bench.phone("Tide"), bench.phone("Moss"));
    bench.send(json!({"action": "show", "phone": tide}));
    assert_eq!(
        bench.line_names(),
        ["Studio", "Cobalt Audio Tide (L)", "Cobalt Audio Tide (R)"]
    );
    bench.send(json!({"action": "show", "phone": moss, "add": true}));
    assert_eq!(
        bench.line_names(),
        ["Studio", "Cobalt Audio Tide", "Hinterland Moss"]
    );
    assert_eq!(bench.view(Section::Curves)["shown"], json!([tide, moss]));
    // Adding it again takes it away.
    bench.send(json!({"action": "show", "phone": moss, "add": true}));
    assert_eq!(bench.line_names().len(), 3);
    // A pinned curve stays.
    let key = bench.key("Cobalt Audio Tide");
    bench.send(json!({"action": "pin", "key": key}));
    bench.send(json!({"action": "show", "phone": moss}));
    assert_eq!(
        bench.line_names(),
        ["Studio", "Cobalt Audio Tide", "Hinterland Moss"]
    );
}

#[test]
fn a_missing_side_is_no_error() {
    let mut bench = Bench::new();
    bench.open_sample();
    let mini = bench.phone("Mini");
    bench.send(json!({"action": "show", "phone": mini}));
    assert_eq!(bench.line_names(), ["Studio", "Aurora Mini (L)"]);
    assert_eq!(bench.rows()[0]["sides"], false);
}

#[test]
fn changes_curves() {
    let mut bench = Bench::new();
    bench.open_sample();
    let name = "Aurora One (Leather Pads)";
    let key = bench.key(name);
    let color = bench.rows()[0]["color"].clone();
    bench.send(json!({"action": "side", "key": key, "side": "right"}));
    assert_eq!(bench.line_names()[1], format!("{name} (R)"));
    bench.send(json!({"action": "recolor", "key": key}));
    assert_ne!(bench.rows()[0]["color"], color);
    bench.send(json!({"action": "variant", "key": key, "variant": 1}));
    assert_eq!(bench.rows()[0]["name"], "Aurora One (Velour Pads)");
    assert_eq!(bench.rows()[0]["loading"], false);
    bench.send(json!({"action": "hide", "key": key}));
    assert_eq!(bench.line_names(), ["Studio"]);
    bench.send(json!({"action": "hide", "key": key}));

    // The baseline becomes a straight line in the middle.
    let target = bench.key("Studio");
    bench.send(json!({"action": "area", "left": 0, "top": 0, "width": 600, "height": 300}));
    bench.send(json!({"action": "baseline", "key": target}));
    let points = bench.session.line(0);
    assert!(points.windows(2).all(|p| (p[0].1 - p[1].1).abs() < 1e-9));
    assert_eq!(bench.view(Section::Graph)["baseline"], "Studio");
    bench.send(json!({"action": "remove", "key": target}));
    assert_eq!(bench.view(Section::Graph)["baseline"], Value::Null);
}

#[test]
fn finds_models_and_repos() {
    let mut bench = Bench::new();
    bench.open_sample();
    let all = bench.view(Section::Models)["rows"]
        .as_array()
        .unwrap()
        .len();
    assert_eq!(all, 9 + 28);
    bench.send(json!({"action": "search", "text": "moss"}));
    let rows = bench.view(Section::Models)["rows"].clone();
    assert_eq!(rows[0]["name"], "Hinterland Moss");
    assert_eq!(rows.as_array().unwrap().len(), 2);

    bench.send(json!({"action": "filterRepos", "text": "", "kind": "IEMs"}));
    assert_eq!(
        bench.view(Section::Repos)["rows"].as_array().unwrap().len(),
        3
    );
    bench.send(json!({"action": "favourite", "id": "quietroom"}));
    assert_eq!(bench.view(Section::Repos)["rows"][0]["id"], "quietroom");
    bench.send(json!({"action": "addRepo", "address": "https://sample.squig.link/?share=X"}));
    assert_eq!(bench.view(Section::Repos)["custom"], json!([]));
    bench.send(json!({"action": "addRepo", "address": "my.example.org/graphs"}));
    assert_eq!(
        bench.view(Section::Repos)["custom"][0]["name"],
        "my.example.org/graphs"
    );
}

#[test]
fn explains_repos_that_do_not_open() {
    let mut bench = Bench::new();
    bench.send(json!({"action": "openRepo", "id": "closed"}));
    let error = &bench.view(Section::Repo)["error"]["text"];
    assert_eq!(error, crate::text::REPO_FORBIDDEN);
    bench.send(json!({"action": "openRepo", "id": "quietroom"}));
    let error = &bench.view(Section::Repo)["error"]["text"];
    assert_eq!(error, crate::text::REPO_OFFLINE);
    bench.open_sample();
    assert_eq!(bench.view(Section::Repo)["error"], Value::Null);
}

#[test]
fn edits_saves_and_reopens_an_eq() {
    let mut bench = Bench::new();
    bench.open_sample();
    bench.send(json!({"action": "page", "page": "equalizer"}));
    assert_eq!(bench.eq()["model"], "Aurora One");
    assert_eq!(bench.eq()["target"], "Studio");
    assert_eq!(bench.eq()["dirty"], false);
    assert_eq!(bench.line_names().len(), 3);
    bench.send(json!({"action": "changeBand", "band": 0, "gain": 5.0}));
    bench.send(json!({"action": "changeBand", "band": 1, "type": "LSQ", "freq": 105.4, "q": 0.7}));
    assert_eq!(bench.eq()["dirty"], true);
    assert!(bench.eq()["preamp"]["db"].as_f64().unwrap() <= -5.0);
    bench.send(json!({"action": "renameEq", "name": "Warm/1"}));
    bench.send(json!({"action": "saveEq"}));
    assert_eq!(bench.messages(), [crate::text::EQ_SAVED]);
    let file = bench
        .library()
        .join("sample/Aurora One/Warm_1.squigeq.json");
    assert!(file.exists());
    assert!(file.with_file_name("Warm_1.txt").exists());

    let mut bench = bench.restart();
    bench.send(json!({"action": "page", "page": "equalizer"}));
    assert_eq!(bench.eq()["name"], "Warm/1");
    assert_eq!(bench.eq()["bands"][1]["freq"], 105.0);
    assert_eq!(bench.eq()["dirty"], false);
    assert_eq!(bench.eq()["eqs"][0]["open"], true);
}

#[test]
fn asks_before_losing_changes() {
    let mut bench = Bench::new();
    bench.open_sample();
    bench.send(json!({"action": "page", "page": "equalizer"}));
    bench.send(json!({"action": "changeBand", "band": 0, "gain": 5.0}));
    bench.send(json!({"action": "newEq"}));
    assert_eq!(bench.view(Section::Status)["unsaved"], true);
    bench.send(json!({"action": "unsaved", "answer": "cancel"}));
    assert_eq!(bench.eq()["bands"][0]["gain"], 5.0);
    bench.send(json!({"action": "newEq"}));
    bench.send(json!({"action": "unsaved", "answer": "save"}));
    assert_eq!(bench.eq()["bands"][0]["gain"], 0.0);
    assert_eq!(bench.eq()["eqs"][0]["name"], "My EQ");
    assert_eq!(bench.eq()["name"], "My EQ (2)");

    bench.send(json!({"action": "changeBand", "band": 0, "gain": 5.0}));
    bench.send(json!({"action": "quit"}));
    assert_eq!(bench.view(Section::Status)["quit"], false);
    bench.send(json!({"action": "unsaved", "answer": "discard"}));
    assert_eq!(bench.view(Section::Status)["quit"], true);
}

#[test]
fn a_taken_name_is_refused() {
    let mut bench = Bench::new();
    bench.open_sample();
    bench.send(json!({"action": "page", "page": "equalizer"}));
    bench.send(json!({"action": "saveEq"}));
    bench.send(json!({"action": "newEq"}));
    bench.send(json!({"action": "renameEq", "name": "My EQ"}));
    bench.send(json!({"action": "saveEq"}));
    assert!(
        bench
            .messages()
            .contains(&crate::text::EQ_NAME_IN_USE.to_owned())
    );
    assert_eq!(bench.eq()["dirty"], true);
}

#[test]
fn the_eq_stays_when_browse_moves_on() {
    let mut bench = Bench::new();
    bench.open_sample();
    bench.send(json!({"action": "page", "page": "equalizer"}));
    bench.send(json!({"action": "changeBand", "band": 4, "gain": -5.0}));
    bench.send(json!({"action": "page", "page": "browse"}));
    // The equalized curve can be compared with the original.
    assert_eq!(bench.line_names()[3], "Aurora One (Leather Pads) (My EQ)");
    let fern = bench.phone("Fern");
    bench.send(json!({"action": "show", "phone": fern}));
    assert_eq!(bench.line_names().len(), 3);
    bench.send(json!({"action": "page", "page": "equalizer"}));
    assert_eq!(bench.eq()["model"], "Aurora One");
    assert_eq!(bench.eq()["dirty"], true);
    let key = bench.key("Hinterland Fern");
    bench.send(json!({"action": "equalize", "key": key}));
    bench.send(json!({"action": "unsaved", "answer": "discard"}));
    assert_eq!(bench.eq()["model"], "Hinterland Fern");
}

#[test]
fn applies_and_undoes() {
    let mut bench = Bench::new();
    bench.fake.as_ref().unwrap().load(
        "Mine",
        &json!({"output": {"blocklist": [], "plugins_order": ["bass_enhancer#0"], "bass_enhancer#0": {"amount": 3.0}}}),
    );
    bench.open_sample();
    bench.send(json!({"action": "page", "page": "equalizer"}));
    bench.send(json!({"action": "changeBand", "band": 5, "gain": 4.0}));
    bench.send(json!({"action": "prepareApply"}));
    assert_eq!(
        bench.view(Section::Apply)["name"],
        "Squig - Aurora One - My EQ"
    );
    bench.send(json!({"action": "apply", "name": "Squig - Aurora One - My EQ"}));
    assert_eq!(bench.view(Section::Apply), &Value::Null);
    assert!(
        bench.messages().contains(&crate::text::APPLIED.to_owned()),
        "{:?}",
        bench.view(Section::Status)
    );
    assert_eq!(
        bench.view(Section::Status)["effects"]["preset"],
        "Squig - Aurora One - My EQ"
    );
    assert_eq!(
        bench.view(Section::Preferences)["backups"][0]["preset"],
        "Mine"
    );

    let message = bench.view(Section::Status)["messages"][0]["id"].clone();
    bench.send(json!({"action": "messageButton", "id": message}));
    assert_eq!(bench.view(Section::Status)["effects"]["preset"], "Mine");
    assert!(bench.messages().contains(&crate::text::RESTORED.to_owned()));
    bench.send(json!({"action": "clearBackups"}));
    assert_eq!(bench.view(Section::Preferences)["backups"], json!([]));
    assert_eq!(bench.messages(), [crate::text::BACKUPS_CLEARED]);
}

#[test]
fn says_what_is_wrong_with_easyeffects() {
    let mut bench = Bench::start(tempfile::tempdir().unwrap(), false, None);
    assert_eq!(bench.view(Section::Status)["effects"]["state"], "missing");
    bench.open_sample();
    bench.send(json!({"action": "page", "page": "equalizer"}));
    bench.send(json!({"action": "prepareApply"}));
    bench.send(json!({"action": "apply", "name": "X"}));
    let message = bench.view(Section::Status)["messages"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert_eq!(message["text"], crate::text::APPLY_FAILED);
    assert_eq!(message["detail"]["text"], crate::text::FX_NOT_INSTALLED);
}

#[test]
fn turns_effects_off_and_on() {
    let mut bench = Bench::new();
    assert_eq!(bench.view(Section::Status)["effects"]["bypassed"], false);
    bench.send(json!({"action": "toggleEffects"}));
    assert_eq!(bench.view(Section::Status)["effects"]["bypassed"], true);
    assert!(bench.fake.as_ref().unwrap().lock().bypassed);
}

#[test]
fn moves_the_library() {
    let mut bench = Bench::new();
    bench.open_sample();
    bench.send(json!({"action": "page", "page": "equalizer"}));
    bench.send(json!({"action": "saveEq"}));
    let new = bench.dir.path().join("elsewhere");
    bench.send(json!({"action": "libraryFolder", "folder": new, "move": true}));
    assert!(new.join("sample/Aurora One/My EQ.squigeq.json").exists());
    assert!(!bench.library().join("sample").exists());
    // The open EQ is saved in the new place.
    bench.send(json!({"action": "changeBand", "band": 0, "gain": 1.0}));
    bench.send(json!({"action": "saveEq"}));
    assert_eq!(bench.eq()["dirty"], false);
    assert_eq!(bench.eq()["eqs"].as_array().unwrap().len(), 1);
    assert!(!bench.library().exists() || !bench.library().join("sample").exists());

    let taken = bench.dir.path().join("data/easyeffects");
    bench.send(json!({"action": "libraryFolder", "folder": taken, "move": true}));
    assert!(
        bench
            .messages()
            .contains(&crate::text::LIBRARY_RESERVED.to_owned())
    );
    assert_eq!(bench.view(Section::Preferences)["library"], json!(new));
}

#[test]
fn normalisation_scale_and_zoom() {
    let mut bench = Bench::new();
    bench.open_sample();
    bench.send(json!({"action": "area", "left": 0, "top": 0, "width": 600, "height": 300}));
    let before = bench.session.line(0).to_vec();
    bench.send(json!({"action": "normalization", "mode": "hz", "value": 1000}));
    assert_ne!(bench.session.line(0), before);
    bench.send(json!({"action": "normalization", "mode": "repo"}));
    assert_eq!(bench.session.line(0), before);
    bench.send(json!({"action": "scale", "scale": "20"}));
    assert_eq!(bench.view(Section::Graph)["ownScale"], true);
    bench.send(json!({"action": "zoom", "zoom": "bass"}));
    assert!(bench.session.line(0).len() < before.len());
    let readout: Value = serde_json::from_str(&bench.session.readout(300.0, 100.0)).unwrap();
    assert_eq!(readout["levels"].as_array().unwrap().len(), 3);
}

#[test]
fn a_broken_settings_file_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("config/squig-effects");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("settings.toml"), "graph = 3").unwrap();
    let bench = Bench::start(dir, true, None);
    assert_eq!(bench.messages(), [crate::text::SETTINGS_BROKEN]);
    assert!(folder.join("settings.toml.broken").exists());
}
