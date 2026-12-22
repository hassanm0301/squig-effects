// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami

Item {
    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        icon.name: "user-bookmarks-symbolic"
        text: qsTr("No EQs yet")
        explanation: qsTr("EQs you save appear here.")
    }
}
