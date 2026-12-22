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
        Self::with(dir, fake, link)
    }

    fn with(dir: TempDir, fake: Option<Fake>, link: Option<&str>) -> Self {
        let folders = Folders::below(dir.path());
        let program = fake.as_ref().map(|fake| fake.program("8.3.3"));
        let (sender, events) = channel();
        let setup = Setup {
            http: Http::with_transport(Box::new(SampleSite), None),
            easyeffects: Some(EasyEffects::with_program(&folders, program)),
            folders,
            link: link.map(str::to_owned),
            trash: |path| std::fs::remove_file(path),
            speaker: squig_audio::pretend,
            render: |svg, path| std::fs::write(path, format!("PNG {}", svg.len())),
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

    /// Ends the session without any goodbye. EasyEffects goes on.
    fn crash(self) -> Self {
        let Self { dir, fake, .. } = self;
        Self::with(dir, fake, None)
    }

    /// Opens the first model in the equalizer.
    fn open_equalizer(&mut self) {
        self.open_sample();
        self.send(json!({"action": "page", "page": "equalizer"}));
    }

    fn effects(&self) -> std::sync::MutexGuard<'_, squig_easyfx::fake::Inner> {
        self.fake.as_ref().unwrap().lock()
    }

    /// A setting that EasyEffects has.
    fn heard(&self, address: &str) -> f64 {
        self.effects().get(address).trim().parse().unwrap()
    }

    fn band(&self, index: usize) -> squig_core::Band {
        serde_json::from_value(self.eq()["bands"][index].clone()).unwrap()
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
    assert_eq!(bench.view(Section::Repo)["refused"], true);
    bench.send(json!({"action": "openRepo", "id": "quietroom"}));
    let error = &bench.view(Section::Repo)["error"]["text"];
    assert_eq!(error, crate::text::REPO_OFFLINE);
    assert_eq!(bench.view(Section::Repo)["refused"], false);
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

    // Without PipeWire's tools there is another message before this one.
    let shown = bench.messages();
    let index = shown.iter().position(|m| m == crate::text::APPLIED);
    let message = bench.view(Section::Status)["messages"][index.unwrap()]["id"].clone();
    bench.send(json!({"action": "messageButton", "id": message}));
    assert_eq!(bench.view(Section::Status)["effects"]["preset"], "Mine");
    assert!(bench.messages().contains(&crate::text::RESTORED.to_owned()));
    bench.send(json!({"action": "clearBackups"}));
    assert_eq!(bench.view(Section::Preferences)["backups"], json!([]));
    let shown = bench.messages();
    assert_eq!(shown.last().unwrap(), crate::text::BACKUPS_CLEARED);
    assert!(!shown.contains(&crate::text::RESTORED.to_owned()));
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

const MINE: &str = r#"{"output": {"blocklist": [], "plugins_order": ["bass_enhancer#0"], "bass_enhancer#0": {"amount": 3.0}}}"#;

fn bench_with_effects() -> Bench {
    let mut bench = Bench::new();
    let mine = serde_json::from_str(MINE).unwrap();
    bench.fake.as_ref().unwrap().load("Mine", &mine);
    bench.effects().set("bass_enhancer:0:amount", "3");
    bench.open_equalizer();
    bench
}

#[test]
fn points_follow_the_pointer() {
    let mut bench = Bench::new();
    bench.open_equalizer();
    bench.send(json!({"action": "area", "left": 0, "top": 0, "width": 1000, "height": 400}));
    let place = |bench: &Bench, band: usize| {
        let point = &bench.view(Section::Graph)["points"][band];
        (point["x"].as_f64().unwrap(), point["y"].as_f64().unwrap())
    };
    bench.send(json!({"action": "changeBand", "band": 5, "gain": 3.0}));
    let to =
        |x: f64, y: f64| json!({"action": "dragBand", "band": 2, "x": x, "y": y, "gesture": 9});
    for (kind, q) in [("PK", 1.4), ("PK", 12.0), ("LSQ", 0.7), ("HSQ", 0.7)] {
        bench.send(json!({"action": "changeBand", "band": 2, "type": kind, "q": q}));
        for (x, y) in [(300.0, 150.0), (420.0, 230.0), (610.0, 120.0)] {
            bench.send(to(x, y));
            let (at_x, at_y) = place(&bench, 2);
            assert!((at_x - x).abs() < 2.0, "{kind} {q}: {at_x} {x}");
            // A tenth of a dB is one pixel. Narrow bands jump a bit from one point of the grid to the next.
            assert!((at_y - y).abs() < 4.0, "{kind} {q}: {at_y} {y}");
        }
    }
    assert_eq!(bench.eq()["selected"], 2);
    // The baseline changes what the graph shows, but not how points move.
    let key = bench.key("Aurora One (Leather Pads)");
    bench.send(json!({"action": "baseline", "key": key}));
    bench.send(to(500.0, 180.0));
    assert!((place(&bench, 2).1 - 180.0).abs() < 4.0);

    let count = bench.eq()["bands"].as_array().unwrap().len();
    bench.send(json!({"action": "addPoint", "x": 700, "y": 150}));
    let (x, y) = place(&bench, count);
    assert!(
        (x - 700.0).abs() < 2.0 && (y - 150.0).abs() < 4.0,
        "{x} {y}"
    );
    assert_eq!(bench.eq()["selected"], count);
}

#[test]
fn keys_and_wheel_change_a_band() {
    let mut bench = Bench::new();
    bench.open_equalizer();
    bench.send(json!({"action": "nudge", "knob": "gain", "steps": 1}));
    assert_eq!(bench.eq()["dirty"], false);
    bench.send(json!({"action": "selectBand", "band": 0}));
    bench.send(json!({"action": "nudge", "knob": "gain", "steps": 3}));
    bench.send(json!({"action": "nudge", "knob": "gain", "steps": -1, "fine": true}));
    assert_eq!(bench.band(0).gain, 1.4);
    bench.send(json!({"action": "nudge", "knob": "freq", "steps": 24}));
    assert_eq!(bench.band(0).freq, 64.0);
    bench.send(json!({"action": "nudge", "knob": "freq", "steps": -1, "fine": true}));
    assert_eq!(bench.band(0).freq, 63.5);
    bench.send(json!({"action": "nudge", "band": 3, "knob": "q", "steps": 8}));
    assert_eq!(bench.band(3).q, 2.82);
}

#[test]
fn previews_every_change_and_goes_back() {
    let mut bench = bench_with_effects();
    bench.send(json!({"action": "changeBand", "band": 5, "gain": 4.0}));
    bench.send(json!({"action": "preview", "on": true}));
    assert_eq!(bench.view(Section::Status)["previewing"], true);
    assert_eq!(bench.heard("equalizer:0:left:band0Gain"), 4.0);
    for gain in 0..50 {
        let change = json!({"action": "changeBand", "band": 5, "gain": -0.1 * f64::from(gain)});
        // Without waiting for the last one.
        bench
            .session
            .handle(serde_json::from_value(change).unwrap());
    }
    bench.settle();
    assert_eq!(bench.heard("equalizer:0:right:band0Gain"), -4.9);
    bench.send(json!({"action": "flat"}));
    assert_eq!(bench.heard("equalizer:0:right:band0Type"), 0.0);

    bench.send(json!({"action": "quit"}));
    assert_eq!(bench.view(Section::Status)["quit"], true);
    assert_eq!(bench.view(Section::Status)["previewing"], false);
    assert_eq!(bench.effects().preset, "Mine");
    assert_eq!(bench.heard("bass_enhancer:0:amount"), 3.0);
}

#[test]
fn applying_ends_the_preview() {
    let mut bench = bench_with_effects();
    bench.send(json!({"action": "changeBand", "band": 5, "gain": 4.0}));
    bench.send(json!({"action": "preview", "on": true}));
    bench.send(json!({"action": "prepareApply"}));
    bench.send(json!({"action": "apply", "name": "New"}));
    assert_eq!(bench.view(Section::Status)["previewing"], false);
    assert_eq!(bench.effects().preset, "New");
    let backups = bench.view(Section::Preferences)["backups"].clone();
    assert_eq!(backups[0]["preset"], "Mine", "{backups}");
}

#[test]
fn another_preset_ends_the_preview() {
    let mut bench = bench_with_effects();
    bench.send(json!({"action": "preview", "on": true}));
    let other = serde_json::from_str(MINE).unwrap();
    bench.fake.as_ref().unwrap().load("Other", &other);
    bench.send(json!({"action": "changeBand", "band": 5, "gain": 4.0}));
    assert_eq!(bench.view(Section::Status)["previewing"], false);
    assert_eq!(bench.messages(), [crate::text::PREVIEW_LEFT]);
    assert_eq!(bench.effects().preset, "Other");
    assert_eq!(bench.view(Section::Status)["interrupted"], Value::Null);

    // The regular look at EasyEffects notices it, too.
    let mut bench = bench_with_effects();
    bench.send(json!({"action": "preview", "on": true}));
    bench
        .fake
        .as_ref()
        .unwrap()
        .load("Other", &serde_json::from_str(MINE).unwrap());
    bench.send(json!({"action": "poll"}));
    assert_eq!(bench.messages(), [crate::text::PREVIEW_LEFT]);
}

#[test]
fn offers_to_restore_after_a_crash() {
    let mut bench = bench_with_effects();
    bench.send(json!({"action": "preview", "on": true}));
    let mut bench = bench.crash();
    assert_eq!(bench.view(Section::Status)["interrupted"]["preset"], "Mine");
    bench.send(json!({"action": "interruptedPreview", "restore": true}));
    assert_eq!(bench.effects().preset, "Mine");
    assert_eq!(bench.messages(), [crate::text::RESTORED]);
    let bench = bench.crash();
    assert_eq!(bench.view(Section::Status)["interrupted"], Value::Null);
}

#[test]
fn keeps_a_preview_if_the_user_wants_it() {
    let mut bench = bench_with_effects();
    bench.send(json!({"action": "changeBand", "band": 5, "gain": 4.0}));
    bench.send(json!({"action": "preview", "on": true}));
    let mut bench = bench.crash();
    bench.send(json!({"action": "interruptedPreview", "restore": false}));
    assert_eq!(bench.heard("equalizer:0:left:band0Gain"), 4.0);
    let bench = bench.crash();
    assert_eq!(bench.view(Section::Status)["interrupted"], Value::Null);
}

#[test]
fn easyeffects_may_stop_during_a_preview() {
    let mut bench = bench_with_effects();
    bench.send(json!({"action": "preview", "on": true}));
    bench.effects().quit_after = Some(0);
    bench.send(json!({"action": "changeBand", "band": 5, "gain": 4.0}));
    let status = bench.view(Section::Status);
    assert_eq!(status["previewing"], false);
    assert_eq!(status["interrupted"]["preset"], "Mine");
    assert_eq!(bench.messages(), [crate::text::PREVIEW_STOPPED]);
}

#[test]
fn searches_for_an_eq() {
    let mut bench = Bench::new();
    bench.open_equalizer();
    assert_eq!(bench.eq()["canSearch"], true);
    let distance = |bench: &Bench| {
        let lines = &bench.session.graph.lines;
        let (target, eq) = (lines[0].curve.levels(), lines[2].curve.levels());
        target
            .iter()
            .zip(eq)
            .map(|(a, b)| (a - b).abs())
            .sum::<f64>()
            / target.len() as f64
    };
    let before = distance(&bench);
    let limits = json!({"bands": 5, "freq": [20, 10000], "q": [0.5, 2], "gain": [-12, 12]});
    bench.send(json!({"action": "autoEq", "limits": limits}));
    assert!(
        distance(&bench) < before / 2.0,
        "{before} {}",
        distance(&bench)
    );
    assert_eq!(bench.eq()["bands"].as_array().unwrap().len(), 5);
    bench.send(json!({"action": "undo"}));
    assert_eq!(bench.eq()["bands"].as_array().unwrap().len(), 10);

    // A stopped search changes nothing.
    let limits = json!({"bands": 20, "freq": [20, 20000], "q": [0.1, 5], "gain": [-20, 20]});
    let search = json!({"action": "autoEq", "limits": limits});
    bench
        .session
        .handle(serde_json::from_value(search).unwrap());
    bench.send(json!({"action": "cancelAutoEq"}));
    assert_eq!(bench.eq()["searching"], false);
    assert_eq!(bench.eq()["bands"].as_array().unwrap().len(), 10);

    bench.send(json!({"action": "equalizerTarget", "name": ""}));
    assert_eq!(bench.eq()["canSearch"], false);
}

#[test]
fn exchanges_eqs_with_other_programs() {
    let mut bench = Bench::new();
    bench.open_equalizer();
    let file = bench.dir.path().join("an eq.txt");
    let text =
        "Preamp: -3 dB\nFilter 1: ON PK Fc 105 Hz Gain 3.0 dB Q 0.70\nFilter 2: ON NO Fc 50 Hz\n";
    std::fs::write(&file, text).unwrap();
    let address = url::Url::from_file_path(&file).unwrap();
    bench.send(json!({"action": "importEq", "file": address}));
    let message = bench.view(Section::Status)["messages"][0].clone();
    assert_eq!(message["text"], crate::text::IMPORTED);
    assert_eq!(message["detail"]["args"][0], "1");
    assert_eq!(bench.eq()["bands"].as_array().unwrap().len(), 1);
    assert_eq!(bench.band(0).freq, 105.0);

    bench.send(json!({"action": "exportEq", "file": file, "format": "apo"}));
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("Filter 1: ON PK Fc 105 Hz Gain 3.0 dB Q 0.70"),
        "{text}"
    );
    bench.send(json!({"action": "exportEq", "file": file, "format": "graphic"}));
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.starts_with("GraphicEQ: 20 "), "{text}");
    bench.send(json!({"action": "importEq", "file": file}));
    assert!(
        bench
            .messages()
            .contains(&crate::text::IMPORT_NOTHING.to_owned())
    );
    assert_eq!(bench.eq()["bands"].as_array().unwrap().len(), 1);
}

