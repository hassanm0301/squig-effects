// SPDX-License-Identifier: GPL-3.0-or-later
// Graph on top, list on the left, page on the right, toolbar below. After PageStreamsEffects of EasyEffects
// (GPL-3.0-or-later, Wellington Wallace).
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import io.github.squigeffects

ColumnLayout {
    id: area

    required property int page
    property bool sidebarHidden: false
    property real initialSidebarWidth
    property real initialGraphHeight
    readonly property alias sidebarWidth: sidebar.wanted
    readonly property alias graphHeight: graph.wanted

    signal chooseRepo
    signal browse

    function focusSearch() {
        browseSidebar.focusSearch();
    }

    spacing: 0

    Graph {
        id: graph

        property real wanted: area.initialGraphHeight

        Layout.fillWidth: true
        Layout.minimumHeight: Kirigami.Units.gridUnit * 9
        Layout.preferredHeight: Math.max(Layout.minimumHeight, Math.min(wanted, area.height - Kirigami.Units.gridUnit * 17))
        editing: area.page === 1 && App.equalizer.open
        highlighted: area.page === 0 ? browsePage.hoveredKey : -1
    }

    Splitter {
        Layout.fillWidth: true
        vertical: true
        size: graph.height
        onMoved: size => graph.wanted = Math.max(graph.Layout.minimumHeight, Math.min(size, area.height - Kirigami.Units.gridUnit * 17))
        Accessible.name: qsTr("Height of the graph")
    }

    RowLayout {
        Layout.fillWidth: true
        Layout.fillHeight: true
        spacing: 0

        StackLayout {
            id: sidebar

            property real wanted: area.initialSidebarWidth

            Layout.minimumWidth: Kirigami.Units.gridUnit * 14
            Layout.maximumWidth: Kirigami.Units.gridUnit * 32
            Layout.preferredWidth: Math.max(Layout.minimumWidth, Math.min(wanted, Layout.maximumWidth, area.width * 0.5))
            Layout.fillWidth: false
            Layout.fillHeight: true
            visible: !area.sidebarHidden
            currentIndex: area.page

            BrowseSidebar {
                id: browseSidebar
                onChooseRepo: area.chooseRepo()
            }
            EqualizerSidebar {}
            LibrarySidebar {}
        }

        Splitter {
            Layout.fillHeight: true
            visible: !area.sidebarHidden
            size: sidebar.width
            onMoved: size => sidebar.wanted = Math.max(sidebar.Layout.minimumWidth, Math.min(size, sidebar.Layout.maximumWidth))
            Accessible.name: qsTr("Width of the list")
        }

        StackLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            currentIndex: area.page

            BrowsePage {
                id: browsePage
            }
            EqualizerPage {
                onBrowse: area.browse()
            }
            LibraryPage {
                onBrowse: area.browse()
            }
        }
    }
}
