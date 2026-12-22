// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import io.github.squigeffects

RowLayout {
    id: bar

    readonly property var graph: App.graph

    spacing: Kirigami.Units.smallSpacing

    Repeater {
        model: [
            { "zoom": "full", "text": qsTr("Full") },
            { "zoom": "bass", "text": qsTr("Bass") },
            { "zoom": "mids", "text": qsTr("Mids") },
            { "zoom": "treble", "text": qsTr("Treble") }
        ]

        Controls.ToolButton {
            required property var modelData

            text: modelData.text
            checkable: true
            autoExclusive: true
            checked: bar.graph.zoom === modelData.zoom
            onClicked: App.send("zoom", { "zoom": modelData.zoom })
            Accessible.description: qsTr("Part of the frequency range to show")
        }
    }

    Item {
        Layout.fillWidth: true
    }

    Controls.ToolButton {
        visible: bar.graph.baseline !== null
        Layout.maximumWidth: Kirigami.Units.gridUnit * 12
        icon.name: "edit-clear-symbolic"
        text: qsTr("Baseline: %1").arg(App.label(bar.graph.baseline ?? ""))
        onClicked: App.send("baseline")

        Controls.ToolTip.visible: hovered
        Controls.ToolTip.text: qsTr("Stop using this curve as a baseline")
    }

    RowButton {
        enabled: bar.graph.lines.length > 0
        icon.name: "document-export-symbolic"
        text: qsTr("Export the graph as an image")
        onClicked: imageDialog.start()

        ImageDialog {
            id: imageDialog
        }
    }

    Controls.ToolButton {
        id: settings

        icon.name: "view-list-details-symbolic"
        text: qsTr("Display")
        checkable: true
        checked: popup.visible
        onClicked: popup.visible ? popup.close() : popup.open()
        Accessible.description: qsTr("Scale, normalisation, smoothing, names and preference bounds")

        Controls.Popup {
            id: popup

            x: parent.width - width
            y: parent.height
            focus: true
            closePolicy: Controls.Popup.CloseOnEscape | Controls.Popup.CloseOnPressOutsideParent

            Kirigami.FormLayout {
                Controls.ComboBox {
                    readonly property list<string> scales: ["", "20", "30", "40", "50", "crin"]

                    Kirigami.FormData.label: qsTr("Height:")
                    Accessible.name: qsTr("Height")
                    model: [qsTr("As the repo"), ...["20", "30", "40", "50"].map(db => qsTr("%1 dB").arg(db)), qsTr("Crinacle")]
                    currentIndex: bar.graph.ownScale ? scales.indexOf(bar.graph.scale) : 0
                    onActivated: index => App.send("scale", { "scale": index === 0 ? null : scales[index] })
                }
                Controls.ComboBox {
                    readonly property list<string> modes: ["repo", "db", "hz"]

                    Kirigami.FormData.label: qsTr("Normalise:")
                    Accessible.name: qsTr("Normalise")
                    model: [qsTr("As the repo"), qsTr("Equal loudness"), qsTr("At a frequency")]
                    currentIndex: bar.graph.normalization.own ? modes.indexOf(bar.graph.normalization.mode) : 0
                    onActivated: index => App.send("normalization", { "mode": modes[index] })
                }
                NumberBox {
                    readonly property bool loudness: bar.graph.normalization.mode === "db"

                    enabled: bar.graph.normalization.own
                    number: bar.graph.normalization.value
                    low: loudness ? 0 : 20
                    high: loudness ? 100 : 20000
                    unit: loudness ? qsTr("dB") : qsTr("Hz")
                    Accessible.name: qsTr("Level or frequency for normalising")
                    onEdited: number => App.send("normalization", { "mode": bar.graph.normalization.mode, "value": number })
                }
                NumberBox {
                    Kirigami.FormData.label: qsTr("Smoothing:")
                    Accessible.name: qsTr("Smoothing")
                    number: bar.graph.smoothing
                    low: 0
                    high: 20
                    step: 0.5
                    decimals: 1
                    onEdited: number => App.send("smoothing", { "level": number })
                }
                Controls.CheckBox {
                    text: qsTr("Names on the curves")
                    checked: bar.graph.labels
                    onToggled: {
                        App.send("labels", { "on": checked });
                        checked = Qt.binding(() => bar.graph.labels);
                    }
                }
                Controls.CheckBox {
                    visible: bar.graph.hasBounds
                    text: qsTr("Preference bounds")
                    checked: bar.graph.bounds
                    onToggled: {
                        App.send("bounds", { "on": checked });
                        checked = Qt.binding(() => bar.graph.bounds);
                    }

                    Controls.ToolTip.visible: hovered
                    Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
                    Controls.ToolTip.text: qsTr("The range of sound that most people like")
                }
            }
        }
    }
}
