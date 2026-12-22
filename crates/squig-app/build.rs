// SPDX-License-Identifier: GPL-3.0-or-later
use cxx_qt_build::{CxxQtBuilder, QmlFile, QmlModule};

fn main() {
    CxxQtBuilder::new_qml_module(
        QmlModule::new("io.github.squigeffects")
            .qml_file(QmlFile::from("qml/App.qml").singleton(true))
            .qml_files([
                "qml/ApplyDialog.qml",
                "qml/AutoEqDialog.qml",
                "qml/Band.qml",
                "qml/BandDialog.qml",
                "qml/BandPoint.qml",
                "qml/BrowsePage.qml",
                "qml/BrowseSidebar.qml",
                "qml/Card.qml",
                "qml/ContentArea.qml",
                "qml/CurveRow.qml",
                "qml/Delayed.qml",
                "qml/EqFiles.qml",
                "qml/EqualizerPage.qml",
                "qml/EqualizerSidebar.qml",
                "qml/Footer.qml",
                "qml/Graph.qml",
                "qml/GraphToolBar.qml",
                "qml/InterruptedDialog.qml",
                "qml/LibraryPage.qml",
                "qml/LibrarySidebar.qml",
                "qml/LinkDialog.qml",
                "qml/Main.qml",
                "qml/MessageList.qml",
                "qml/NumberBox.qml",
                "qml/PreferencesView.qml",
                "qml/RepoDialog.qml",
                "qml/RowButton.qml",
                "qml/Screenshot.qml",
                "qml/ShortcutsDialog.qml",
                "qml/Splitter.qml",
                "qml/StatusBar.qml",
                "qml/UnsavedDialog.qml",
            ]),
    )
    .files(["src/bridge.rs"])
    .cpp_file("cpp/dark.cpp")
    .qrc("resources.qrc")
    .qt_module("Widgets")
    .build();
}
