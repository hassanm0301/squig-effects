// SPDX-License-Identifier: GPL-3.0-or-later
// Asks where to save the graph as a picture.
import QtCore
import QtQuick
import QtQuick.Dialogs
import io.github.squigeffects

FileDialog {
    id: dialog

    readonly property list<string> endings: ["png", "svg"]

    function start() {
        const folder = currentFolder.toString() || StandardPaths.writableLocation(StandardPaths.PicturesLocation);
        const names = App.graph.lines.map(line => line.title).filter(title => title !== "");
        const name = (names[names.length - 1] ?? qsTr("Graph")).replace(/[\/\\]/g, "_");
        selectedFile = `${folder}/${encodeURIComponent(name)}.png`;
        open();
    }

    title: qsTr("Save the Graph as an Image")
    fileMode: FileDialog.SaveFile
    nameFilters: [qsTr("PNG image (*.png)"), qsTr("SVG image (*.svg)")]
    onAccepted: {
        const file = `${selectedFile}`;
        const ending = endings[Math.max(0, selectedNameFilter.index)];
        App.send("exportImage", {
            "file": /\.(png|svg)$/i.test(file) ? file : `${file}.${ending}`,
            "note": App.graph.baseline === null ? "" : qsTr("Baseline: %1").arg(App.graph.baseline)
        });
    }
}
