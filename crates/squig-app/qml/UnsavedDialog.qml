// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as Controls
import org.kde.kirigami as Kirigami
import io.github.squigeffects

Kirigami.PromptDialog {
    id: dialog

    readonly property bool wanted: App.status.unsaved

    function answer(text: string) {
        App.send("unsaved", { "answer": text });
    }

    title: qsTr("Save Your Changes?")
    subtitle: qsTr("The EQ “%1” has changes that are not saved.").arg(App.equalizer.name ?? "")
    standardButtons: Kirigami.Dialog.NoButton
    closePolicy: Controls.Popup.CloseOnEscape
    showCloseButton: false
    onWantedChanged: wanted ? open() : close()
    onClosed: if (wanted) answer("cancel")
    customFooterActions: [
        Kirigami.Action {
            icon.name: "document-save-symbolic"
            text: qsTr("Save")
            onTriggered: dialog.answer("save")
        },
        Kirigami.Action {
            icon.name: "edit-delete-symbolic"
            text: qsTr("Discard")
            onTriggered: dialog.answer("discard")
        },
        Kirigami.Action {
            icon.name: "dialog-cancel-symbolic"
            text: qsTr("Cancel")
            onTriggered: dialog.answer("cancel")
        }
    ]
}
