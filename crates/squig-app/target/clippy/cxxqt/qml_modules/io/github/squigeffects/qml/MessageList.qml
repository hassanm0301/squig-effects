// SPDX-License-Identifier: GPL-3.0-or-later
// Messages at the bottom of the window, as in EasyEffects.
pragma ComponentBehavior: Bound
import QtQuick
import org.kde.kirigami as Kirigami
import io.github.squigeffects

Column {
    id: list

    spacing: Kirigami.Units.smallSpacing

    Repeater {
        model: App.status.messages.length

        Kirigami.InlineMessage {
            id: message

            required property int index
            readonly property var entry: App.status.messages[index] ?? { "id": 0, "tone": "info", "text": "" }
            readonly property int number: entry.id
            readonly property bool isError: entry.tone === "error"

            width: list.width
            visible: true
            showCloseButton: true
            type: isError ? Kirigami.MessageType.Error : entry.tone === "good" ? Kirigami.MessageType.Positive : Kirigami.MessageType.Information
            text: [App.sentence(entry), App.sentence(entry.detail)].filter(part => part !== "").join(" ")
            actions: entry.button ? [button] : []
            onNumberChanged: hide.restart()
            // The button hides the message only for itself. It has to be gone for good.
            onVisibleChanged: if (!visible) Qt.callLater(close)

            function close() {
                App.send("dismiss", { "id": number });
                visible = true;
            }

            Kirigami.Action {
                id: button
                text: message.entry.button ? qsTranslate("Messages", message.entry.button) : ""
                onTriggered: App.send("messageButton", { "id": message.number })
            }
            Timer {
                id: hide
                interval: message.entry.button ? 10000 : 5000
                running: !message.isError
                onTriggered: App.send("dismiss", { "id": message.number })
            }
        }
    }
}
