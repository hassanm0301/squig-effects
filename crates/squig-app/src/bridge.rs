// SPDX-License-Identifier: GPL-3.0-or-later
//! The object that the interface talks to.

// The bridge macro generates the calls between Rust and C++.
#![allow(unsafe_code)]

use crate::options::Options;
use cxx_qt_lib::{QString, QUrl};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        #[qproperty(QString, version, READ, CONSTANT)]
        #[qproperty(QUrl, script, READ, CONSTANT)]
        #[qproperty(QString, screenshot_page, cxx_name = "screenshotPage", READ, CONSTANT)]
        #[qproperty(QString, screenshot_file, cxx_name = "screenshotFile", READ, CONSTANT)]
        type Backend = super::BackendRust;
    }
}

pub struct BackendRust {
    version: QString,
    /// A QML file that drives the window during development. Normally empty.
    script: QUrl,
    screenshot_page: QString,
    screenshot_file: QString,
}

impl Default for BackendRust {
    fn default() -> Self {
        let options = Options::from_args(std::env::args().skip(1));
        let (page, file) = options.screenshot.unwrap_or_default();
        Self {
            version: QString::from(env!("CARGO_PKG_VERSION")),
            script: QUrl::from(options.script.as_str()),
            screenshot_page: QString::from(page.as_str()),
            screenshot_file: QString::from(file.as_str()),
        }
    }
}
