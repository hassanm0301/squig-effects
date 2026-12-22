// SPDX-License-Identifier: GPL-3.0-or-later
// Shown when the app or the computer crashed during a live preview.
import QtQuick
import QtQuick.Controls as Controls
import org.kde.kirigami as Kirigami
import io.github.squigeffects

Kirigami.PromptDialog {
    id: dialog

    readonly property var backup: App.status.interrupted
    readonly property string time: backup ? new Date(backup.time).toLocaleString(Qt.locale(), Locale.ShortFormat) : ""

    title: qsTr("Bring Back Your Effects?")
    subtitle: qsTr("The last live preview did not end properly, so EasyEffects may still use its EQ. Your own effects were saved on %1.").arg(time) + (App.running ? "" : " " + qsTr("EasyEffects will be started."))
    standardButtons: Kirigami.Dialog.NoButton
    closePolicy: Controls.Popup.NoAutoClose
    showCloseButton: false
    onBackupChanged: backup ? open() : close()
    Component.onCompleted: if (backup) open()
    customFooterActions: [
        Kirigami.Action {
            icon.name: "edit-undo-symbolic"
            text: qsTr("Restore My Effects")
            onTriggered: App.send("interruptedPreview", { "restore": true })
        },
        Kirigami.Action {
            icon.name: "dialog-ok-symbolic"
            text: qsTr("Keep the Preview")
            onTriggered: App.send("interruptedPreview", { "restore": false })
        }
    ]
}
