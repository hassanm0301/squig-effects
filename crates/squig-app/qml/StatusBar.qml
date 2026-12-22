// SPDX-License-Identifier: GPL-3.0-or-later
// What EasyEffects is doing.
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import io.github.squigeffects

RowLayout {
    id: bar

    readonly property var effects: App.status.effects
    readonly property bool waiting: App.status.busy !== null || effects.state === "unknown"

    spacing: Kirigami.Units.smallSpacing

    Rectangle {
        implicitWidth: Kirigami.Units.smallSpacing * 2
        implicitHeight: implicitWidth
        Layout.leftMargin: Kirigami.Units.smallSpacing
        radius: width / 2
        color: bar.waiting ? Kirigami.Theme.disabledTextColor : !App.running ? Kirigami.Theme.negativeTextColor : App.status.previewing || bar.effects.bypassed ? Kirigami.Theme.neutralTextColor : Kirigami.Theme.positiveTextColor
        Accessible.ignored: true
    }
    Controls.Label {
        Layout.fillWidth: true
        Layout.minimumWidth: App.running ? Kirigami.Units.gridUnit * 4 : Math.min(implicitWidth, Kirigami.Units.gridUnit * 14)
        elide: Text.ElideRight
        textFormat: Text.PlainText
        text: {
            switch (App.status.busy) {
            case "applying":
                return qsTr("Applying…");
            case "restoring":
                return qsTr("Restoring…");
            case "preview":
                return qsTr("Starting live preview…");
            case "starting":
                return qsTr("Starting EasyEffects…");
            }
            switch (bar.effects.state) {
            case "missing":
                return qsTr("EasyEffects is not installed");
            case "flatpak":
                return qsTr("The Flatpak version of EasyEffects is not supported");
            case "tooOld":
                return qsTr("EasyEffects %1 is too old").arg(bar.effects.version);
            case "stopped":
                return qsTr("EasyEffects is not running");
            case "running":
                if (App.status.previewing)
                    return qsTr("Live preview");
                if (bar.effects.bypassed)
                    return qsTr("Effects are off");
                return bar.effects.preset === "" ? qsTr("EasyEffects %1").arg(bar.effects.version) : bar.effects.preset;
            }
            return qsTr("Looking for EasyEffects…");
        }

        HoverHandler {
            id: hover
        }
        Controls.ToolTip.visible: hover.hovered && Controls.ToolTip.text !== ""
        Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
        Controls.ToolTip.text: App.running ? [qsTr("EasyEffects %1").arg(bar.effects.version), bar.effects.preset ? qsTr("Active preset: %1").arg(bar.effects.preset) : ""].filter(part => part !== "").join("\n") : App.sentence(App.status.obstacle)
    }
    Controls.Button {
        visible: bar.effects.state === "stopped" && !bar.waiting
        icon.name: "media-playback-start-symbolic"
        text: qsTr("Start")
        onClicked: App.send("startEffects")
    }
    Controls.Button {
        visible: App.status.obstacle !== null && !bar.waiting
        icon.name: "globe"
        text: qsTr("Get EasyEffects")
        onClicked: App.openLink("https://github.com/wwmm/easyeffects#installation")
        Accessible.description: App.sentence(App.status.obstacle)
        Controls.ToolTip.visible: hovered
        Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
        Controls.ToolTip.text: App.sentence(App.status.obstacle)
    }
}
