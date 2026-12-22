// SPDX-License-Identifier: GPL-3.0-or-later
// A numbered band on the equalized curve. Drag it, turn the wheel over it, or use the keys.
import QtQuick
import QtQuick.Controls as Controls
import org.kde.kirigami as Kirigami
import io.github.squigeffects

Item {
    id: handle

    required property int index
    readonly property var place: App.graph.points[index] ?? { "x": 0, "y": 0, "enabled": false, "selected": false }
    readonly property var band: App.equalizer.bands?.[index] ?? { "freq": 1000, "gain": 0, "q": 1 }
    readonly property bool pressed: mouse.pressed
    readonly property string values: [App.frequency(band.freq), App.decibels(band.gain), qsTr("Q %1").arg(App.number(band.q, 2))].join("  ")

    /// The keyboard goes to another band.
    signal moveOn(step: int)
    signal removed

    function nudge(knob: string, steps: real, fine: bool) {
        App.send("nudge", { "band": index, "knob": knob, "steps": steps, "fine": fine });
    }

    x: place.x
    y: place.y
    z: place.selected ? 2 : 1
    // One stop for the Tab key. Ctrl with the arrow keys goes from band to band.
    activeFocusOnTab: place.selected || index === 0 && (App.equalizer.selected ?? null) === null
    onActiveFocusChanged: if (activeFocus) App.send("selectBand", { "band": index })
    Accessible.role: Accessible.Slider
    Accessible.name: qsTr("Band %1").arg(index + 1)
    Accessible.description: values

    Keys.onPressed: event => {
        const fine = (event.modifiers & Qt.ShiftModifier) !== 0;
        const jump = (event.modifiers & Qt.ControlModifier) !== 0;
        event.accepted = true;
        switch (event.key) {
        case Qt.Key_Left:
        case Qt.Key_Right:
            const step = event.key === Qt.Key_Right ? 1 : -1;
            jump ? moveOn(step) : nudge("freq", step, fine);
            break;
        case Qt.Key_Up:
        case Qt.Key_Down:
            nudge("gain", event.key === Qt.Key_Up ? 1 : -1, fine);
            break;
        case Qt.Key_PageUp:
        case Qt.Key_PageDown:
            nudge("q", event.key === Qt.Key_PageUp ? 1 : -1, fine);
            break;
        case Qt.Key_Delete:
            removed();
            break;
        default:
            event.accepted = false;
        }
    }

    Rectangle {
        id: circle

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
    }
    Rectangle {
        anchors.centerIn: parent
        visible: handle.activeFocus
        width: circle.width + Kirigami.Units.smallSpacing * 2
        height: width
        radius: width / 2
        color: "transparent"
        border {
            width: 1
            color: Kirigami.Theme.focusColor
        }
    }

    MouseArea {
        id: mouse

        // Where the band is meant to be. With Shift it is slower than the pointer.
        property point wanted
        property point last

        function place(event: var): point {
            return mapToItem(handle.parent, event.x, event.y);
        }

        // Larger than what is visible, so that it is easy to hit.
        anchors.centerIn: parent
        width: circle.width + Kirigami.Units.smallSpacing * 2
        height: width
        cursorShape: pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor
        preventStealing: true
        onPressed: event => {
            App.gesture += 1;
            last = place(event);
            wanted = Qt.point(handle.place.x, handle.place.y);
            handle.forceActiveFocus(Qt.MouseFocusReason);
        }
        onPositionChanged: event => {
            const now = place(event);
            const speed = event.modifiers & Qt.ShiftModifier ? 0.1 : 1;
            const area = App.graph.area;
            wanted = Qt.point(Math.max(area[0], Math.min(area[0] + area[2], wanted.x + (now.x - last.x) * speed)), Math.max(area[1], Math.min(area[1] + area[3], wanted.y + (now.y - last.y) * speed)));
            last = now;
            App.send("dragBand", { "band": handle.index, "x": wanted.x, "y": wanted.y, "gesture": App.gesture });
        }

        WheelHandler {
            acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
            onWheel: event => {
                // Shift turns the wheel sideways on some systems.
                const turn = event.angleDelta.y !== 0 ? event.angleDelta.y : event.angleDelta.x;
                handle.nudge("q", turn / 120, (event.modifiers & Qt.ShiftModifier) !== 0);
            }
        }
    }

    Kirigami.ShadowedRectangle {
        readonly property bool above: handle.y > height + circle.height * 1.5

        visible: mouse.pressed || handle.activeFocus
        x: Math.max(-handle.x, Math.min((handle.parent?.width ?? 0) - handle.x - width, -width / 2))
        y: above ? -height - circle.height : circle.height
        width: label.implicitWidth + Kirigami.Units.largeSpacing * 2
        height: label.implicitHeight + Kirigami.Units.smallSpacing * 2
        radius: Kirigami.Units.cornerRadius
        color: Qt.alpha(Kirigami.Theme.backgroundColor, 0.9)
        border {
            width: 1
            color: Qt.alpha(Kirigami.Theme.textColor, 0.2)
        }

        Controls.Label {
            id: label

            anchors.centerIn: parent
            text: handle.values
            font: Kirigami.Theme.smallFont
        }
    }
}
