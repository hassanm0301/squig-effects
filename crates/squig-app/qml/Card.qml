// SPDX-License-Identifier: GPL-3.0-or-later
// A titled group. Looks like the cards of EasyEffects, but follows the height of texts and buttons that wrap.
import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Rectangle {
    id: card

    property string title
    /// Buttons at the end of the title.
    property alias tools: tools.data
    default property alias content: column.data

    implicitHeight: column.implicitHeight + Kirigami.Units.largeSpacing * 2
    radius: Kirigami.Units.cornerRadius
    color: Kirigami.Theme.backgroundColor
    border {
        width: 1
        color: Kirigami.ColorUtils.linearInterpolation(Kirigami.Theme.backgroundColor, Kirigami.Theme.textColor, Kirigami.Theme.frameContrast)
    }
    Kirigami.Theme.inherit: false
    Kirigami.Theme.colorSet: Kirigami.Theme.View
    Accessible.role: Accessible.Grouping
    Accessible.name: title

    ColumnLayout {
        id: column

        anchors {
            left: parent.left
            right: parent.right
            top: parent.top
            topMargin: Kirigami.Units.largeSpacing
        }
        spacing: Kirigami.Units.smallSpacing

        RowLayout {
            Layout.leftMargin: Kirigami.Units.largeSpacing
            Layout.rightMargin: Kirigami.Units.largeSpacing
            visible: card.title !== ""

            Kirigami.Heading {
                Layout.fillWidth: true
                level: 2
                text: card.title
                elide: Text.ElideRight
            }
            RowLayout {
                id: tools

                // The card stays the same when a button appears.
                Layout.maximumHeight: Kirigami.Units.gridUnit * 1.4
            }
        }
    }
}
