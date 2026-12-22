// SPDX-License-Identifier: GPL-3.0-or-later
// A numbered band on the equalized curve.
import QtQuick
import QtQuick.Controls as Controls
import org.kde.kirigami as Kirigami
import io.github.squigeffects

Item {
    id: handle

    required property int index
    readonly property var place: App.graph.points[index] ?? { "x": 0, "y": 0, "enabled": false, "selected": false }

    x: place.x
    y: place.y
    z: place.selected ? 2 : 1

    Rectangle {
        anchors.centerIn: parent
        width: Kirigami.Units.gridUnit
        height: width
        radius: width / 2
        color: handle.place.selected ? Kirigami.Theme.highlightColor : Kirigami.Theme.backgroundColor
        border {
            width: 1.5
            color: handle.place.enabled ? Kirigami.Theme.highlightColor : Kirigami.Theme.disabledTextColor
        }

        Controls.Label {
            anchors.centerIn: parent
            text: handle.index + 1
            font.pixelSize: Math.round(parent.height * 0.55)
            color: handle.place.selected ? Kirigami.Theme.highlightedTextColor : handle.place.enabled ? Kirigami.Theme.textColor : Kirigami.Theme.disabledTextColor
        }

        TapHandler {
            onTapped: App.send("selectBand", { "band": handle.index })
        }
    }
}
