// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import io.github.squigeffects

Kirigami.Dialog {
    id: dialog

    readonly property var eq: App.equalizer
    /// Starts with the limits in the preferences and keeps changes while the app runs.
    property var limits: App.preferences.autoeq
    readonly property bool searching: eq.searching ?? false
    readonly property bool replaces: (eq.bands ?? []).some(band => band.gain !== 0)

    function change(name: string, index: int, value: real) {
        const changed = JSON.parse(JSON.stringify(limits));
        if (index < 0)
            changed[name] = value;
        else
            changed[name][index] = value;
        limits = changed;
    }

    title: qsTr("AutoEQ")
    preferredWidth: Kirigami.Units.gridUnit * 26
    padding: Kirigami.Units.largeSpacing
    standardButtons: Kirigami.Dialog.NoButton
    closePolicy: Controls.Popup.CloseOnEscape
    onClosed: if (searching) App.send("cancelAutoEq")
    // The search is over, and the graph shows its result.
    onSearchingChanged: if (!searching) close()
    customFooterActions: [
        Kirigami.Action {
            icon.name: "dialog-cancel-symbolic"
            text: qsTr("Cancel")
            onTriggered: dialog.close()
        },
        Kirigami.Action {
            icon.name: "tools-wizard-symbolic"
            text: dialog.replaces ? qsTr("Replace Bands") : qsTr("Run")
            enabled: !dialog.searching && (dialog.eq.canSearch ?? false)
            onTriggered: App.send("autoEq", { "limits": dialog.limits })
        }
    ]

    component Range: RowLayout {
        id: range

        required property string name
        property real low
        property real high
        property real step: 1
        property int decimals: 0
        property string unit
        required property string from
        required property string to

        Layout.fillWidth: true
        enabled: !dialog.searching

        NumberBox {
            Layout.fillWidth: true
            low: range.low
            high: range.high
            step: range.step
            decimals: range.decimals
            unit: range.unit
            number: dialog.limits[range.name][0]
            Accessible.name: range.from
            onEdited: number => dialog.change(range.name, 0, number)
        }
        Controls.Label {
            text: "–"
        }
        NumberBox {
            Layout.fillWidth: true
            low: range.low
            high: range.high
            step: range.step
            decimals: range.decimals
            unit: range.unit
            number: dialog.limits[range.name][1]
            Accessible.name: range.to
            onEdited: number => dialog.change(range.name, 1, number)
        }
    }

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        GridLayout {
            Layout.fillWidth: true
            columns: 2
            columnSpacing: Kirigami.Units.largeSpacing
            rowSpacing: Kirigami.Units.largeSpacing

            Controls.Label {
                text: qsTr("Target")
            }
            Controls.ComboBox {
                Layout.fillWidth: true
                enabled: !dialog.searching
                model: [qsTr("None"), ...(dialog.eq.targets ?? [])]
                currentIndex: (dialog.eq.targets ?? []).indexOf(dialog.eq.target ?? "") + 1
                Accessible.name: qsTr("Target")
                onActivated: index => App.send("equalizerTarget", { "name": index === 0 ? "" : dialog.eq.targets[index - 1] })
            }
            Controls.Label {
                text: qsTr("Bands")
            }
            NumberBox {
                enabled: !dialog.searching
                low: 1
                high: dialog.eq.maxBands
                number: dialog.limits.bands
                Accessible.name: qsTr("Number of bands")
                onEdited: number => dialog.change("bands", -1, number)
            }
            Controls.Label {
                text: qsTr("Frequency")
            }
            Range {
                name: "freq"
                low: 20
                high: 20000
                unit: qsTr("Hz")
                from: qsTr("Lowest frequency")
                to: qsTr("Highest frequency")
            }
            Controls.Label {
                text: qsTr("Gain")
            }
            Range {
                name: "gain"
                low: -20
                high: 20
                step: 0.5
                decimals: 1
                unit: qsTr("dB")
                from: qsTr("Lowest gain")
                to: qsTr("Highest gain")
            }
            Controls.Label {
                text: qsTr("Quality")
            }
            Range {
                name: "q"
                low: 0.1
                high: 5
                step: 0.1
                decimals: 1
                from: qsTr("Lowest Q")
                to: qsTr("Highest Q")
            }
        }
        Kirigami.InlineMessage {
            Layout.fillWidth: true
            visible: !dialog.searching && !(dialog.eq.canSearch ?? false)
            text: (dialog.eq.target ?? "") === "" ? qsTr("Choose a target first.") : qsTr("The measurement or the target is not available.")
        }
        Kirigami.InlineMessage {
            Layout.fillWidth: true
            visible: dialog.replaces && !dialog.searching && (dialog.eq.canSearch ?? false)
            type: Kirigami.MessageType.Warning
            text: qsTr("This replaces the bands of your EQ. You can undo it.")
        }
        RowLayout {
            visible: dialog.searching

            Controls.BusyIndicator {
                running: dialog.searching
            }
            Controls.Label {
                Layout.fillWidth: true
                text: qsTr("Looking for the best bands…")
            }
        }
    }
}
