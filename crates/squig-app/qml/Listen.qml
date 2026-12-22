// SPDX-License-Identifier: GPL-3.0-or-later
// Plays a tone, noise or a file, to hear what the EQ does. The EQ itself comes from EasyEffects.
pragma ComponentBehavior: Bound
import QtCore
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import io.github.squigeffects

Card {
    id: panel

    readonly property var sound: App.sound
    /// Where the sound is now. Asked for while it plays.
    property var place: ({
            "frequency": sound.frequency,
            "position": 0,
            "duration": 0
        })
    readonly property list<string> kinds: ["tone", "noise", "file"]
    /// The tone moves by itself, so its slider follows.
    readonly property bool sweeping: sound.playing && sound.sweep
    readonly property real frequency: sweeping ? place.frequency : sound.frequency

    function time(seconds: real): string {
        const whole = Math.floor(seconds);
        return `${Math.floor(whole / 60)}:${`${whole % 60}`.padStart(2, "0")}`;
    }

    title: qsTr("Listen")

    Timer {
        interval: 80
        repeat: true
        running: panel.sound.playing && panel.visible
        onTriggered: {
            const place = Backend.soundPlace();
            if (place !== "")
                panel.place = JSON.parse(place);
        }
    }

    FileDialog {
        id: files

        title: qsTr("Choose an Audio File")
        currentFolder: StandardPaths.writableLocation(StandardPaths.MusicLocation)
        nameFilters: [qsTr("Audio files (*.flac *.mp3 *.ogg *.oga *.wav *.aiff *.aif)"), qsTr("All files (*)")]
        onAccepted: App.send("sound", { "kind": "file", "file": `${selectedFile}` })
    }

    GridLayout {
        Layout.fillWidth: true
        Layout.leftMargin: Kirigami.Units.largeSpacing
        Layout.rightMargin: Kirigami.Units.largeSpacing
        columns: panel.width > Kirigami.Units.gridUnit * 42 ? 2 : 1
        columnSpacing: Kirigami.Units.gridUnit * 2
        rowSpacing: Kirigami.Units.smallSpacing
        uniformCellWidths: true

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing

            Controls.Button {
                readonly property bool playing: panel.sound.playing

                Layout.preferredWidth: Kirigami.Units.gridUnit * 5
                enabled: playing || panel.sound.ready
                icon.name: playing ? "media-playback-stop-symbolic" : "media-playback-start-symbolic"
                text: playing ? qsTr("Stop") : qsTr("Play")
                onClicked: App.send(playing ? "stopSound" : "playSound")
            }
            Controls.ComboBox {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 7
                model: [qsTr("Tone"), qsTr("Pink noise"), qsTr("Audio file")]
                currentIndex: panel.kinds.indexOf(panel.sound.kind)
                Accessible.name: qsTr("Sound")
                onActivated: index => {
                    App.send("sound", { "kind": panel.kinds[index] });
                    if (panel.kinds[index] === "file" && panel.sound.file === null)
                        files.open();
                }
            }
            Controls.Switch {
                visible: panel.sound.kind === "tone"
                text: qsTr("Sweep")
                checked: panel.sound.sweep
                onToggled: {
                    App.send("tone", { "sweep": checked });
                    checked = Qt.binding(() => panel.sound.sweep);
                }

                Controls.ToolTip.visible: hovered
                Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
                Controls.ToolTip.text: qsTr("Move the tone up and down between both frequencies")
            }
            Controls.Button {
                Layout.fillWidth: true
                visible: panel.sound.kind === "file"
                icon.name: "document-open-symbolic"
                text: panel.sound.file === null ? qsTr("Choose…") : App.label(panel.sound.file)
                Accessible.name: qsTr("Choose an audio file")
                onClicked: files.open()
            }
            Item {
                Layout.fillWidth: true
                visible: panel.sound.kind !== "file"
            }
        }

        RowLayout {
            Layout.fillWidth: true
            visible: panel.sound.kind === "tone"
            spacing: Kirigami.Units.smallSpacing

            NumberBox {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 5.5
                low: 20
                high: 20000
                step: 10
                unit: qsTr("Hz")
                number: panel.sound.from
                Accessible.name: qsTr("Lowest frequency")
                onEdited: number => App.send("tone", { "from": number })
            }
            Controls.Slider {
                // Equal steps in pitch, as on the graph.
                readonly property real span: Math.log2(panel.sound.to / panel.sound.from)

                Layout.fillWidth: true
                enabled: span > 0
                value: span > 0 ? Math.log2(panel.frequency / panel.sound.from) / span : 0
                Accessible.name: qsTr("Frequency of the tone")
                onMoved: {
                    App.send("tone", { "frequency": Math.round(panel.sound.from * Math.pow(2, value * span)) });
                    value = Qt.binding(() => span > 0 ? Math.log2(panel.frequency / panel.sound.from) / span : 0);
                }
            }
            NumberBox {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 5.5
                low: 20
                high: 20000
                step: 100
                unit: qsTr("Hz")
                number: panel.sound.to
                Accessible.name: qsTr("Highest frequency")
                onEdited: number => App.send("tone", { "to": number })
            }
            Controls.Label {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 4
                horizontalAlignment: Text.AlignRight
                text: App.frequency(Math.round(panel.frequency))
            }
        }
        RowLayout {
            Layout.fillWidth: true
            visible: panel.sound.kind === "file"
            enabled: panel.sound.playing && panel.place.duration > 0
            spacing: Kirigami.Units.smallSpacing

            Controls.Slider {
                id: position

                Layout.fillWidth: true
                to: Math.max(1, panel.place.duration)
                stepSize: 5
                snapMode: Controls.Slider.NoSnap
                value: panel.sound.playing ? panel.place.position : 0
                Accessible.name: qsTr("Position")
                // The file goes on when the handle is let go.
                onPressedChanged: if (!pressed)
                    go()
                onMoved: if (!pressed)
                    go()

                function go() {
                    App.send("seekSound", { "seconds": value });
                    value = Qt.binding(() => panel.sound.playing ? panel.place.position : 0);
                }
            }
            Controls.Label {
                Layout.minimumWidth: Kirigami.Units.gridUnit * 5
                horizontalAlignment: Text.AlignRight
                text: panel.sound.playing ? qsTr("%1 of %2").arg(panel.time(position.pressed ? position.value : panel.place.position)).arg(panel.time(panel.place.duration)) : ""
            }
        }
        Item {
            visible: panel.sound.kind === "noise" && parent.columns === 2
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing

            Controls.Label {
                text: qsTr("Volume")
            }
            Controls.Slider {
                Layout.fillWidth: true
                to: 100
                stepSize: 0.5
                snapMode: Controls.Slider.SnapAlways
                value: panel.sound.volume * 100
                Accessible.name: qsTr("Volume")
                onMoved: App.send("soundLevel", { "volume": value / 100 })
            }
            Controls.Label {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 3
                horizontalAlignment: Text.AlignRight
                text: qsTr("%1 %").arg(App.number(panel.sound.volume * 100, 1))
            }
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing

            Controls.Label {
                text: qsTr("Left")
            }
            Controls.Slider {
                Layout.fillWidth: true
                from: -10
                to: 10
                stepSize: 0.1
                snapMode: Controls.Slider.SnapAlways
                value: panel.sound.balance
                Accessible.name: qsTr("Channel balance")
                onMoved: App.send("soundLevel", { "balance": Math.abs(value) < 0.3 ? 0 : value })

                Controls.ToolTip.visible: hovered
                Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
                Controls.ToolTip.text: qsTr("Makes one side quieter, to compare left and right")
            }
            Controls.Label {
                text: qsTr("Right")
            }
            Controls.Label {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 4
                horizontalAlignment: Text.AlignRight
                text: App.decibels(Math.abs(panel.sound.balance))
            }
        }
    }
    Controls.Label {
        Layout.fillWidth: true
        Layout.leftMargin: Kirigami.Units.largeSpacing
        Layout.rightMargin: Kirigami.Units.largeSpacing
        visible: !App.status.previewing
        text: qsTr("You hear the effects that are active in EasyEffects now. Turn on Live Preview to hear this EQ.")
        wrapMode: Text.Wrap
        font: Kirigami.Theme.smallFont
        color: Kirigami.Theme.disabledTextColor
    }
}
