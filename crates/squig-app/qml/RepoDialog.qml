// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.delegates as Delegates
import io.github.squigeffects

Kirigami.Dialog {
    id: dialog

    title: qsTr("Choose a Repo")
    preferredWidth: Kirigami.Units.gridUnit * 32
    preferredHeight: Kirigami.Units.gridUnit * 30
    maximumHeight: (parent?.height ?? 600) - Kirigami.Units.gridUnit * 4
    standardButtons: Kirigami.Dialog.NoButton
    onOpened: {
        filter.clear();
        filter.forceActiveFocus();
    }

    function choose(id: string) {
        App.send("openRepo", { "id": id });
        dialog.close();
    }

    header: ColumnLayout {
        spacing: 0

        RowLayout {
            Layout.margins: Kirigami.Units.largeSpacing

            Kirigami.Heading {
                Layout.fillWidth: true
                text: dialog.title
            }
            Controls.ToolButton {
                icon.name: "window-close-symbolic"
                text: qsTr("Close")
                display: Controls.ToolButton.IconOnly
                onClicked: dialog.close()
            }
        }
        RowLayout {
            Layout.leftMargin: Kirigami.Units.largeSpacing
            Layout.rightMargin: Kirigami.Units.largeSpacing
            Layout.bottomMargin: Kirigami.Units.smallSpacing

            Kirigami.SearchField {
                id: filter

                Layout.fillWidth: true
                autoAccept: false
                onTextChanged: App.send("filterRepos", { "text": text, "kind": App.repos.kind })
                onAccepted: if (App.repos.rows.length > 0) dialog.choose(App.repos.rows[0].id)
                Keys.onDownPressed: list.forceActiveFocus()
            }
            Controls.ComboBox {
                model: [qsTr("All types"), ...App.repos.kinds]
                currentIndex: App.repos.kinds.indexOf(App.repos.kind) + 1
                Accessible.name: qsTr("Type of repo")
                onActivated: index => App.send("filterRepos", { "text": filter.text, "kind": index === 0 ? "" : App.repos.kinds[index - 1] })
            }
        }
        Kirigami.Separator {
            Layout.fillWidth: true
        }
    }

    ListView {
        id: list

        implicitHeight: Kirigami.Units.gridUnit * 22
        clip: true
        reuseItems: true
        activeFocusOnTab: true
        currentIndex: -1
        model: App.repos.rows.length
        Accessible.name: qsTr("Repos")
        Keys.onReturnPressed: if (currentIndex >= 0) dialog.choose(App.repos.rows[currentIndex].id)

        delegate: Delegates.RoundedItemDelegate {
            id: item

            required property int index
            readonly property var row: App.repos.rows[index] ?? { "id": "", "name": "", "url": "", "kind": "" }

            text: row.name
            highlighted: row.id === App.repo.id || ListView.isCurrentItem
            onClicked: dialog.choose(row.id)

            contentItem: RowLayout {
                spacing: Kirigami.Units.smallSpacing

                RowButton {
                    icon.name: item.row.favourite ? "starred-symbolic" : "non-starred-symbolic"
                    text: item.row.favourite ? qsTr("Remove from favourites") : qsTr("Add to favourites")
                    onClicked: App.send("favourite", { "id": item.row.id })
                }
                Delegates.SubtitleContentItem {
                    itemDelegate: item
                    subtitle: `${item.row.url}`.replace(/^https?:\/\//, "").replace(/\/$/, "")
                    Layout.fillWidth: true
                }
                Controls.Label {
                    text: item.row.kind
                    color: Kirigami.Theme.disabledTextColor
                }
                RowButton {
                    visible: item.row.custom ?? false
                    icon.name: "edit-delete-symbolic"
                    text: qsTr("Remove from the list")
                    onClicked: App.send("removeRepo", { "id": item.row.id })
                }
            }
        }

        Delayed {
            anchors.centerIn: parent
            running: App.repos.loading && list.count === 0
        }
        Kirigami.PlaceholderMessage {
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.gridUnit * 4
            visible: !App.repos.loading && list.count === 0
            icon.name: App.repos.error ? "network-disconnect-symbolic" : "search-symbolic"
            text: App.repos.error ? qsTr("The list of repos is not available") : qsTr("No repo found")
            explanation: App.repos.error ? App.sentence(App.repos.error) : qsTr("You can add a repo by its address below.")
            helpfulAction: App.repos.error ? again : null
        }
        Kirigami.Action {
            id: again
            icon.name: "view-refresh-symbolic"
            text: qsTr("Try Again")
            onTriggered: App.send("refreshSites")
        }
    }

    footer: RowLayout {
        Controls.TextField {
            id: address

            Layout.fillWidth: true
            Layout.margins: Kirigami.Units.largeSpacing
            Layout.rightMargin: 0
            placeholderText: qsTr("Address of another squig.link site")
            Accessible.name: placeholderText
            onAccepted: add.clicked()
        }
        Controls.Button {
            id: add

            Layout.margins: Kirigami.Units.largeSpacing
            enabled: address.text.trim() !== ""
            icon.name: "list-add-symbolic"
            text: qsTr("Add Repo")
            onClicked: {
                App.send("addRepo", { "address": address.text });
                address.clear();
                dialog.close();
            }
        }
    }
}
