// SPDX-License-Identifier: GPL-3.0-or-later
// The toolbar at the bottom: EasyEffects on the left, what can be done on this page on the right.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import io.github.squigeffects

Kirigami.AbstractApplicationHeader {
    id: footer

    required property int shown
    /// The first headphone with a curve.
    readonly property var first: App.equalizer.phones.find(phone => !phone.failed)

    position: Controls.ToolBar.Footer
    // The separator of the usual background fills the whole bar when the bar is at the bottom.
    background: Rectangle {
        color: Kirigami.Theme.backgroundColor

        Kirigami.Separator {
            anchors {
                left: parent.left
                right: parent.right
                top: parent.top
            }
        }
    }

    AutoEqDialog {
        id: autoEq
    }
    EqFiles {
        id: files
    }

    OwnFiles {
        id: ownFiles
    }

    Kirigami.Action {
        id: stopSound

        icon.name: "media-playback-stop-symbolic"
        text: qsTr("Stop Sound")
        visible: App.sound.playing
        onTriggered: App.send("stopSound")
    }
    Kirigami.Action {
        id: addFile

        icon.name: "document-open-symbolic"
        text: qsTr("Add Measurement File")
        enabled: App.repo.name !== null && !App.repo.loading

        Kirigami.Action {
            text: qsTr("Headphone or Earphone…")
            onTriggered: ownFiles.start(false)
        }
        Kirigami.Action {
            text: qsTr("Target…")
            onTriggered: ownFiles.start(true)
        }
    }

    contentItem: RowLayout {
        spacing: Kirigami.Units.smallSpacing

        anchors {
            left: parent.left
            leftMargin: Kirigami.Units.smallSpacing
            right: parent.right
            rightMargin: Kirigami.Units.smallSpacing
        }

        StatusBar {
            Layout.fillWidth: true
            Layout.horizontalStretchFactor: 1
            Layout.preferredWidth: Kirigami.Units.gridUnit * 14
        }

        Kirigami.ActionToolBar {
            Layout.fillWidth: true
            Layout.horizontalStretchFactor: 3
            Layout.preferredWidth: maximumContentWidth
            alignment: Qt.AlignRight
            actions: [[stopSound, addFile], equalizerActions, [stopSound]][footer.shown]

            readonly property list<Kirigami.Action> equalizerActions: [
                Kirigami.Action {
                    icon.name: "edit-undo-symbolic"
                    text: qsTr("Undo")
                    displayHint: Kirigami.DisplayHint.IconOnly
                    enabled: App.equalizer.canUndo ?? false
                    onTriggered: App.send("undo")
                },
                Kirigami.Action {
                    icon.name: "edit-redo-symbolic"
                    text: qsTr("Redo")
                    displayHint: Kirigami.DisplayHint.IconOnly
                    enabled: App.equalizer.canRedo ?? false
                    onTriggered: App.send("redo")
                },
                Kirigami.Action {
                    icon.name: "audio-volume-high-symbolic"
                    text: qsTr("Live Preview")
                    tooltip: qsTr("Hear every change in EasyEffects at once. Your own effects come back when you turn it off.")
                    checkable: true
                    checked: App.status.previewing || App.status.busy === "preview"
                    enabled: App.equalizer.open && App.running && App.status.busy === null
                    onTriggered: {
                        App.send("preview", { "on": !App.status.previewing });
                        checked = Qt.binding(() => App.status.previewing || App.status.busy === "preview");
                    }
                },
                Kirigami.Action {
                    icon.name: "audio-headphones-symbolic"
                    text: qsTr("Listen")
                    tooltip: qsTr("Play a tone, noise or a file")
                    checkable: true
                    checked: App.listening
                    enabled: App.equalizer.open
                    onTriggered: {
                        App.listening = !App.listening;
                        if (!App.listening)
                            App.send("stopSound");
                        checked = Qt.binding(() => App.listening);
                    }
                },
                Kirigami.Action {
                    icon.name: "tools-wizard-symbolic"
                    text: qsTr("AutoEQ…")
                    tooltip: qsTr("Find bands that bring the curve close to the target")
                    enabled: App.equalizer.open
                    onTriggered: autoEq.open()
                },
                Kirigami.Action {
                    icon.name: "edit-reset-symbolic"
                    text: qsTr("Flat")
                    tooltip: qsTr("Set the gain of every band to 0")
                    enabled: App.equalizer.open
                    onTriggered: App.send("flat")
                },
                Kirigami.Action {
                    icon.name: "view-sort-ascending-symbolic"
                    text: qsTr("Sort")
                    tooltip: qsTr("Sort the bands by frequency")
                    enabled: App.equalizer.open
                    onTriggered: App.send("sort")
                },
                Kirigami.Action {
                    icon.name: "document-import-symbolic"
                    text: qsTr("Import…")
                    tooltip: qsTr("Replace the bands with those of an Equalizer APO file")
                    enabled: App.equalizer.open
                    onTriggered: files.importEq()
                },
                Kirigami.Action {
                    icon.name: "document-export-symbolic"
                    text: qsTr("Export")
                    enabled: App.equalizer.open

                    Kirigami.Action {
                        text: qsTr("Equalizer APO…")
                        onTriggered: files.exportEq("apo", App.equalizer.exportName, null)
                    }
                    Kirigami.Action {
                        text: qsTr("GraphicEQ…")
                        onTriggered: files.exportEq("graphic", App.equalizer.exportName, null)
                    }
                }
            ]
        }

        Controls.Button {
            visible: footer.shown === 1
            enabled: App.equalizer.open && (App.equalizer.dirty || App.equalizer.eqs.every(eq => !eq.open))
            icon.name: "document-save-symbolic"
            text: qsTr("Save")
            onClicked: App.send("saveEq")
        }
        Controls.Button {
            visible: footer.shown === 1
            enabled: App.equalizer.open && App.running && App.status.busy === null
            highlighted: true
            icon.name: "dialog-ok-apply-symbolic"
            text: qsTr("Apply")
            onClicked: App.send("prepareApply")
        }
        Controls.Button {
            visible: footer.shown === 0
            enabled: footer.first !== undefined
            highlighted: true
            icon.name: "view-media-equalizer"
            text: qsTr("Equalize")
            onClicked: App.send("equalize", { "key": footer.first.key })
        }
    }
}
