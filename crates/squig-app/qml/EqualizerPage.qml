// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami

Kirigami.Page {
    title: qsTr("Equalizer")

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        icon.name: "view-media-equalizer"
        text: qsTr("Nothing to equalize yet")
        explanation: qsTr("Choose a model on the Browse page first.")
    }
}
