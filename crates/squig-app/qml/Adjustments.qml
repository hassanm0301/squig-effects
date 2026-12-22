// SPDX-License-Identifier: GPL-3.0-or-later
// Tilt, bass and other changes of a target, as far as the site offers them.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import io.github.squigeffects

RowLayout {
    id: row

    readonly property var adjust: App.targets.adjust ?? { "key": -1, "targets": [], "controls": [], "presets": [], "preset": null, "isPlain": true, "baseline": false }
    readonly property bool active: App.targets.adjust !== null
    /// Sites name their controls in English.
    readonly property var names: ({
            "tilt": qsTr("Tilt"),
            "bass": qsTr("Bass"),
            "ear": qsTr("Ear"),
            "treble": qsTr("Treble")
        })

    function change(action: string, values: var) {
        App.send(action, Object.assign({ "key": row.adjust.key }, values));
    }

    spacing: Kirigami.Units.smallSpacing

    Controls.Label {
        Layout.alignment: Qt.AlignTop
        Layout.preferredWidth: Kirigami.Units.gridUnit * 6
        Layout.topMargin: Kirigami.Units.smallSpacing
        text: qsTr("Adjust")
        color: Kirigami.Theme.disabledTextColor
    }

    Controls.Label {
        Layout.fillWidth: true
        Layout.topMargin: Kirigami.Units.smallSpacing
        visible: !row.active
        text: qsTr("Choose one of these to change its tilt, bass or treble: %1").arg(App.targets.adjustable.join(", "))
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        color: Kirigami.Theme.disabledTextColor
    }

    Flow {
        Layout.fillWidth: true
        visible: row.active
        spacing: Kirigami.Units.smallSpacing

        Controls.ComboBox {
            visible: row.adjust.targets.length > 1
            model: row.adjust.targets.map(target => target.name)
            currentIndex: row.adjust.targets.findIndex(target => target.key === row.adjust.key)
            Accessible.name: qsTr("Target to adjust")
            onActivated: index => App.send("adjustTarget", { "key": row.adjust.targets[index].key })
        }

        Repeater {
            model: row.adjust.controls.length

            RowLayout {
                id: entry

                required property int index
                readonly property var control: row.adjust.controls[index] ?? { "id": "", "name": "", "tilt": false, "value": 0, "limit": 0 }
                readonly property string name: row.names[control.id] ?? control.name

                spacing: Kirigami.Units.smallSpacing

                Controls.Label {
                    text: entry.name
                    textFormat: Text.PlainText
                }
                NumberBox {
                    implicitWidth: Kirigami.Units.gridUnit * (entry.control.tilt ? 6.5 : 5)
                    number: entry.control.value
                    low: -entry.control.limit
                    high: entry.control.limit
                    step: entry.control.tilt ? 0.1 : 0.5
                    pageSteps: entry.control.tilt ? 5 : 2
                    decimals: 1
                    unit: entry.control.tilt ? qsTr("dB/oct") : qsTr("dB")
                    Accessible.name: qsTr("%1 of the target").arg(entry.name)
                    onEdited: number => row.change("adjust", { "id": entry.control.id, "value": number })
                }
            }
        }

        Controls.ComboBox {
            visible: row.adjust.presets.length > 0
            width: Math.min(implicitWidth, Kirigami.Units.gridUnit * 14)
            model: row.adjust.presets
            currentIndex: row.adjust.preset ?? -1
            displayText: currentIndex < 0 ? qsTr("Presets") : currentText
            Accessible.name: qsTr("Preset for the target")
            onActivated: index => {
                row.change("adjustPreset", { "name": row.adjust.presets[index] });
                currentIndex = Qt.binding(() => row.adjust.preset ?? -1);
            }
        }
        RowButton {
            icon.name: "format-align-vertical-center"
            text: qsTr("Use the target without its adjustments as a baseline")
            checkable: true
            checked: row.adjust.baseline
            onClicked: row.change("plainBaseline")
            onToggled: checked = Qt.binding(() => row.adjust.baseline)
        }
        RowButton {
            enabled: !row.adjust.isPlain
            icon.name: "edit-reset-symbolic"
            text: qsTr("Remove the adjustments")
            onClicked: row.change("adjustPreset")
        }
    }
}
