// SPDX-License-Identifier: GPL-3.0-or-later
// Asks where to save a curve as text.
import QtCore
import QtQuick
import QtQuick.Dialogs
import io.github.squigeffects

FileDialog {
    id: dialog

    property int key

    function start(row: var) {
        const folder = currentFolder.toString() || StandardPaths.writableLocation(StandardPaths.DocumentsLocation);
        dialog.key = row.key;
        selectedFile = `${folder}/${encodeURIComponent(row.saveAs)}.txt`;
        open();
    }

    title: qsTr("Save the Curve as Text")
    fileMode: FileDialog.SaveFile
    defaultSuffix: "txt"
    nameFilters: [qsTr("Text files (*.txt)")]
    onAccepted: App.send("saveCurve", { "key": dialog.key, "file": `${selectedFile}` })
}
