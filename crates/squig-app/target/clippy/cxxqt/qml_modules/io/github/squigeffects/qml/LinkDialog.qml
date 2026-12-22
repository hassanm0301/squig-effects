// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import io.github.squigeffects

Kirigami.PromptDialog {
    id: dialog

    title: qsTr("Open Share Link")
    preferredWidth: Kirigami.Units.gridUnit * 28
    standardButtons: Kirigami.Dialog.NoButton
    onOpened: {
        link.clear();
        // Most links come from the browser through the clipboard.
        link.paste();
        if (!/^https?:\/\/\S+$/.test(link.text.trim()))
            link.clear();
        link.selectAll();
        link.forceActiveFocus();
    }
    customFooterActions: [
        Kirigami.Action {
            icon.name: "dialog-cancel-symbolic"
            text: qsTr("Cancel")
            onTriggered: dialog.close()
        },
        Kirigami.Action {
            icon.name: "link-symbolic"
            text: qsTr("Open")
            enabled: link.text.trim() !== ""
            onTriggered: {
                App.send("openLink", { "link": link.text });
                dialog.close();
            }
        }
    ]

    ColumnLayout {
        Controls.Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: qsTr("Paste a link from the Share button of a squig.link website.")
        }
        Controls.TextField {
            id: link
            Layout.fillWidth: true
            placeholderText: "https://….squig.link/?share=…"
            Accessible.name: qsTr("Share link")
            onAccepted: dialog.customFooterActions[1].trigger()
        }
    }
}
