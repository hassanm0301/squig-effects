// SPDX-License-Identifier: GPL-3.0-or-later
// Asks for measurement files to show on the graph.
import QtCore
import QtQuick
import QtQuick.Dialogs
import io.github.squigeffects

FileDialog {
    id: dialog

    property bool target: false

    function start(target: bool) {
        dialog.target = target;
        if (!currentFolder.toString())
            currentFolder = StandardPaths.writableLocation(StandardPaths.DocumentsLocation);
        open();
    }

    title: target ? qsTr("Add Targets") : qsTr("Add Headphones or Earphones")
    fileMode: FileDialog.OpenFiles
    nameFilters: [qsTr("Measurements (*.txt *.csv *.tsv)"), qsTr("All files (*)")]
    onAccepted: App.send("addFiles", { "files": selectedFiles.map(file => `${file}`), "target": target })
}
