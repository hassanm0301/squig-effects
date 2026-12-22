// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.Dialog {
    id: dialog

    required property var list

    title: qsTr("Shortcuts")
    preferredWidth: Kirigami.Units.gridUnit * 24
    padding: Kirigami.Units.largeSpacing
    standardButtons: Kirigami.Dialog.NoButton

    ColumnLayout {
        spacing: Kirigami.Units.smallSpacing

        Repeater {
            model: dialog.list

            RowLayout {
                id: row

                required property var modelData

                Layout.fillWidth: true

                Controls.Label {
                    Layout.fillWidth: true
                    text: row.modelData.text
                }
                Controls.Label {
                    text: row.modelData.keys.replace("Return", qsTr("Enter"))
                    font.bold: true
                }
            }
        }
    }
}
