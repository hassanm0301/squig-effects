// SPDX-License-Identifier: GPL-3.0-or-later
// All saved EQs, or those of one model.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtQuick.Shapes
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.delegates as Delegates
import io.github.squigeffects

Item {
    id: page

    property var chosen: ({ "path": "", "name": "" })

    signal browse

    EqFiles {
        id: files
    }

    Kirigami.PromptDialog {
        id: renaming

        title: qsTr("Rename the EQ")
        preferredWidth: Kirigami.Units.gridUnit * 24
        standardButtons: Kirigami.Dialog.NoButton
        onOpened: {
            name.text = page.chosen.name;
            name.selectAll();
            name.forceActiveFocus();
        }
        customFooterActions: [
            Kirigami.Action {
                icon.name: "dialog-cancel-symbolic"
                text: qsTr("Cancel")
                onTriggered: renaming.close()
            },
            Kirigami.Action {
                icon.name: "edit-rename-symbolic"
                text: qsTr("Rename")
                enabled: name.text.trim() !== ""
                onTriggered: {
                    renaming.close();
                    App.send("renameSaved", { "path": page.chosen.path, "name": name.text });
                }
            }
        ]

        ColumnLayout {
            Controls.TextField {
                id: name
                Layout.fillWidth: true
                maximumLength: 100
                Accessible.name: qsTr("Name of the EQ")
                onAccepted: renaming.customFooterActions[1].trigger()
            }
        }
    }

    Kirigami.PromptDialog {
        id: deleting

        title: qsTr("Delete the EQ?")
        subtitle: qsTr("“%1” goes to the trash. Presets in EasyEffects stay as they are.").arg(page.chosen.name)
        standardButtons: Kirigami.Dialog.NoButton
        customFooterActions: [
            Kirigami.Action {
                icon.name: "edit-delete-symbolic"
                text: qsTr("Delete")
                onTriggered: {
                    deleting.close();
                    App.send("deleteSaved", { "path": page.chosen.path });
                }
            },
            Kirigami.Action {
                icon.name: "dialog-cancel-symbolic"
                text: qsTr("Cancel")
                onTriggered: deleting.close()
            }
        ]
    }

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        visible: App.library.ready && App.library.count === 0
        icon.name: "user-bookmarks-symbolic"
        text: qsTr("No EQs yet")
        explanation: qsTr("EQs that you save in the equalizer appear here.")
        helpfulAction: Kirigami.Action {
            icon.name: "audio-headphones-symbolic"
            text: qsTr("Browse Models")
            onTriggered: page.browse()
        }
    }

    Controls.ScrollView {
        anchors.fill: parent

        ListView {
            id: list

            clip: true
            activeFocusOnTab: true
            currentIndex: -1
            topMargin: Kirigami.Units.smallSpacing
            bottomMargin: Kirigami.Units.smallSpacing
            model: App.library.eqs.length
            Accessible.name: qsTr("Saved EQs")
            Keys.onReturnPressed: (currentItem as EqRow)?.edit()

            delegate: EqRow {}
        }
    }

    component EqRow: Delegates.RoundedItemDelegate {
        id: item

        required property int index
        readonly property var eq: App.library.eqs[index] ?? { "path": "", "name": "", "tooNew": true }
        readonly property bool usable: !eq.tooNew
        readonly property bool opening: App.library.opening === eq.path

        function edit() {
            if (usable)
                App.send("openSaved", { "path": eq.path });
        }

        text: eq.name
        highlighted: eq.path === (App.equalizer.path ?? null)
        onClicked: edit()
        Accessible.description: details.text

        contentItem: RowLayout {
            spacing: Kirigami.Units.largeSpacing

            Rectangle {
                id: box

                implicitWidth: Kirigami.Units.gridUnit * 6
                implicitHeight: Kirigami.Units.gridUnit * 2.4
                radius: Kirigami.Units.cornerRadius
                Kirigami.Theme.colorSet: Kirigami.Theme.View
                Kirigami.Theme.inherit: false
                color: Kirigami.Theme.backgroundColor
                clip: true
                Accessible.ignored: true

                Rectangle {
                    anchors.verticalCenter: parent.verticalCenter
                    width: parent.width
                    height: 1
                    color: Kirigami.Theme.textColor
                    opacity: 0.2
                }
                Shape {
                    anchors.fill: parent
                    preferredRendererType: Shape.CurveRenderer

                    ShapePath {
                        strokeColor: Kirigami.Theme.positiveTextColor
                        strokeWidth: 1.6
                        fillColor: "transparent"

                        PathPolyline {
                            path: (item.eq.curve ?? []).map(place => Qt.point(place[0] * box.width, place[1] * box.height))
                        }
                    }
                }
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0

                Controls.Label {
                    Layout.fillWidth: true
                    text: item.eq.name
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                }
                Controls.Label {
                    id: details

                    Layout.fillWidth: true
                    text: {
                        if (!item.usable)
                            return qsTr("Made by a newer version of Squig Effects");
                        const date = new Date(item.eq.modified).toLocaleDateString(Qt.locale(), Locale.ShortFormat);
                        const model = App.library.folder === null ? item.eq.model : "";
                        return [model, item.eq.target, qsTr("Bands: %1").arg(item.eq.bands), date].filter(part => part !== "").join(" · ");
                    }
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    font: Kirigami.Theme.smallFont
                    color: item.highlighted ? Kirigami.Theme.textColor : Kirigami.Theme.disabledTextColor
                }
            }
            Delayed {
                implicitWidth: Kirigami.Units.iconSizes.smallMedium
                implicitHeight: implicitWidth
                running: item.opening
            }
            RowButton {
                enabled: item.usable
                icon.name: "view-media-equalizer"
                text: qsTr("Open in the Equalizer")
                onClicked: item.edit()
            }
            RowButton {
                enabled: item.usable && App.running && App.status.busy === null
                icon.name: "dialog-ok-apply-symbolic"
                text: qsTr("Apply")
                onClicked: App.send("applySaved", { "path": item.eq.path })
            }
            RowButton {
                enabled: item.usable
                icon.name: "edit-rename-symbolic"
                text: qsTr("Rename")
                onClicked: {
                    page.chosen = item.eq;
                    renaming.open();
                }
            }
            RowButton {
                enabled: item.usable
                icon.name: "edit-copy-symbolic"
                text: qsTr("Duplicate")
                onClicked: App.send("duplicateSaved", { "path": item.eq.path })
            }
            RowButton {
                id: exporting

                enabled: item.usable
                icon.name: "document-export-symbolic"
                text: qsTr("Export")
                down: pressed || formats.visible
                Accessible.role: Accessible.ButtonMenu
                onClicked: formats.popup(exporting, 0, exporting.height)

                Controls.Menu {
                    id: formats

                    Controls.MenuItem {
                        text: qsTr("Equalizer APO…")
                        onTriggered: files.exportEq("apo", item.eq.exportName, item.eq.path)
                    }
                    Controls.MenuItem {
                        text: qsTr("GraphicEQ…")
                        onTriggered: files.exportEq("graphic", item.eq.exportName, item.eq.path)
                    }
                }
            }
            RowButton {
                enabled: item.usable
                icon.name: "edit-delete-symbolic"
                text: qsTr("Delete")
                onClicked: {
                    page.chosen = item.eq;
                    deleting.open();
                }
            }
        }
    }
}
