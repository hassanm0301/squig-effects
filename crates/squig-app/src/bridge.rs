// SPDX-License-Identifier: GPL-3.0-or-later
//! The object that the interface talks to.
//!
//! It passes requests on to the session and hands out what the session wants to show. Each part of the window
//! has a property with JSON.

// The bridge macro generates the calls between Rust and C++.
#![allow(unsafe_code)]

use crate::image::write_png;
use crate::options::Options;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QPointF, QPolygonF, QString, QUrl};
use squig_easyfx::EasyEffects;
use squig_library::folders::Folders;
use squig_repo::Http;
use squig_session::sample::{self, SampleSite};
use squig_session::{Section, Session, Setup, cache_folder};
use std::pin::Pin;

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
        include!("cxx-qt-lib/qpolygonf.h");
        type QPolygonF = cxx_qt_lib::QPolygonF;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        #[qproperty(QString, version, READ, CONSTANT)]
        #[qproperty(QUrl, script, READ, CONSTANT)]
        #[qproperty(QString, screenshot_page, cxx_name = "screenshotPage", READ, CONSTANT)]
        #[qproperty(QString, screenshot_file, cxx_name = "screenshotFile", READ, CONSTANT)]
        #[qproperty(QString, status, READ, NOTIFY)]
        #[qproperty(QString, repos, READ, NOTIFY)]
        #[qproperty(QString, repo, READ, NOTIFY)]
        #[qproperty(QString, models, READ, NOTIFY)]
        #[qproperty(QString, curves, READ, NOTIFY)]
        #[qproperty(QString, targets, READ, NOTIFY)]
        #[qproperty(QString, graph, READ, NOTIFY)]
        #[qproperty(QString, equalizer, READ, NOTIFY)]
        #[qproperty(QString, library, READ, NOTIFY)]
        #[qproperty(QString, apply, READ, NOTIFY)]
        #[qproperty(QString, preferences, READ, NOTIFY)]
        #[qproperty(QString, sound, READ, NOTIFY)]
        /// Size of the window when it was closed last, as JSON.
        #[qproperty(QString, window, READ, CONSTANT)]
        type Backend = super::BackendRust;

        /// Sends a request, written as JSON.
        #[qinvokable]
        fn send(self: Pin<&mut Backend>, request: &QString);

        /// The points of a line on the graph.
        #[qinvokable]
        fn line(self: &Backend, index: i32) -> QPolygonF;

        /// What the graph shows at a point, as JSON. Empty outside of the graph.
        #[qinvokable]
        fn readout(self: &Backend, x: f64, y: f64) -> QString;

        /// Where the sound that plays is now, as JSON. Empty if nothing plays.
        #[qinvokable]
        #[cxx_name = "soundPlace"]
        fn sound_place(self: &Backend) -> QString;

        /// The text of the licence.
        #[qinvokable]
        fn licence(self: &Backend) -> QString;
    }

    impl cxx_qt::Initialize for Backend {}
    impl cxx_qt::Threading for Backend {}
}

#[derive(Default)]
pub struct BackendRust {
    version: QString,
    /// A QML file that drives the window during development. Normally empty.
    script: QUrl,
    screenshot_page: QString,
    screenshot_file: QString,
    window: QString,

    status: QString,
    repos: QString,
    repo: QString,
    models: QString,
    curves: QString,
    targets: QString,
    graph: QString,
    equalizer: QString,
    library: QString,
    apply: QString,
    preferences: QString,
    sound: QString,

    session: Option<Session>,
    /// Folder for sample data. Removed at the end.
    _sample: Option<tempfile::TempDir>,
}

