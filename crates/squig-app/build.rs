// SPDX-License-Identifier: GPL-3.0-or-later
use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn main() {
    CxxQtBuilder::new_qml_module(
        QmlModule::new("io.github.squigeffects")
            .qml_file("qml/Main.qml")
            .qml_file("qml/BrowsePage.qml")
            .qml_file("qml/EqualizerPage.qml")
            .qml_file("qml/LibraryPage.qml")
            .qml_file("qml/Screenshot.qml"),
    )
    .files(["src/bridge.rs"])
    .cpp_file("cpp/dark.cpp")
    .qrc("resources.qrc")
    .qt_module("Widgets")
    .build();
}
