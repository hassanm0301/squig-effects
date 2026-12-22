// SPDX-License-Identifier: GPL-3.0-or-later
//! Squig Effects: browse squig.link, build an EQ on the graph and send it to EasyEffects.

mod bridge;
mod image;
mod options;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QString, QUrl};
use cxx_qt_lib_extras::QApplication;
use options::{HELP, Options};
use std::process::ExitCode;

const MAIN_PAGE: &str = "qrc:/qt/qml/io/github/squigeffects/qml/Main.qml";

#[allow(unsafe_code)]
mod theme {
    unsafe extern "C" {
        fn squig_force_dark();
    }

    /// Must run after the application object exists and before any QML is loaded.
    pub fn force_dark() {
        // SAFETY: the function takes no arguments and only uses the existing QApplication.
        unsafe { squig_force_dark() }
    }
}

fn main() -> ExitCode {
    let options = Options::from_args(std::env::args().skip(1));
    if options.help {
        print!("{HELP}");
        return ExitCode::SUCCESS;
    }
    if options.version {
        println!("squig-effects {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if let Some(unknown) = options.unknown {
        eprintln!("Unknown option: {unknown}\n\n{HELP}");
        return ExitCode::FAILURE;
    }

    prepare_environment();
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .with_writer(std::io::stderr)
        .without_time()
        .init();
    let mut app = QApplication::new();
    theme::force_dark();
    if let Some(mut app) = app.as_mut() {
        app.as_mut()
            .set_application_name(&QString::from("squig-effects"));
        app.as_mut()
            .set_application_version(&QString::from(env!("CARGO_PKG_VERSION")));
    }

    QGuiApplication::set_desktop_file_name(&QString::from("io.github.squigeffects"));

    let mut engine = QQmlApplicationEngine::new();
    if let Some(engine) = engine.as_mut() {
        engine.load(&QUrl::from(MAIN_PAGE));
    }
    let code = app.as_mut().map_or(1, |app| app.exec());
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}

/// Sets what Qt reads while it starts.
#[allow(unsafe_code)]
fn prepare_environment() {
    if std::env::var_os("QT_QUICK_CONTROLS_STYLE").is_none() {
        // SAFETY: no other thread has been started yet.
        unsafe { std::env::set_var("QT_QUICK_CONTROLS_STYLE", "org.kde.desktop") };
    }
}
