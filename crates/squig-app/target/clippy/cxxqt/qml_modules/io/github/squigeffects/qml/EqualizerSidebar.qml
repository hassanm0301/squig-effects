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

    readonly property var eq: App.equalizer

    enabled: eq.open
    spacing: Kirigami.Units.smallSpacing

    component Caption: Controls.Label {
        Layout.fillWidth: true
        Layout.leftMargin: Kirigami.Units.largeSpacing
        Layout.topMargin: Kirigami.Units.smallSpacing
        font: Kirigami.Theme.smallFont
        color: Kirigami.Theme.disabledTextColor
    }

    component Choice: Controls.ComboBox {
        Layout.fillWidth: true
        Layout.leftMargin: Kirigami.Units.smallSpacing
        Layout.rightMargin: Kirigami.Units.smallSpacing
    }

    Caption {
        text: qsTr("Equalizing")
    }
    Choice {
        id: phones

        // The model stays open when it is no longer on the graph.
        readonly property bool gone: sidebar.eq.open && sidebar.eq.phone === null

        model: [...(gone ? [sidebar.eq.model] : []), ...sidebar.eq.phones.map(phone => phone.name)]
        currentIndex: gone ? 0 : sidebar.eq.phone ?? -1
        Accessible.name: qsTr("Model")
        onActivated: index => {
            const phone = sidebar.eq.phones[index - (gone ? 1 : 0)];
            if (phone)
                App.send("equalize", { "key": phone.key });
            currentIndex = Qt.binding(() => gone ? 0 : sidebar.eq.phone ?? -1);
        }
    }
    Choice {
        visible: (sidebar.eq.variants?.length ?? 0) > 1
        model: sidebar.eq.variants ?? []
        currentIndex: sidebar.eq.variant ?? 0
        Accessible.name: qsTr("Variant")
        onActivated: index => App.send("equalizerVariant", { "variant": index })
    }
    Controls.Label {
        Layout.fillWidth: true
        Layout.leftMargin: Kirigami.Units.largeSpacing
        Layout.rightMargin: Kirigami.Units.largeSpacing
        visible: sidebar.eq.error ? true : false
        text: App.sentence(sidebar.eq.error)
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        font: Kirigami.Theme.smallFont
        color: Kirigami.Theme.negativeTextColor
    }

    Caption {
        text: qsTr("Target")
    }
    Choice {
        model: [qsTr("None"), ...(sidebar.eq.targets ?? [])]
        currentIndex: (sidebar.eq.targets ?? []).indexOf(sidebar.eq.target ?? "") + 1
        Accessible.name: qsTr("Target")
        onActivated: index => App.send("equalizerTarget", { "name": index === 0 ? "" : sidebar.eq.targets[index - 1] })
    }

    RowLayout {
        Layout.fillWidth: true
        Layout.rightMargin: Kirigami.Units.smallSpacing

        Caption {
            text: qsTr("Saved EQs")
        }
        Controls.ToolButton {
            icon.name: "list-add-symbolic"
            text: qsTr("New EQ")
            onClicked: App.send("newEq")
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

            clip: true
            activeFocusOnTab: true
            currentIndex: -1
            model: sidebar.eq.eqs?.length ?? 0
            Accessible.name: qsTr("Saved EQs")
            Keys.onReturnPressed: if (currentIndex >= 0) App.send("openEq", { "path": sidebar.eq.eqs[currentIndex].path })

            delegate: Delegates.RoundedItemDelegate {
                id: item

                required property int index
                readonly property var entry: sidebar.eq.eqs?.[index] ?? { "name": "", "target": "", "path": "", "open": false }

                text: entry.name
                highlighted: entry.open
                onClicked: App.send("openEq", { "path": entry.path })

                contentItem: Delegates.SubtitleContentItem {
                    itemDelegate: item
                    subtitle: item.entry.target
                }
            }

            Controls.Label {
                anchors.centerIn: parent
                width: parent.width - Kirigami.Units.gridUnit * 2
                visible: sidebar.eq.open && list.count === 0
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                color: Kirigami.Theme.disabledTextColor
                text: qsTr("No saved EQ for this model yet")
            }
        }
    }
}
