// SPDX-License-Identifier: GPL-3.0-or-later
// The window layout follows EasyEffects 8 (GPL-3.0-or-later, Wellington Wallace).
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import io.github.squigeffects

Kirigami.ApplicationWindow {
    id: window

    property int page: 0
    /// Covers the whole window, for taking pictures of it.
    readonly property Item everything: Controls.Overlay.overlay
    readonly property list<Component> pages: [browsePage, equalizerPage, libraryPage]

    title: qsTr("Squig Effects")
    width: 1200
    height: 800
    minimumWidth: 800
    minimumHeight: 560
    visible: true
    pageStack.globalToolBar.style: Kirigami.ApplicationHeaderStyle.None
    pageStack.initialPage: browsePage

    onPageChanged: pageStack.replace(pages[page])

    Component {
        id: browsePage
        BrowsePage {}
    }
    Component {
        id: equalizerPage
        EqualizerPage {}
    }
    Component {
        id: libraryPage
        LibraryPage {}
    }

    // Drives the window during development. Does nothing without a script.
    Loader {
        Component.onCompleted: {
            if (`${Backend.script}` !== "")
                setSource(Backend.script, { "window": window });
        }
    }

    header: Kirigami.AbstractApplicationHeader {
        contentItem: RowLayout {
            anchors {
                left: parent.left
                leftMargin: Kirigami.Units.smallSpacing
                right: parent.right
                rightMargin: Kirigami.Units.smallSpacing
            }

            Item {
                Layout.fillWidth: true
                Layout.preferredWidth: 1
            }

            RowLayout {
                id: navigation

                readonly property bool roomy: window.width >= Kirigami.Units.gridUnit * 40

                spacing: Kirigami.Units.smallSpacing

                Repeater {
                    model: [
                        { "text": qsTr("Browse"), "icon": "audio-headphones-symbolic" },
                        { "text": qsTr("Equalizer"), "icon": "view-media-equalizer" },
                        { "text": qsTr("Library"), "icon": "user-bookmarks-symbolic" }
                    ]

                    Controls.ToolButton {
                        required property int index
                        required property var modelData

                        text: modelData.text
                        icon.name: modelData.icon
                        display: navigation.roomy ? Controls.ToolButton.TextBesideIcon : Controls.ToolButton.IconOnly
                        checkable: true
                        checked: window.page === index
                        autoExclusive: true
                        onClicked: window.page = index
                    }
                }
            }

            Item {
                Layout.fillWidth: true
                Layout.preferredWidth: 1
            }
        }
    }
}
