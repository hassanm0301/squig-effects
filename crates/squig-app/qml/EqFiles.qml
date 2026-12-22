// SPDX-License-Identifier: GPL-3.0-or-later
// The file dialogs for exchanging EQs with other programs.
import QtCore
import QtQuick
import QtQuick.Dialogs
import io.github.squigeffects

Item {
    id: files

    property string format
    /// An EQ in the library. Without one, the open EQ is exported.
    property var saved: null

    function importEq() {
        source.open();
    }

    function exportEq(format: string, name: string, saved: var) {
        files.format = format;
        files.saved = saved;
        const folder = target.currentFolder.toString() || StandardPaths.writableLocation(StandardPaths.DocumentsLocation);
        const ending = format === "graphic" ? " GraphicEQ.txt" : ".txt";
        target.selectedFile = `${folder}/${encodeURIComponent(name + ending)}`;
        target.open();
    }

    FileDialog {
        id: source

        title: qsTr("Import an EQ")
        nameFilters: [qsTr("Equalizer APO files (*.txt)"), qsTr("All files (*)")]
        onAccepted: App.send("importEq", { "file": selectedFile })
    }
    FileDialog {
        id: target

        title: files.format === "graphic" ? qsTr("Export as GraphicEQ") : qsTr("Export for Equalizer APO")
        fileMode: FileDialog.SaveFile
        defaultSuffix: "txt"
        nameFilters: [qsTr("Text files (*.txt)")]
        onAccepted: App.send("exportEq", { "file": selectedFile, "format": files.format, "path": files.saved })
    }
}
