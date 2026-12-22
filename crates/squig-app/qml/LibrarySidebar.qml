// SPDX-License-Identifier: GPL-3.0-or-later
// Repos and models that have saved EQs.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.delegates as Delegates
import io.github.squigeffects

Controls.ScrollView {
    id: sidebar

    readonly property var rows: {
        const all = App.library.count === 0 ? [] : [{ "name": qsTr("All EQs"), "path": null, "count": App.library.count }];
        for (const repo of App.library.repos)
            all.push({ "repo": repo.name }, ...repo.models);
        return all;
    }

    ListView {
        id: list

        function show(row: int) {
            const entry = sidebar.rows[row];
            if (entry && entry.repo === undefined)
                App.send("libraryModel", { "folder": entry.path });
        }

        clip: true
        activeFocusOnTab: true
        currentIndex: -1
        model: sidebar.rows.length
        Accessible.name: qsTr("Models with saved EQs")
        Keys.onReturnPressed: show(currentIndex)
        Keys.onSpacePressed: show(currentIndex)

        delegate: Item {
            id: row

            required property int index
            readonly property var entry: sidebar.rows[index] ?? { "name": "", "path": "", "count": 0 }
            readonly property bool isRepo: entry.repo !== undefined

            width: ListView.view.width
            height: isRepo ? Kirigami.Units.gridUnit * 1.8 : Kirigami.Units.gridUnit * 2

            Kirigami.Heading {
                anchors {
                    fill: parent
                    leftMargin: Kirigami.Units.largeSpacing
                    rightMargin: Kirigami.Units.largeSpacing
                }
                visible: row.isRepo
                level: 5
                type: Kirigami.Heading.Primary
                text: row.entry.repo ?? ""
                textFormat: Text.PlainText
                elide: Text.ElideRight
                verticalAlignment: Text.AlignBottom
            }
            Delegates.RoundedItemDelegate {
                id: item

                anchors.fill: parent
                visible: !row.isRepo
                listView: row.ListView
                highlighted: !row.isRepo && row.entry.path === App.library.folder
                text: row.entry.name ?? ""
                onClicked: {
                    list.currentIndex = row.index;
                    list.show(row.index);
                }

                contentItem: RowLayout {
                    Controls.Label {
                        Layout.fillWidth: true
                        text: item.text
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                    }
                    Controls.Label {
                        text: row.entry.count ?? ""
                        color: Kirigami.Theme.disabledTextColor
                    }
                }
            }
        }
    }
}
