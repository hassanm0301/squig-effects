// SPDX-License-Identifier: GPL-3.0-or-later
//! Squig Effects: browse squig.link, build an EQ on the graph and send it to EasyEffects.

mod bridge;
mod image;
mod options;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QString, QUrl};
use cxx_qt_lib_extras::QApplication;
use options::{HELP, Options};
use std::ffi::CStr;
use std::process::ExitCode;

const MAIN_PAGE: &CStr = c"qrc:/qt/qml/io/github/squigeffects/qml/Main.qml";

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

#[allow(unsafe_code)]
mod startup {
    use cxx_qt_lib::QQmlApplicationEngine;
    use std::ffi::{CStr, c_char};
    use std::pin::Pin;

    unsafe extern "C" {
        fn squig_set_icon();
        fn squig_has_started(engine: *mut QQmlApplicationEngine, page: *const c_char) -> bool;
    }

    /// Needs a running `QApplication`.
    pub fn set_icon() {
        // SAFETY: the function has no other requirements.
        unsafe { squig_set_icon() }
    }

    /// Whether the page was loaded. If not, this tells the user why.
    pub fn has_started(engine: Pin<&mut QQmlApplicationEngine>, page: &CStr) -> bool {
        // SAFETY: both pointers are valid during the call, and the function does not move the engine.
        unsafe { squig_has_started(engine.get_unchecked_mut(), page.as_ptr()) }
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

    startup::set_icon();
    QGuiApplication::set_desktop_file_name(&QString::from("io.github.squigeffects"));

    let mut engine = QQmlApplicationEngine::new();
    if let Some(mut engine) = engine.as_mut() {
        let page = MAIN_PAGE.to_string_lossy();
        engine.as_mut().load(&QUrl::from(page.as_ref()));
        if !startup::has_started(engine, MAIN_PAGE) {
            return ExitCode::FAILURE;
        }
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
