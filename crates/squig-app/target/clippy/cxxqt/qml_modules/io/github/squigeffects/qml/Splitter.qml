// SPDX-License-Identifier: GPL-3.0-or-later
// A line that can be dragged to resize what is next to it.
import QtQuick
import org.kde.kirigami as Kirigami

Kirigami.Separator {
    id: splitter

    /// Whether dragging changes a height.
    property bool vertical: false
    /// Current size of the part before the line.
    property real size

    signal moved(size: real)

    activeFocusOnTab: true
    color: activeFocus || area.containsMouse || area.pressed ? Kirigami.Theme.highlightColor : Qt.alpha(Kirigami.Theme.textColor, 0.2)
    Accessible.role: Accessible.Separator
    Keys.onPressed: event => {
        const back = vertical ? Qt.Key_Up : Qt.Key_Left;
        const forth = vertical ? Qt.Key_Down : Qt.Key_Right;
        if (event.key === back || event.key === forth) {
            moved(size + (event.key === forth ? 1 : -1) * Kirigami.Units.gridUnit);
            event.accepted = true;
        }
    }

    MouseArea {
        id: area

        property real start: 0
        property real before: 0

        // The line is thin, so a few pixels next to it count as well.
        anchors.fill: parent
        anchors.margins: -Kirigami.Units.smallSpacing
        hoverEnabled: true
        preventStealing: true
        cursorShape: splitter.vertical ? Qt.SplitVCursor : Qt.SplitHCursor
        onPressed: mouse => {
            const place = mapToGlobal(mouse.x, mouse.y);
            start = splitter.vertical ? place.y : place.x;
            before = splitter.size;
        }
        onPositionChanged: mouse => {
            if (!pressed)
                return;
            const place = mapToGlobal(mouse.x, mouse.y);
            splitter.moved(before + (splitter.vertical ? place.y : place.x) - start);
        }
    }
}
