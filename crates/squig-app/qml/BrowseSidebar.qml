// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.delegates as Delegates
import io.github.squigeffects

ColumnLayout {
    id: sidebar

    signal chooseRepo

    function focusSearch() {
        search.forceActiveFocus();
        search.selectAll();
    }

    spacing: 0

    RowLayout {
        Layout.fillWidth: true
        Layout.margins: Kirigami.Units.smallSpacing
        spacing: Kirigami.Units.smallSpacing

        Controls.Button {
            Layout.fillWidth: true
            icon.name: "server-database-symbolic"
            text: App.repo.name ? App.label(App.repo.name) : qsTr("Choose a repo")
            onClicked: sidebar.chooseRepo()

            Controls.ToolTip.visible: hovered
            Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
            Controls.ToolTip.text: qsTr("Choose another repo")
        }
        Controls.ToolButton {
            visible: App.repo.url !== null
            icon.name: "globe"
            text: qsTr("Open the repo's website")
            display: Controls.ToolButton.IconOnly
            onClicked: App.openLink(App.repo.url)

            Controls.ToolTip.visible: hovered
            Controls.ToolTip.text: text
        }
        Controls.ToolButton {
            visible: App.repo.url !== null
            icon.name: "view-refresh-symbolic"
            text: qsTr("Look for new models")
            display: Controls.ToolButton.IconOnly
            onClicked: App.send("reload")

            Controls.ToolTip.visible: hovered
            Controls.ToolTip.text: text
        }
    }

    Kirigami.SearchField {
        id: search

        Layout.fillWidth: true
        Layout.leftMargin: Kirigami.Units.smallSpacing
        Layout.rightMargin: Kirigami.Units.smallSpacing
        Layout.bottomMargin: Kirigami.Units.smallSpacing
        enabled: App.models.count > 0 && !App.repo.loading && !App.repo.error
        placeholderText: enabled ? qsTr("Search %1 models").arg(App.models.count) : qsTr("Search")
        autoAccept: false
        onTextChanged: if (text !== App.models.search) App.send("search", { "text": text })
        Keys.onDownPressed: list.forceActiveFocus()
        onAccepted: if (list.count > 0) list.show(0, false)

        Connections {
            target: App

            // Another repo starts without a search.
            function onModelsChanged() {
                if (App.models.search === "" && search.text !== "")
                    search.text = "";
            }
        }
    }

    Kirigami.Separator {
        Layout.fillWidth: true
    }

    Controls.ScrollView {
        Layout.fillWidth: true
        Layout.fillHeight: true

        ListView {
            id: list

            function show(row: int, add: bool) {
                const phone = App.models.rows[row]?.phone;
                if (phone !== undefined)
                    App.send("show", { "phone": phone, "add": add });
            }

            clip: true
            reuseItems: true
            keyNavigationEnabled: true
            activeFocusOnTab: true
            currentIndex: -1
            model: App.repo.loading || App.repo.error ? 0 : App.models.rows.length
            Accessible.name: qsTr("Models")
            Keys.onReturnPressed: event => show(currentIndex, event.modifiers & Qt.ControlModifier)
            Keys.onSpacePressed: event => show(currentIndex, event.modifiers & Qt.ControlModifier)

            delegate: Item {
                id: row

                required property int index
                readonly property var entry: App.models.rows[index] ?? { "name": "" }
                readonly property bool isBrand: entry.brand !== undefined
                readonly property bool shown: !isBrand && App.curves.shown.includes(entry.phone)

                width: ListView.view.width
                height: isBrand ? Kirigami.Units.gridUnit * 1.8 : Kirigami.Units.gridUnit * 2

                Kirigami.Heading {
                    anchors {
                        fill: parent
                        leftMargin: Kirigami.Units.largeSpacing
                        rightMargin: Kirigami.Units.largeSpacing
                    }
                    visible: row.isBrand
                    level: 5
                    type: Kirigami.Heading.Primary
                    // Files of the user have no brand.
                    text: row.entry.brand || qsTr("My Files")
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    verticalAlignment: Text.AlignBottom
                }

                Delegates.RoundedItemDelegate {
                    id: item

                    anchors.fill: parent
                    visible: !row.isBrand
                    listView: row.ListView
                    highlighted: row.shown
                    text: row.entry.name ?? ""
                    hoverEnabled: true
                    onClicked: {
                        list.currentIndex = row.index;
                        list.show(row.index, false);
                    }
                    Accessible.name: text
                    Accessible.checked: row.shown

                    // Takes clicks with Ctrl, so that they do not count as normal ones as well.
                    MouseArea {
                        anchors.fill: parent
                        z: 1
                        onPressed: mouse => mouse.accepted = mouse.modifiers & Qt.ControlModifier
                        onClicked: list.show(row.index, true)
                    }

                    contentItem: RowLayout {
                        spacing: Kirigami.Units.smallSpacing

                        Controls.Label {
                            Layout.fillWidth: true
                            text: item.text
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                        }
                        Controls.ToolButton {
                            visible: item.hovered || row.shown || row.ListView.isCurrentItem
                            Layout.preferredHeight: Kirigami.Units.gridUnit * 1.4
                            Layout.preferredWidth: Kirigami.Units.gridUnit * 1.4
                            display: Controls.ToolButton.IconOnly
                            icon.name: row.shown ? "list-remove-symbolic" : "list-add-symbolic"
                            text: row.shown ? qsTr("Remove %1 from the graph").arg(item.text) : qsTr("Add %1 to the graph").arg(item.text)
                            onClicked: list.show(row.index, true)

                            Controls.ToolTip.visible: hovered
                            Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
                            Controls.ToolTip.text: text
                        }
                    }
                }
            }

            Delayed {
                anchors.centerIn: parent
                running: App.repo.loading
            }

            Kirigami.PlaceholderMessage {
                anchors.centerIn: parent
                width: parent.width - Kirigami.Units.gridUnit * 2
                visible: !App.repo.loading && list.count === 0
                icon.name: App.repo.error ? "network-disconnect-symbolic" : "audio-headphones-symbolic"
                text: App.repo.error ? qsTr("This repo cannot be opened") : App.repo.name ? qsTr("No model found") : qsTr("No repo chosen")
                explanation: App.repo.error ? App.sentence(App.repo.error) : App.repo.name ? qsTr("Try fewer letters.") : qsTr("Choose a repo to see its headphones and earphones.")
                helpfulAction: App.repo.refused ? website : App.repo.error ? retry : App.repo.name ? null : choose
            }

            Kirigami.Action {
                id: retry
                icon.name: "view-refresh-symbolic"
                text: qsTr("Try Again")
                onTriggered: App.send("reload")
            }
            Kirigami.Action {
                id: website
                icon.name: "globe"
                text: qsTr("Open the Website")
                onTriggered: App.openLink(App.repo.url)
            }
            Kirigami.Action {
                id: choose
                icon.name: "server-database-symbolic"
                text: qsTr("Choose a Repo")
                onTriggered: sidebar.chooseRepo()
            }
        }
    }
}