#[test]
fn looks_after_the_library() {
    let mut bench = bench_with_effects();
    bench.send(json!({"action": "changeBand", "band": 5, "gain": 4.0}));
    bench.send(json!({"action": "saveEq"}));
    let fern = bench.phone("Fern");
    bench.send(json!({"action": "show", "phone": fern}));
    let key = bench.key("Hinterland Fern");
    bench.send(json!({"action": "equalize", "key": key}));
    bench.send(json!({"action": "renameEq", "name": "Second"}));
    bench.send(json!({"action": "saveEq"}));
    bench.send(json!({"action": "page", "page": "library"}));
    let library = bench.view(Section::Library).clone();
    assert_eq!(library["count"], 2, "{library}");
    assert_eq!(library["repos"][0]["models"][0]["name"], "Aurora One");
    let folder = &library["repos"][0]["models"][0]["path"];
    bench.send(json!({"action": "libraryModel", "folder": folder}));
    let eq = bench.view(Section::Library)["eqs"][0].clone();
    assert_eq!(
        bench.view(Section::Library)["eqs"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!((&eq["name"], &eq["bands"]), (&json!("My EQ"), &json!(1)));
    let path = &eq["path"];

    // From the library straight to EasyEffects.
    bench.send(json!({"action": "applySaved", "path": path}));
    bench.send(json!({"action": "apply", "name": "Direct"}));
    assert_eq!(bench.heard("equalizer:0:left:band0Gain"), 4.0);

    bench.send(json!({"action": "openSaved", "path": path}));
    assert_eq!(bench.eq()["model"], "Aurora One");
    assert_eq!(bench.eq()["path"], *path);
    assert_eq!(bench.view(Section::Status)["page"], "equalizer");

    bench.send(json!({"action": "renameSaved", "path": path, "name": "Third"}));
    assert_eq!(bench.eq()["name"], "Third");
    assert_eq!(bench.eq()["dirty"], false);
    let path = bench.eq()["path"].clone();
    bench.send(json!({"action": "duplicateSaved", "path": path}));
    assert_eq!(
        bench.view(Section::Library)["eqs"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    bench.send(json!({"action": "deleteSaved", "path": path}));
    assert_eq!(bench.view(Section::Library)["count"], 2);
    assert_eq!(bench.eq()["path"], Value::Null);
    assert!(
        bench
            .messages()
            .contains(&crate::text::EQ_DELETED.to_owned())
    );
}

#[test]
fn opens_a_saved_eq_of_another_repo() {
    let mut bench = Bench::new();
    bench.open_equalizer();
    bench.send(json!({"action": "changeBand", "band": 5, "gain": 4.0}));
    bench.send(json!({"action": "saveEq"}));
    let path = bench.eq()["path"].clone();
    let file = PathBuf::from(path.as_str().unwrap());

    // The repo is not open yet.
    let mut bench = bench.restart();
    bench.send(json!({"action": "openRepo", "id": "earlobe"}));
    bench.send(json!({"action": "openSaved", "path": path}));
    assert_eq!(bench.eq()["repo"], "Sample Lab");
    assert_eq!(bench.eq()["error"], Value::Null);
    assert_eq!(bench.line_names().len(), 3);

    // A repo that is gone does not make the EQ useless.
    let text = std::fs::read_to_string(&file).unwrap();
    let text = text
        .replace("sample.squig.link", "quietroom.squig.link")
        .replace("\"sample\"", "\"quietroom\"");
    std::fs::write(&file, text).unwrap();
    let mut bench = bench.restart();
    bench.send(json!({"action": "openSaved", "path": path}));
    assert_eq!(bench.eq()["model"], "Aurora One");
    assert_eq!(bench.eq()["error"]["text"], crate::text::REPO_OFFLINE);
    assert_eq!(bench.band(5).gain, 4.0);
}

#[test]
fn adjusts_targets_as_the_site_does() {
    let mut bench = Bench::new();
    bench.open_sample();
    let hint = &bench.view(Section::Targets)["adjustable"];
    assert_eq!(hint, &json!(["Diffuse Field", "Living Room"]));
    bench.send(json!({"action": "toggleTarget", "name": "Diffuse Field"}));

    // The site's own values apply from the start, and the target without them is the baseline.
    let name = "Diffuse Field (Tilt: -0.8 dB/oct, Bass: 4 dB)";
    assert_eq!(bench.line_names()[1], name);
    assert_eq!(bench.view(Section::Graph)["baseline"], "Diffuse Field");
    let level = |bench: &Bench, freq: f64| {
        let line = &bench.session.graph.lines[1];
        line.curve.levels()[squig_core::grid::nearest_index(freq)]
    };
    let slope = level(&bench, 5000.0) - level(&bench, 10000.0);
    assert!((slope - 0.8).abs() < 0.01, "{slope}");

    let adjust = bench.view(Section::Targets)["adjust"].clone();
    let key = adjust["key"].clone();
    assert_eq!(adjust["controls"][0]["value"], -0.8);
    assert_eq!(adjust["baseline"], true);
    bench.send(json!({"action": "adjust", "key": key, "id": "tilt", "value": -2.0}));
    let slope = level(&bench, 5000.0) - level(&bench, 10000.0);
    assert!((slope - 2.0).abs() < 0.01, "{slope}");

    // A link brings the values back. Other targets of the site use the same ones.
    let link = bench.view(Section::Curves)["link"].clone();
    let link = link.as_str().unwrap().to_owned();
    assert!(link.ends_with("Custom_Tilt&bass=4&tilt=-2&treble=0&ear=0"));
    bench.send(json!({"action": "toggleTarget", "name": "Living Room"}));
    let name = "Living Room (Tilt: -2 dB/oct, Bass: 4 dB)";
    assert_eq!(bench.line_names()[2], name);
    bench.send(json!({"action": "adjustPreset", "key": key}));
    assert_eq!(bench.line_names()[1], "Diffuse Field");
    assert_eq!(
        bench.view(Section::Targets)["adjust"]["key"],
        key,
        "the target that was changed stays selected"
    );
    bench.send(json!({"action": "openLink", "link": link}));
    let name = "Diffuse Field (Tilt: -2 dB/oct, Bass: 4 dB)";
    assert_eq!(bench.line_names()[1], name);
    assert_eq!(bench.line_names().len(), 4);

    // Without the target there is no baseline any more.
    bench.send(json!({"action": "toggleTarget", "name": "Diffuse Field"}));
    assert_eq!(bench.view(Section::Graph)["baseline"], Value::Null);
    assert_eq!(bench.view(Section::Targets)["adjust"], Value::Null);
}

#[test]
fn equalizes_to_an_adjusted_target() {
    let mut bench = Bench::new();
    bench.open_equalizer();
    bench.send(json!({"action": "equalizerTarget", "name": "Diffuse Field"}));
    let label = |bench: &Bench| bench.line_names()[0].clone();
    assert_eq!(
        label(&bench),
        "Diffuse Field (Tilt: -0.8 dB/oct, Bass: 4 dB)"
    );
    // A change on Browse arrives here too.
    bench.send(json!({"action": "toggleTarget", "name": "Diffuse Field"}));
    let key = bench.view(Section::Targets)["adjust"]["key"].clone();
    bench.send(json!({"action": "adjustPreset", "key": key, "name": "Harman 2025 MoA C2 Filters"}));
    let harman = "Diffuse Field (Bass: 2 dB, Ear: -0.1 dB, Treble: 0.1 dB)";
    assert_eq!(label(&bench), harman);
    bench.send(json!({"action": "changeBand", "band": 5, "gain": 4.0}));
    bench.send(json!({"action": "saveEq"}));
    let path = bench.eq()["path"].clone();

    let mut bench = bench.restart();
    bench.send(json!({"action": "openSaved", "path": path}));
    assert_eq!(bench.eq()["target"], "Diffuse Field");
    assert_eq!(label(&bench), harman);
}

#[test]
fn shows_preference_bounds() {
    let mut bench = Bench::new();
    bench.open_sample();
    assert_eq!(bench.view(Section::Graph)["hasBounds"], true);
    bench.send(json!({"action": "bounds", "on": true}));
    let lines = bench.view(Section::Graph)["lines"].clone();
    let dotted = |line: &&Value| line["stroke"] == "dotted";
    let count = lines.as_array().unwrap().iter().filter(dotted).count();
    assert_eq!(count, 2);
    // They lie around the plain target, which is a straight line now.
    assert_eq!(bench.view(Section::Graph)["baseline"], "Diffuse Field");
    let bounds = &bench.session.graph.lines[..2];
    let at = squig_core::grid::nearest_index(40.0);
    let gap = bounds[0].curve.levels()[at] - bounds[1].curve.levels()[at];
    assert!((5.0..9.0).contains(&gap), "{gap}");
    // They are no curves of their own.
    let rows = bench.view(Section::Curves)["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    bench.send(json!({"action": "area", "left": 0.0, "top": 0.0, "width": 800.0, "height": 300.0}));
    let readout: Value = serde_json::from_str(&bench.session.readout(400.0, 150.0)).unwrap();
    assert_eq!(readout["levels"].as_array().unwrap().len(), 4);

    bench.send(json!({"action": "bounds", "on": false}));
    assert_eq!(bench.view(Section::Graph)["bounds"], false);
    assert_eq!(bench.line_names().len(), 4);
}

#[test]
fn compensates_a_measurement() {
    let mut bench = Bench::new();
    bench.open_sample();
    let row = bench.view(Section::Curves)["rows"][0].clone();
    assert_eq!(row["compensations"], json!(["Coupler Difference"]));
    let key = row["key"].clone();
    let level = |bench: &Bench, freq: f64| {
        let curve = bench.session.graph.items[1].average().unwrap();
        curve.levels()[squig_core::grid::nearest_index(freq)]
    };
    let before = level(&bench, 8000.0) - level(&bench, 700.0);
    bench.send(json!({"action": "compensate", "key": key, "target": "Coupler Difference"}));
    let after = level(&bench, 8000.0) - level(&bench, 700.0);
    // Smoothing rounds the peak of 3 dB a little.
    assert!((before - after - 3.0).abs() < 0.3, "{before} {after}");

    // An EQ for the corrected curve finds it again.
    bench.send(json!({"action": "equalize", "key": key}));
    bench.send(json!({"action": "changeBand", "band": 5, "gain": 4.0}));
    bench.send(json!({"action": "saveEq"}));
    let path = bench.eq()["path"].clone();
    let mut bench = bench.restart();
    bench.send(json!({"action": "openSaved", "path": path}));
    let editor = bench.session.editor.as_ref().unwrap();
    let compensation = editor.parent.compensation.as_ref().unwrap();
    assert_eq!(compensation.name, "Coupler Difference");
    assert!(compensation.curve.is_some());

    // A target that is missing changes nothing.
    let key = bench.view(Section::Curves)["rows"][0]["key"].clone();
    bench.send(json!({"action": "page", "page": "browse"}));
    bench.send(json!({"action": "compensate", "key": key, "target": "Nothing"}));
    let row = &bench.view(Section::Curves)["rows"][0];
    assert_eq!(row["compensation"], Value::Null);
    assert_eq!(bench.messages(), [crate::text::REPO_NOT_FOUND]);
}

#[test]
fn names_the_curves() {
    let mut bench = Bench::new();
    bench.open_sample();
    bench
        .send(json!({"action": "area", "left": 40.0, "top": 0.0, "width": 800.0, "height": 300.0}));
    let titles: Vec<Value> = bench.view(Section::Graph)["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line["title"].clone())
        .collect();
    assert_eq!(
        titles,
        [
            "Studio",
            "Aurora One (Leather Pads)",
            "Aurora One (Leather Pads)"
        ]
    );
    let sizes = json!({"Studio": [40.0, 18.0], "Aurora One (Leather Pads)": [150.0, 18.0]});
    bench.send(json!({"action": "labelSizes", "sizes": sizes}));
    assert_eq!(bench.view(Section::Graph)["tags"], json!([]));
    bench.send(json!({"action": "labels", "on": true}));
    let tags = bench.view(Section::Graph)["tags"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(tags.len(), 2);
    for tag in &tags {
        let (x, y) = (tag["x"].as_f64().unwrap(), tag["y"].as_f64().unwrap());
        assert!((40.0..=840.0).contains(&x) && (0.0..=282.0).contains(&y));
    }
    assert!(bench.restart().session.settings.graph.labels);
}

#[test]
fn saves_the_graph_as_a_picture() {
    let mut bench = Bench::new();
    bench.open_sample();
    let folder = bench.dir.path().to_owned();
    let svg = folder.join("graph.svg");
    bench.send(json!({"action": "exportImage", "file": format!("file://{}", svg.display())}));
    assert_eq!(bench.messages(), [crate::text::IMAGE_SAVED]);
    let text = std::fs::read_to_string(&svg).unwrap();
    // Both sides have a line, but only one name.
    assert_eq!(text.matches("Aurora One (Leather Pads)").count(), 1);
    assert!(text.contains("Sample Lab: sample.squig.link"));
    let png = folder.join("graph.png");
    bench.send(json!({"action": "exportImage", "file": png}));
    assert!(std::fs::read_to_string(&png).unwrap().starts_with("PNG"));

    // A second try works once the folder is there.
    let missing = folder.join("new/graph.svg");
    bench.send(json!({"action": "exportImage", "file": missing}));
    let messages = bench.view(Section::Status)["messages"].as_array().unwrap();
    let message = messages.last().unwrap().clone();
    assert_eq!(message["tone"], "error");
    std::fs::create_dir(folder.join("new")).unwrap();
    bench.send(json!({"action": "messageButton", "id": message["id"]}));
    assert!(missing.exists());
}

/// Writes a measurement file with one bump.
fn write_measurement(path: &std::path::Path, bump: f64) {
    let row = |n: i32| {
        let freq = 20.0 * 2_f64.powf(f64::from(n) / 12.0);
        let level = 80.0 + bump * (-(freq / 3000.0).log2().powi(2)).exp();
        format!("{freq:.2}\t{level:.2}\n")
    };
    std::fs::write(path, (0..=120).map(row).collect::<String>()).unwrap();
}

#[test]
fn shows_measurements_from_files() {
    let mut bench = Bench::new();
    bench.open_sample();
    let folder = bench.dir.path().to_owned();
    let file = |name: &str| folder.join(name);
    write_measurement(&file("My Phone L.txt"), 9.0);
    write_measurement(&file("My Phone R.txt"), 10.0);
    write_measurement(&file("Mono.txt"), 3.0);
    std::fs::write(file("Notes.txt"), "1 2\n3 4\n").unwrap();
    let files = [file("My Phone R.txt"), file("Mono.txt"), file("Notes.txt")];
    let files = files.map(|file| format!("file://{}", file.display()).replace(' ', "%20"));
    let link = bench.view(Section::Curves)["link"].clone();
    bench.send(json!({"action": "addFiles", "files": files}));
    assert_eq!(bench.messages(), [crate::text::OWN_UNREADABLE]);
    // They come on top of what is there.
    assert_eq!(
        bench.line_names(),
        ["Studio", "Aurora One (Leather Pads)", "My Phone", "Mono"]
    );
    // Nobody else could open them.
    assert_eq!(bench.view(Section::Curves)["link"], link);

    // They are listed until the app is closed, also after the repo is opened again.
    bench.send(json!({"action": "search", "text": "my phone"}));
    let number = bench.phone("My Phone");
    bench.send(json!({"action": "reload"}));
    bench.send(json!({"action": "show", "phone": number}));
    assert_eq!(
        bench.line_names(),
        ["Studio", "My Phone (L)", "My Phone (R)"]
    );

    // Adding a file again shows what has changed in it.
    let level = |bench: &Bench| bench.session.readout(600.0, 200.0);
    bench.send(json!({"action": "area", "left": 0, "top": 0, "width": 1000, "height": 400}));
    let before = level(&bench);
    write_measurement(&file("My Phone L.txt"), -9.0);
    bench.send(json!({"action": "addFiles", "files": files[..1]}));
    assert_ne!(level(&bench), before);
    assert_eq!(bench.line_names().len(), 3);
}

#[test]
fn equalizes_measurements_from_files() {
    let mut bench = Bench::new();
    bench.open_sample();
    let folder = bench.dir.path().to_owned();
    let (phone, target) = (folder.join("Mono.txt"), folder.join("My Room Target.txt"));
    write_measurement(&phone, 3.0);
    write_measurement(&target, 8.0);
    bench.send(json!({"action": "addFiles", "files": [target], "target": true}));
    bench.send(json!({"action": "addFiles", "files": [phone]}));
    assert_eq!(bench.line_names()[1], "My Room");
    let key = bench.key("Mono");
    bench.send(json!({"action": "equalize", "key": key}));
    bench.send(json!({"action": "equalizerTarget", "name": "My Room"}));
    assert_eq!(bench.line_names(), ["My Room", "Mono", "Mono (My EQ)"]);
    let limits = squig_core::autoeq::Options::default();
    bench.send(json!({"action": "autoEq", "limits": limits}));
    bench.send(json!({"action": "saveEq"}));
    assert_eq!(
        bench.eq()["path"],
        json!(bench.library().join("sample/Mono/My EQ.squigeq.json"))
    );
    let path = bench.eq()["path"].clone();

    // A saved EQ still finds both files.
    let mut bench = bench.restart();
    bench.send(json!({"action": "openSaved", "path": path}));
    assert_eq!(bench.line_names(), ["My Room", "Mono", "Mono (My EQ)"]);
    assert_eq!(bench.eq()["error"], Value::Null);

    // Without them it can still be used.
    let mut bench = bench.restart();
    std::fs::remove_file(&phone).unwrap();
    bench.send(json!({"action": "openSaved", "path": path}));
    assert_eq!(bench.eq()["error"]["text"], crate::text::FILE_ERROR);
    assert_eq!(bench.eq()["targetError"], Value::Null);
}

#[test]
fn keeps_the_targets_of_the_repo_apart_from_files() {
    let mut bench = Bench::new();
    bench.open_sample();
    let file = bench.dir.path().join("Studio.txt");
    write_measurement(&file, 3.0);
    bench.send(json!({"action": "addFiles", "files": [file], "target": true}));
    assert_eq!(bench.messages(), [crate::text::TARGET_EXISTS]);
    assert_eq!(bench.rows().len(), 2);
}

impl Bench {
    fn sound(&self) -> &Value {
        self.view(Section::Sound)
    }

    /// Waits until the sound is over.
    fn listen_to_the_end(&mut self) {
        while self.sound()["playing"] == true {
            let event = self.events.recv_timeout(Duration::from_secs(10)).unwrap();
            self.session.receive(event);
            self.settle();
        }
    }
}

/// Half a second of silence.
fn write_sound(path: &std::path::Path) {
    let (rate, frames) = (8000_u32, 4000_u32);
    let mut wav = Vec::new();
    wav.extend(b"RIFF");
    wav.extend((36 + frames * 2).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(rate.to_le_bytes());
    wav.extend((rate * 2).to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend((frames * 2).to_le_bytes());
    wav.resize(wav.len() + frames as usize * 2, 0);
    std::fs::write(path, wav).unwrap();
}

#[test]
fn plays_a_tone_and_noise() {
    let mut bench = Bench::new();
    assert_eq!(bench.sound()["playing"], false);
    assert_eq!(bench.session.sound(), "");

    bench.send(json!({"action": "playSound"}));
    assert_eq!(bench.sound()["playing"], true);
    let place: Value = serde_json::from_str(&bench.session.sound()).unwrap();
    assert_eq!(place["frequency"], 1000.0);

    // Another sound takes over.
    bench.send(json!({"action": "sound", "kind": "noise"}));
    assert_eq!(bench.sound()["playing"], true);
    bench.send(json!({"action": "stopSound"}));
    assert_eq!(bench.sound()["playing"], false);

    // It starts only when asked to.
    bench.send(json!({"action": "sound", "kind": "tone"}));
    assert_eq!(bench.sound()["playing"], false);
    assert!(bench.messages().is_empty());
}

#[test]
fn keeps_the_tone_in_its_range() {
    let mut bench = Bench::new();
    let mut tone = |action: Value| {
        bench.send(action);
        let sound = bench.sound();
        ["from", "frequency", "to"].map(|key| sound[key].as_f64().unwrap())
    };
    assert_eq!(
        tone(json!({"action": "tone", "from": 2000})),
        [2000.0, 2000.0, 20000.0]
    );
    assert_eq!(
        tone(json!({"action": "tone", "frequency": 50})),
        [2000.0, 2000.0, 20000.0]
    );
    // One end takes the other along.
    assert_eq!(
        tone(json!({"action": "tone", "to": 500})),
        [500.0, 500.0, 500.0]
    );
    assert_eq!(
        tone(json!({"action": "tone", "from": 1, "to": 99000})),
        [20.0, 500.0, 20000.0]
    );

    // A tone that is chosen by hand ends the sweep.
    bench.send(json!({"action": "tone", "sweep": true}));
    assert_eq!(bench.sound()["sweep"], true);
    bench.send(json!({"action": "tone", "frequency": 440}));
    assert_eq!(bench.sound()["sweep"], false);
    assert_eq!(bench.sound()["frequency"], 440.0);
}

#[test]
fn a_sweep_stops_where_it_is() {
    let mut bench = Bench::new();
    bench.send(json!({"action": "tone", "sweep": true}));
    bench.send(json!({"action": "playSound"}));
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while bench.session.sound().contains("\"frequency\":1000.0") {
        assert!(std::time::Instant::now() < deadline, "the tone stays");
        std::thread::sleep(Duration::from_millis(10));
    }
    bench.send(json!({"action": "tone", "sweep": false}));
    assert!(bench.sound()["frequency"].as_f64().unwrap() > 1000.0);
}

#[test]
fn limits_volume_and_balance() {
    let mut bench = Bench::new();
    // Quiet at first.
    assert_eq!(bench.sound()["volume"], 0.125);
    bench.send(json!({"action": "soundLevel", "volume": 7, "balance": -40}));
    assert_eq!(bench.sound()["volume"], 1.0);
    assert_eq!(bench.sound()["balance"], -10.0);
    bench.send(json!({"action": "soundLevel", "balance": 1.5}));
    assert_eq!(bench.sound()["volume"], 1.0);
    assert_eq!(bench.sound()["balance"], 1.5);
}

#[test]
fn plays_a_file() {
    let mut bench = Bench::new();
    bench.send(json!({"action": "sound", "kind": "file"}));
    assert_eq!(bench.sound()["ready"], false);
    bench.send(json!({"action": "playSound"}));
    assert_eq!(bench.sound()["playing"], false);

    let file = bench.dir.path().join("My song.wav");
    write_sound(&file);
    let address = format!("file://{}", file.display()).replace(' ', "%20");
    bench.send(json!({"action": "sound", "kind": "file", "file": address}));
    assert_eq!(bench.sound()["file"], "My song.wav");
    bench.send(json!({"action": "playSound"}));
    assert_eq!(bench.sound()["playing"], true);
    bench.listen_to_the_end();
    assert!(bench.messages().is_empty());
}

#[test]
fn explains_files_that_do_not_play() {
    let mut bench = Bench::new();
    let missing = bench.dir.path().join("gone.flac");
    let text = bench.dir.path().join("notes.mp3");
    std::fs::write(&text, "not a sound").unwrap();
    for (file, reason) in [
        (missing, "No such file or directory"),
        (text, "%1 cannot be played. Choose a FLAC, MP3"),
    ] {
        bench.send(json!({"action": "sound", "kind": "file", "file": file}));
        bench.send(json!({"action": "playSound"}));
        bench.listen_to_the_end();
        let messages = bench.view(Section::Status)["messages"].to_string();
        assert!(messages.contains(reason), "{messages}");
    }
}

impl Bench {
    /// The points of a curve, by its name.
    fn curve(&self, name: &str) -> Vec<f64> {
        let index = self.line_names().iter().position(|n| n == name);
        let index = index.unwrap_or_else(|| panic!("no {name}"));
        self.session.line(index).iter().map(|p| p.1).collect()
    }
}

#[test]
fn averages_all_headphones() {
    let mut bench = Bench::new();
    bench.send(json!({"action": "area", "left": 0, "top": 0, "width": 1000, "height": 400}));
    bench.open_sample();
    assert_eq!(bench.view(Section::Curves)["canAverage"], false);
    bench.send(json!({"action": "average", "name": "Average"}));
    assert_eq!(bench.view(Section::Curves)["average"], false);

    let (two, mini) = (bench.phone("Two Pro"), bench.phone("Mini"));
    bench.send(json!({"action": "show", "phone": two, "add": true}));
    bench.send(json!({"action": "show", "phone": mini, "add": true}));
    bench.send(json!({"action": "average", "name": "Average"}));
    assert_eq!(bench.view(Section::Curves)["average"], true);
    let names = [
        "Aurora One (Leather Pads)",
        "Aurora Two Pro",
        "Aurora Mini",
        "Average",
    ];
    assert_eq!(bench.line_names()[1..], names);
    let between = |bench: &Bench, names: &[&str]| {
        let curves: Vec<Vec<f64>> = names.iter().map(|name| bench.curve(name)).collect();
        let average = bench.curve("Average");
        average.iter().enumerate().all(|(n, y)| {
            let levels = || curves.iter().map(|curve| curve[n]);
            // The average itself is normalised too, which moves it a little.
            levels().any(|l| l < y + 3.0) && levels().any(|l| l > y - 3.0)
        })
    };
    assert!(between(&bench, &names[..3]));

    // A higher curve does not change it, a hidden one does not take part.
    let before = bench.curve("Average");
    let moved = |bench: &Bench| {
        let after = bench.curve("Average");
        before.iter().zip(&after).any(|(a, b)| (a - b).abs() > 1e-6)
    };
    let key = bench.key("Aurora Mini");
    bench.send(json!({"action": "offset", "key": key, "offset": 12}));
    assert!(!moved(&bench));
    bench.send(json!({"action": "hide", "key": key}));
    assert!(moved(&bench));
    assert!(between(&bench, &names[..2]));

    // Its row works as the others do.
    let key = bench.key("Average");
    let color = |bench: &Bench| {
        let row = bench.rows().iter().find(|r| r["kind"] == "average");
        row.unwrap()["color"].clone()
    };
    let old = color(&bench);
    bench.send(json!({"action": "recolor", "key": key}));
    assert_ne!(color(&bench), old);
    bench.send(json!({"action": "baseline", "key": key}));
    assert_eq!(bench.view(Section::Graph)["baseline"], "Average");
    let line = bench.curve("Average");
    assert!(line.iter().all(|y| (y - line[0]).abs() < 1e-9));
    bench.send(json!({"action": "hide", "key": key}));
    assert!(!bench.line_names().contains(&"Average".to_owned()));

    // It goes when only one headphone is left.
    bench.send(json!({"action": "show", "phone": two}));
    assert_eq!(bench.view(Section::Curves)["average"], false);
    assert_eq!(bench.view(Section::Graph)["baseline"], Value::Null);
}

#[test]
fn saves_curves_as_text() {
    let mut bench = Bench::new();
    bench.send(json!({"action": "area", "left": 0, "top": 0, "width": 1000, "height": 400}));
    bench.open_sample();
    let save_as = |bench: &Bench, name: &str| {
        let row = bench.rows().iter().find(|r| r["name"] == name);
        row.unwrap()["saveAs"].clone()
    };
    let name = "Aurora One (Leather Pads)";
    assert_eq!(save_as(&bench, name), "Aurora One (Leather Pads) AVG");
    assert_eq!(save_as(&bench, "Studio"), "Studio Target");
    let key = bench.key(name);
    bench.send(json!({"action": "side", "key": key, "side": "left"}));
    assert_eq!(save_as(&bench, name), "Aurora One (Leather Pads) L");
    bench.send(json!({"action": "compensate", "key": key, "target": "Coupler Difference"}));
    let compensated = "Aurora One (Leather Pads) L - Comp Coupler Difference";
    assert_eq!(save_as(&bench, name), compensated);
    bench.send(json!({"action": "compensate", "key": key, "target": ""}));

    // The file shows the same curve again.
    bench.send(json!({"action": "smoothing", "level": 0}));
    let before = bench.curve("Aurora One (Leather Pads) (L)");
    let file = bench.dir.path().join("Copy.txt");
    bench.send(json!({"action": "saveCurve", "key": key, "file": file}));
    assert_eq!(bench.messages(), [crate::text::CURVE_SAVED]);
    bench.send(json!({"action": "addFiles", "files": [file]}));
    let after = bench.curve("Copy");
    // The left side alone is normalised a little differently.
    let shift = after[0] - before[0];
    let differs = |(a, b): (&f64, &f64)| (b - a - shift).abs() > 0.1;
    assert!(!before.iter().zip(&after).any(differs));

    let missing = bench.dir.path().join("none/Copy.txt");
    bench.send(json!({"action": "saveCurve", "key": key, "file": missing}));
    assert_eq!(bench.messages().last().unwrap(), "%1: %2");
}

#[test]
fn saves_curves_only_where_the_site_allows_it() {
    let mut bench = Bench::new();
    bench.open_sample();
    let mut repo = squig_repo::OpenRepo::clone(bench.session.sites.repo.as_ref().unwrap());
    repo.config.downloads = false;
    bench.session.set_repo(repo);
    let (two, mini) = (bench.phone("Two Pro"), bench.phone("Mini"));
    bench.send(json!({"action": "show", "phone": two}));
    bench.send(json!({"action": "show", "phone": mini, "add": true}));
    bench.send(json!({"action": "average", "name": "Average"}));
    for name in ["Aurora Two Pro", "Average"] {
        let row = bench.rows().iter().find(|r| r["name"] == name).unwrap();
        assert_eq!(row["saveAs"], Value::Null, "{name}");
        let file = bench.dir.path().join("Copy.txt");
        let key = row["key"].clone();
        bench.send(json!({"action": "saveCurve", "key": key, "file": file}));
        assert!(!file.exists());
    }

    // The user's own files are the user's.
    let file = bench.dir.path().join("Mine.txt");
    write_measurement(&file, 4.0);
    bench.send(json!({"action": "addFiles", "files": [file]}));
    let row = bench.rows().iter().find(|r| r["name"] == "Mine").unwrap();
    assert_eq!(row["saveAs"], "Mine L");
}

#[test]
fn shows_what_the_site_says_about_a_model() {
    let mut bench = Bench::new();
    bench.open_sample();
    let row = &bench.rows()[0];
    assert_eq!(row["score"], "4");
    assert_eq!(row["price"], "$249");
    assert_eq!(row["review"], "https://example.org/aurora-one");
    assert_eq!(row["shop"], "https://example.org/shop");
    assert_eq!(row["imbalance"], false);
    let folder = bench.dir.path().to_owned();
    write_measurement(&folder.join("Broken L.txt"), 9.0);
    write_measurement(&folder.join("Broken R.txt"), -9.0);
    let key = row["key"].clone();
    bench.send(json!({"action": "addFiles", "files": [folder.join("Broken L.txt")]}));
    bench.send(json!({"action": "remove", "key": key}));
    let row = &bench.rows()[0];
    assert_eq!(row["name"], "Broken");
    assert_eq!(row["imbalance"], true);
    assert_eq!(row["score"], Value::Null);
}
