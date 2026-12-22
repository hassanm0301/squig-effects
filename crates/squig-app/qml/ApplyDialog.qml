// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import io.github.squigeffects

Kirigami.Dialog {
    id: dialog

    readonly property var plan: App.apply

    title: qsTr("Apply to EasyEffects")
    preferredWidth: Kirigami.Units.gridUnit * 28
    padding: Kirigami.Units.largeSpacing
    standardButtons: Kirigami.Dialog.NoButton
    closePolicy: Controls.Popup.CloseOnEscape
    onPlanChanged: {
        if (plan && !visible) {
            name.text = plan.name;
            automatic.checked = false;
            open();
        } else if (!plan && visible) {
            close();
        }
    }
    onOpened: name.forceActiveFocus()
    onClosed: if (plan) App.send("cancelApply")

    customFooterActions: [
        Kirigami.Action {
            icon.name: "dialog-cancel-symbolic"
            text: qsTr("Cancel")
            onTriggered: App.send("cancelApply")
        },
        Kirigami.Action {
            icon.name: "dialog-ok-apply-symbolic"
            text: qsTr("Apply")
            enabled: name.text.trim() !== ""
            onTriggered: App.send("apply", {
                "name": name.text,
                "device": automatic.checked && device.currentIndex >= 0 ? device.currentIndex : null
            })
        }
    ]

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        ColumnLayout {
            spacing: Kirigami.Units.smallSpacing

            Controls.Label {
                text: qsTr("Name of the preset in EasyEffects")
            }
            Controls.TextField {
                id: name
                Layout.fillWidth: true
                maximumLength: 120
                Accessible.name: qsTr("Name of the preset in EasyEffects")
                onAccepted: dialog.customFooterActions[1].trigger()
            }
        }
        ColumnLayout {
            spacing: Kirigami.Units.smallSpacing

            Controls.CheckBox {
                id: automatic
                enabled: (dialog.plan?.devices.length ?? 0) > 0
                text: qsTr("Load it automatically for this device:")
            }
            Controls.ComboBox {
                id: device
                Layout.fillWidth: true
                enabled: automatic.checked
                model: dialog.plan?.devices ?? []
                textRole: "description"
                Accessible.name: qsTr("Sound device")
                onModelChanged: currentIndex = dialog.plan?.current ?? -1
            }
        }
        Kirigami.InlineMessage {
            Layout.fillWidth: true
            visible: true
            text: qsTr("This replaces all effects that are active in EasyEffects. They are backed up first, and you can undo it.")
        }
    }
}