impl cxx_qt::Initialize for qobject::Backend {
    fn initialize(mut self: Pin<&mut Self>) {
        let options = Options::from_args(std::env::args().skip(1));
        let is_separate = options.sample && !options.easyeffects;
        let sample = is_separate.then(tempfile::tempdir).and_then(Result::ok);
        let setup = match &sample {
            Some(folder) => Setup {
                folders: Folders::below(folder.path()),
                http: Http::with_transport(Box::new(SampleSite), None),
                easyeffects: None,
                link: Some(sample::LINK.to_owned()),
                // Made-up EQs have no place in the user's trash.
                trash: |path| std::fs::remove_file(path),
                render: write_png,
                speaker: squig_audio::pretend,
            },
            None => {
                let folders = Folders::from_env();
                Setup {
                    http: if options.sample {
                        Http::with_transport(Box::new(SampleSite), None)
                    } else {
                        Http::new(cache_folder(&folders))
                    },
                    easyeffects: Some(EasyEffects::new(&folders)),
                    folders,
                    link: options
                        .link
                        .or_else(|| options.sample.then(|| sample::LINK.to_owned())),
                    trash: |path| trash::delete(path).map_err(std::io::Error::other),
                    render: write_png,
                    speaker: if options.sample {
                        squig_audio::pretend
                    } else {
                        squig_audio::play
                    },
                }
            }
        };
        let thread = self.qt_thread();
        let session = Session::new(setup, move |event| {
            // Fails only when the window is gone.
            let _ = thread.queue(move |mut backend| {
                if let Some(session) = &mut backend.as_mut().rust_mut().session {
                    session.receive(event);
                }
                backend.publish();
            });
        });
        let (page, file) = options.screenshot.unwrap_or_default();
        let mut window = session.window().clone();
        (window.width, window.height) = options.size.unwrap_or((window.width, window.height));
        let window = serde_json::to_string(&window).unwrap_or_default();
        let mut rust = self.as_mut().rust_mut();
        rust.version = QString::from(env!("CARGO_PKG_VERSION"));
        rust.script = if options.script.starts_with('/') {
            QUrl::from_local_file(&QString::from(options.script.as_str()))
        } else {
            QUrl::from(options.script.as_str())
        };
        rust.screenshot_page = QString::from(page.as_str());
        rust.screenshot_file = QString::from(file.as_str());
        rust.window = QString::from(window.as_str());
        rust.session = Some(session);
        rust._sample = sample;
        self.publish();
    }
}

impl qobject::Backend {
    fn send(mut self: Pin<&mut Self>, request: &QString) {
        if let Some(session) = &mut self.as_mut().rust_mut().session {
            session.handle_json(&request.to_string());
        }
        self.publish();
    }

    fn line(&self, index: i32) -> QPolygonF {
        let mut polygon = QPolygonF::default();
        let index = usize::try_from(index).ok();
        if let Some((session, index)) = self.session.as_ref().zip(index) {
            for &(x, y) in session.line(index) {
                polygon.append(QPointF::new(x, y));
            }
        }
        polygon
    }

    fn readout(&self, x: f64, y: f64) -> QString {
        let session = self.session.as_ref();
        QString::from(
            session
                .map(|s| s.readout(x, y))
                .unwrap_or_default()
                .as_str(),
        )
    }

    fn sound_place(&self) -> QString {
        let session = self.session.as_ref();
        QString::from(session.map(Session::sound).unwrap_or_default().as_str())
    }

    #[allow(clippy::unused_self)]
    fn licence(&self) -> QString {
        QString::from(include_str!("../../../LICENSE"))
    }

    /// Hands what changed to the interface.
    fn publish(mut self: Pin<&mut Self>) {
        let session = &mut self.as_mut().rust_mut().session;
        let changes = session.as_mut().map(Session::take_changes);
        for (section, text) in changes.unwrap_or_default() {
            let text = QString::from(text.as_str());
            let mut rust = self.as_mut().rust_mut();
            match section {
                Section::Status => {
                    rust.status = text;
                    self.as_mut().status_changed();
                }
                Section::Repos => {
                    rust.repos = text;
                    self.as_mut().repos_changed();
                }
                Section::Repo => {
                    rust.repo = text;
                    self.as_mut().repo_changed();
                }
                Section::Models => {
                    rust.models = text;
                    self.as_mut().models_changed();
                }
                Section::Curves => {
                    rust.curves = text;
                    self.as_mut().curves_changed();
                }
                Section::Targets => {
                    rust.targets = text;
                    self.as_mut().targets_changed();
                }
                Section::Graph => {
                    rust.graph = text;
                    self.as_mut().graph_changed();
                }
                Section::Equalizer => {
                    rust.equalizer = text;
                    self.as_mut().equalizer_changed();
                }
                Section::Library => {
                    rust.library = text;
                    self.as_mut().library_changed();
                }
                Section::Apply => {
                    rust.apply = text;
                    self.as_mut().apply_changed();
                }
                Section::Preferences => {
                    rust.preferences = text;
                    self.as_mut().preferences_changed();
                }
                Section::Sound => {
                    rust.sound = text;
                    self.as_mut().sound_changed();
                }
            }
        }
    }
}
