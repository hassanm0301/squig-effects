// SPDX-License-Identifier: GPL-3.0-or-later
// After EqualizerBand of EasyEffects (GPL-3.0-or-later, Wellington Wallace).
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import io.github.squigeffects

Controls.ItemDelegate {
    id: delegate

    required property int index
    readonly property var band: App.equalizer.bands?.[index] ?? { "enabled": true, "type": "PK", "freq": 1000, "gain": 0, "q": 1 }
    readonly property bool selected: App.equalizer.selected === index

    signal editRequested

    function change(values: var) {
        App.send("changeBand", Object.assign({ "band": delegate.index }, values));
    }

    down: false
    hoverEnabled: false
    width: Kirigami.Units.gridUnit * 4.4
    // The desktop style leaves more space below the last entry of a list.
    topPadding: 0
    bottomPadding: 0
    leftPadding: 0
    rightPadding: 0
    onClicked: App.send("selectBand", { "band": index })
    Accessible.name: qsTr("Band %1").arg(index + 1)

    background: Rectangle {
        radius: Kirigami.Units.cornerRadius
        color: Qt.alpha(Kirigami.Theme.highlightColor, delegate.selected ? 0.2 : 0)
        border {
            width: delegate.visualFocus ? 1 : 0
            color: Kirigami.Theme.focusColor
        }
    }
    contentItem: ColumnLayout {
        spacing: Kirigami.Units.smallSpacing / 2

        Controls.Label {
            Layout.alignment: Qt.AlignHCenter
            text: delegate.index + 1
            enabled: delegate.band.enabled
        }
        Controls.Button {
            Layout.alignment: Qt.AlignHCenter
            icon.name: "emblem-system-symbolic"
            text: qsTr("Settings of band %1").arg(delegate.index + 1)
            display: Controls.Button.IconOnly
            onClicked: delegate.editRequested()
        }
        Controls.Label {
            Layout.alignment: Qt.AlignHCenter
            text: App.frequency(delegate.band.freq)
            enabled: delegate.band.enabled
        }
        Controls.Label {
            Layout.alignment: Qt.AlignHCenter
            text: delegate.band.type === "PK" ? qsTr("Q %1").arg(App.number(delegate.band.q, 2)) : delegate.band.type === "LSQ" ? qsTr("Low shelf") : qsTr("High shelf")
            font: Kirigami.Theme.smallFont
            enabled: delegate.band.enabled
        }
        Controls.Slider {
            id: slider

            Layout.alignment: Qt.AlignHCenter
            Layout.fillHeight: true
            orientation: Qt.Vertical
            from: -20
            to: 20
            stepSize: 0.1
            value: delegate.band.gain
            enabled: delegate.band.enabled
            Accessible.name: qsTr("Gain of band %1").arg(delegate.index + 1)
            onPressedChanged: if (pressed) {
                App.gesture += 1;
                App.send("selectBand", { "band": delegate.index });
            }
            onMoved: delegate.change({ "gain": value, "gesture": pressed ? App.gesture : null })
            Keys.onPressed: event => {
                if (event.key === Qt.Key_PageUp || event.key === Qt.Key_PageDown) {
                    delegate.change({ "gain": Math.max(from, Math.min(to, delegate.band.gain + (event.key === Qt.Key_PageUp ? 1 : -1))) });
                    event.accepted = true;
                }
            }

            TapHandler {
                acceptedButtons: Qt.LeftButton
                onDoubleTapped: delegate.change({ "gain": 0 })
            }
        }
        Controls.Label {
            Layout.alignment: Qt.AlignHCenter
            text: App.number(delegate.band.gain, 1)
            enabled: delegate.band.enabled
        }
    }
}
