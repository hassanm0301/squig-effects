// SPDX-License-Identifier: GPL-3.0-or-later
use cxx_qt_build::{CxxQtBuilder, QmlFile, QmlModule};
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let builder = CxxQtBuilder::new_qml_module(
        QmlModule::new("io.github.squigeffects")
            .qml_file(QmlFile::from("qml/App.qml").singleton(true))
            .qml_files([
                "qml/Adjustments.qml",
                "qml/About.qml",
                "qml/ApplyDialog.qml",
                "qml/AutoEqDialog.qml",
                "qml/Band.qml",
                "qml/BandDialog.qml",
                "qml/BandPoint.qml",
                "qml/BrowsePage.qml",
                "qml/BrowseSidebar.qml",
                "qml/Card.qml",
                "qml/ContentArea.qml",
                "qml/CurveFile.qml",
                "qml/CurveRow.qml",
                "qml/Delayed.qml",
                "qml/EqFiles.qml",
                "qml/EqualizerPage.qml",
                "qml/EqualizerSidebar.qml",
                "qml/Footer.qml",
                "qml/Graph.qml",
                "qml/GraphToolBar.qml",
                "qml/ImageDialog.qml",
                "qml/InterruptedDialog.qml",
                "qml/LibraryPage.qml",
                "qml/LibrarySidebar.qml",
                "qml/LinkDialog.qml",
                "qml/Listen.qml",
                "qml/Main.qml",
                "qml/MessageList.qml",
                "qml/NumberBox.qml",
                "qml/OwnFiles.qml",
                "qml/PreferencesView.qml",
                "qml/RepoDialog.qml",
                "qml/RowButton.qml",
                "qml/Screenshot.qml",
                "qml/ShortcutsDialog.qml",
                "qml/Splitter.qml",
                "qml/StatusBar.qml",
                "qml/TargetBox.qml",
                "qml/UnsavedDialog.qml",
            ]),
    )
    .files(["src/bridge.rs"])
    .cpp_file("cpp/dark.cpp")
    .cpp_file("cpp/image.cpp")
    .cpp_file("cpp/startup.cpp")
    .qrc("resources.qrc")
    .qt_module("Widgets");
    match translations() {
        Some(list) => builder.qrc(list).build(),
        None => builder.build(),
    };
}

/// Compiles the files made by `tools/translate.sh` and lists them as resources, where Qt looks for them by
/// itself.
fn translations() -> Option<PathBuf> {
    println!("cargo::rerun-if-changed=i18n");
    let out = PathBuf::from(std::env::var_os("OUT_DIR")?);
    let mut sources: Vec<PathBuf> = std::fs::read_dir("i18n")
        .ok()?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ending| ending == "ts"))
        .collect();
    sources.sort();
    let mut files = String::new();
    for source in sources {
        let name = source.file_stem()?.to_str()?;
        let compiled = out.join(format!("{name}.qm"));
        if compile(&source, &compiled) {
            files += &format!("<file alias=\"{name}.qm\">{}</file>\n", compiled.display());
        } else {
            println!("cargo::warning=lrelease is missing, so {name} is left out");
        }
    }
    if files.is_empty() {
        return None;
    }
    let list = out.join("translations.qrc");
    let folder = "/qt/qml/io/github/squigeffects/qml/i18n";
    let text = format!("<RCC>\n<qresource prefix=\"{folder}\">\n{files}</qresource>\n</RCC>\n");
    std::fs::write(&list, text).ok()?;
    Some(list)
}

fn compile(source: &Path, compiled: &Path) -> bool {
    let program = |name: &str| {
        let mut command = Command::new(name);
        command.args(["-silent".as_ref(), source, "-qm".as_ref(), compiled]);
        command.status().is_ok_and(|status| status.success())
    };
    [
        "/usr/lib/qt6/bin/lrelease",
        "lrelease-qt6",
        "lrelease6",
        "lrelease",
    ]
    .iter()
    .any(|name| program(name))
}
