// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import io.github.squigeffects

Controls.ScrollView {
    id: page

    /// The row under the pointer.
    property int hoveredKey: -1

    contentWidth: availableWidth

    CurveFile {
        id: curveFile
    }

    ColumnLayout {
        width: page.availableWidth
        spacing: Kirigami.Units.largeSpacing

        Card {
            Layout.fillWidth: true
            Layout.margins: Kirigami.Units.largeSpacing
            Layout.bottomMargin: 0
            title: qsTr("On the Graph")
            tools: Controls.ToolButton {
                visible: App.curves.canAverage
                icon.name: "office-chart-line-symbolic"
                text: qsTr("Average")
                checkable: true
                checked: App.curves.average
                onClicked: {
                    // The name of the curve.
                    App.send("average", App.curves.average ? {} : { "name": qsTr("Average") });
                    checked = Qt.binding(() => App.curves.average);
                }

                Controls.ToolTip.visible: hovered
                Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
                Controls.ToolTip.text: qsTr("Show the average of all headphones on the graph")
            }

            Controls.Label {
                Layout.fillWidth: true
                Layout.margins: Kirigami.Units.largeSpacing
                visible: App.curves.rows.length === 0
                text: qsTr("Click a model in the list to show it. Hold Ctrl or press + to compare several.")
                wrapMode: Text.Wrap
                color: Kirigami.Theme.disabledTextColor
            }
            Repeater {
                model: App.curves.rows.length

                ColumnLayout {
                    id: entry

                    required property int index

                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    Kirigami.Separator {
                        Layout.fillWidth: true
                        visible: entry.index > 0
                        opacity: 0.5
                    }
                    CurveRow {
                        Layout.fillWidth: true
                        index: entry.index
                        onHoveredChanged: page.hoveredKey = hovered ? row.key : -1
                        onSave: curveFile.start(row)
                    }
                }
            }
        }

        Card {
            Layout.fillWidth: true
            Layout.margins: Kirigami.Units.largeSpacing
            Layout.topMargin: 0
            title: qsTr("Targets")
            visible: App.targets.groups.length > 0

            Repeater {
                model: App.targets.groups.length

                RowLayout {
                    id: group

                    required property int index
                    readonly property var entry: App.targets.groups[index] ?? { "name": "", "targets": [] }

                    Layout.fillWidth: true
                    Layout.leftMargin: Kirigami.Units.largeSpacing
                    Layout.rightMargin: Kirigami.Units.largeSpacing
                    spacing: Kirigami.Units.smallSpacing

                    Controls.Label {
                        Layout.alignment: Qt.AlignTop
                        Layout.preferredWidth: Kirigami.Units.gridUnit * 6
                        Layout.topMargin: Kirigami.Units.smallSpacing
                        text: group.entry.name
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        color: Kirigami.Theme.disabledTextColor
                    }
                    Flow {
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing

                        Repeater {
                            model: group.entry.targets.length

                            Controls.Button {
                                required property int index
                                readonly property var target: group.entry.targets[index] ?? { "name": "", "shown": false }

                                icon.name: checked ? "checkmark" : ""
                                text: App.label(target.name)
                                Accessible.name: target.name
                                checkable: true
                                checked: target.shown
                                onClicked: App.send("toggleTarget", { "name": target.name })
                                onToggled: checked = Qt.binding(() => target.shown)
                            }
                        }
                    }
                }
            }
            Adjustments {
                Layout.fillWidth: true
                Layout.leftMargin: Kirigami.Units.largeSpacing
                Layout.rightMargin: Kirigami.Units.largeSpacing
                visible: active || App.targets.adjustable.length > 0
            }
            Controls.Label {
                Layout.fillWidth: true
                Layout.margins: Kirigami.Units.largeSpacing
                visible: App.targets.rig !== null
                text: qsTr("Measured with: %1").arg(App.targets.rig ?? "")
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                font: Kirigami.Theme.smallFont
                color: Kirigami.Theme.disabledTextColor
            }
        }

        Item {
            Layout.fillHeight: true
        }
    }
}
