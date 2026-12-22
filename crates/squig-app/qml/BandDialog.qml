// SPDX-License-Identifier: GPL-3.0-or-later
// After EqualizerBandMenu of EasyEffects (GPL-3.0-or-later, Wellington Wallace).
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import io.github.squigeffects

Kirigami.Dialog {
    id: dialog

    property int index: 0
    readonly property var band: App.equalizer.bands?.[index] ?? { "enabled": true, "type": "PK", "freq": 1000, "gain": 0, "q": 1 }

    function show(band: int) {
        index = band;
        App.send("selectBand", { "band": band });
        open();
    }

    function change(values: var) {
        App.send("changeBand", Object.assign({ "band": dialog.index }, values));
    }

    title: qsTr("Band %1").arg(index + 1)
    padding: Kirigami.Units.largeSpacing
    standardButtons: Kirigami.Dialog.NoButton
    customFooterActions: [
        Kirigami.Action {
            icon.name: "edit-delete-symbolic"
            text: qsTr("Remove")
            enabled: (App.equalizer.bands?.length ?? 0) > 1
            onTriggered: {
                dialog.close();
                App.send("removeBand", { "band": dialog.index });
            }
        }
    ]

    component Reset: Controls.Button {
        icon.name: "edit-reset-symbolic"
        display: Controls.Button.IconOnly

        Controls.ToolTip.visible: hovered
        Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
        Controls.ToolTip.text: text
    }

    GridLayout {
        columns: 3
        columnSpacing: Kirigami.Units.largeSpacing
        rowSpacing: Kirigami.Units.largeSpacing

        Controls.Label {
            text: qsTr("Type")
        }
        Controls.ComboBox {
            readonly property list<string> kinds: ["PK", "LSQ", "HSQ"]

            Layout.columnSpan: 2
            Layout.fillWidth: true
            model: [qsTr("Peak"), qsTr("Low shelf"), qsTr("High shelf")]
            currentIndex: kinds.indexOf(dialog.band.type)
            Accessible.name: qsTr("Type")
            onActivated: index => dialog.change({ "type": kinds[index] })
        }

        Controls.Label {
            text: qsTr("Frequency")
        }
        NumberBox {
            Layout.preferredWidth: Kirigami.Units.gridUnit * 10
            low: 20
            high: 20000
            unit: qsTr("Hz")
            number: dialog.band.freq
            decimals: dialog.band.freq < 100 ? 1 : 0
            Accessible.name: qsTr("Frequency")
            onEdited: number => dialog.change({ "freq": number })
        }
        Reset {
            text: qsTr("Reset the frequency")
            onClicked: dialog.change({ "freq": 1000 })
        }

        Controls.Label {
            text: qsTr("Gain")
        }
        NumberBox {
            Layout.preferredWidth: Kirigami.Units.gridUnit * 10
            low: -36
            high: 36
            step: 0.1
            decimals: 1
            unit: qsTr("dB")
            number: dialog.band.gain
            Accessible.name: qsTr("Gain")
            onEdited: number => dialog.change({ "gain": number })
        }
        Reset {
            text: qsTr("Reset the gain")
            onClicked: dialog.change({ "gain": 0 })
        }

        Controls.Label {
            text: qsTr("Quality")
        }
        NumberBox {
            Layout.preferredWidth: Kirigami.Units.gridUnit * 10
            low: 0.05
            high: 100
            step: 0.05
            decimals: 2
            number: dialog.band.q
            Accessible.name: qsTr("Quality")
            onEdited: number => dialog.change({ "q": number })
        }
        Reset {
            text: qsTr("Reset the quality")
            onClicked: dialog.change({ "q": 1 })
        }

        Controls.Label {
            text: qsTr("Enabled")
        }
        Controls.Switch {
            Layout.columnSpan: 2
            checked: dialog.band.enabled
            Accessible.name: qsTr("Enabled")
            onToggled: {
                dialog.change({ "enabled": checked });
                checked = Qt.binding(() => dialog.band.enabled);
            }
        }
    }
}
