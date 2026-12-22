// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami

Kirigami.Page {
    title: qsTr("Browse")

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        icon.name: "audio-headphones-symbolic"
        text: qsTr("No repo chosen")
        explanation: qsTr("Choose a repo to see its headphones and earphones.")
    }
}
