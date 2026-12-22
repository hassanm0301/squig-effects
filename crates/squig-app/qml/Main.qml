// SPDX-License-Identifier: GPL-3.0-or-later
// The window layout follows EasyEffects 8 (GPL-3.0-or-later, Wellington Wallace).
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import io.github.squigeffects

Kirigami.ApplicationWindow {
    id: main

    readonly property list<string> pageNames: ["browse", "equalizer", "library"]
    readonly property int page: pageNames.indexOf(App.status.page)
    readonly property var saved: JSON.parse(Backend.window)
    /// Covers the whole window, for taking pictures of it.
    readonly property Item everything: Controls.Overlay.overlay
    property bool sidebarHidden: saved.sidebar_hidden
    readonly property bool roomy: width >= Kirigami.Units.gridUnit * 40

    function show(index: int) {
        App.send("page", { "page": pageNames[index] });
    }

    function openPreferences(module: string) {
        App.send("openPreferences");
        preferences.open(module);
    }

    title: qsTr("Squig Effects")
    width: Math.max(minimumWidth, saved.width)
    height: Math.max(minimumHeight, saved.height)
    minimumWidth: 800
    minimumHeight: 560
    visible: true
    pageStack.globalToolBar.style: Kirigami.ApplicationHeaderStyle.None
    pageStack.initialPage: Kirigami.Page {
        padding: 0
        title: main.title
        footer: Footer {
            shown: main.page
        }

        ContentArea {
            id: content

            anchors.fill: parent
            page: main.page
            sidebarHidden: main.sidebarHidden
            initialSidebarWidth: main.saved.sidebar
            initialGraphHeight: main.saved.graph
            onChooseRepo: repoDialog.open()
            onBrowse: main.show(0)
        }
    }

    onClosing: close => {
        if (App.status.quit)
            return;
        App.send("window", {
            "width": main.width,
            "height": main.height,
            "sidebar": Math.round(content.sidebarWidth),
            "sidebar_hidden": sidebarHidden,
            "graph": Math.round(content.graphHeight)
        });
        App.send("quit");
        close.accepted = App.status.quit;
    }

    Connections {
        target: App

        function onStatusChanged() {
            if (App.status.quit)
                Qt.quit();
        }
    }

    Timer {
        interval: 2000
        repeat: true
        running: main.visible && main.visibility !== Window.Minimized
        onTriggered: App.send("poll")
    }

    RepoDialog {
        id: repoDialog
    }
    ApplyDialog {}
    UnsavedDialog {}
    InterruptedDialog {}
    LinkDialog {
        id: linkDialog
    }
    ImageDialog {
        id: imageDialog
    }
    ShortcutsDialog {
        id: shortcuts
        list: main.shortcutList
    }
    PreferencesView {
        id: preferences
        window: main
    }
    Component {
        id: aboutPage

        FormCard.AboutPage {
            aboutData: ({
                    "displayName": qsTr("Squig Effects"),
                    "productName": "",
                    "componentName": "squig-effects",
                    "shortDescription": qsTr("Equalize headphones from squig.link in EasyEffects"),
                    "homepage": "https://github.com/hassanm0301/squig-effects",
                    "bugAddress": "https://github.com/hassanm0301/squig-effects/issues",
                    "version": Backend.version,
                    "otherText": "",
                    "authors": [],
                    "credits": [],
                    "translators": [],
                    "licenses": [
                        {
                            "name": "GPL-3.0-or-later",
                            "text": "",
                            "spdx": "GPL-3.0-or-later"
                        }
                    ],
                    "copyrightStatement": "",
                    "desktopFileName": "io.github.squigeffects"
                })
        }
    }

    // Copies text without being visible.
    TextEdit {
        id: clipboard

        visible: false

        function put(text: string) {
            clipboard.text = text;
            clipboard.selectAll();
            clipboard.copy();
        }
    }

    MessageList {
        parent: Controls.Overlay.overlay
        z: 1
        anchors {
            horizontalCenter: parent.horizontalCenter
            bottom: parent.bottom
            bottomMargin: Kirigami.Units.gridUnit * 3
        }
        width: Math.min(Kirigami.Units.gridUnit * 50, parent.width * 0.9)
    }

    readonly property var shortcutList: [
        // The search field has the same shortcut while it can be seen. Two of them would block each other.
        { "keys": "Ctrl+F", "text": qsTr("Search for a model"), "when": () => main.page !== 0 || main.sidebarHidden, "run": () => {
                main.show(0);
                main.sidebarHidden = false;
                content.focusSearch();
            } },
        { "keys": "Ctrl+S", "text": qsTr("Save the EQ"), "run": () => App.send("saveEq") },
        { "keys": "Ctrl+Return", "text": qsTr("Apply the EQ"), "run": () => App.send("prepareApply") },
        { "keys": "Ctrl+Z", "text": qsTr("Undo"), "run": () => App.send("undo") },
        { "keys": "Ctrl+Shift+Z", "text": qsTr("Redo"), "run": () => App.send("redo") },
        { "keys": "Ctrl+P", "text": qsTr("Turn live preview on or off"), "run": () => {
                if (App.equalizer.open && App.running && App.status.busy === null)
                    App.send("preview", { "on": !App.status.previewing });
            } },
        { "keys": "Ctrl+B", "text": qsTr("Turn effects on or off"), "run": () => App.send("toggleEffects") },
        { "keys": "Ctrl+1", "text": qsTr("Browse"), "run": () => main.show(0) },
        { "keys": "Ctrl+2", "text": qsTr("Equalizer"), "run": () => main.show(1) },
        { "keys": "Ctrl+3", "text": qsTr("Library"), "run": () => main.show(2) },
        { "keys": "Ctrl+,", "text": qsTr("Preferences"), "run": () => main.openPreferences("") },
        { "keys": "F9", "text": qsTr("Show or hide the list"), "run": () => main.sidebarHidden = !main.sidebarHidden },
        { "keys": "F11", "text": qsTr("Full screen"), "run": () => main.visibility === Window.FullScreen ? main.showNormal() : main.showFullScreen() },
        { "keys": "Ctrl+Q", "text": qsTr("Quit"), "run": () => main.close() }
    ]

    Instantiator {
        model: main.shortcutList

        Shortcut {
            required property var modelData

            sequence: modelData.keys
            context: Qt.WindowShortcut
            enabled: !App.status.unsaved && !App.apply && !App.status.interrupted && (modelData.when?.() ?? true)
            onActivated: modelData.run()
        }
    }

    // Drives the window during development. Does nothing without a script.
    Loader {
        Component.onCompleted: {
            if (`${Backend.script}` !== "")
                setSource(Backend.script, { "window": main });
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

            Kirigami.ActionToolBar {
                Layout.preferredWidth: 1
                alignment: Qt.AlignLeft
                actions: [
                    Kirigami.Action {
                        text: qsTr("Effects")
                        tooltip: qsTr("Turn the effects of EasyEffects on or off")
                        icon.name: "system-shutdown-symbolic"
                        icon.color: !enabled ? Kirigami.Theme.disabledTextColor : checked ? Kirigami.Theme.positiveTextColor : Kirigami.Theme.negativeTextColor
                        displayHint: Kirigami.DisplayHint.KeepVisible
                        checkable: true
                        enabled: App.running
                        checked: App.running && !App.status.effects.bypassed
                        onTriggered: {
                            App.send("toggleEffects");
                            checked = Qt.binding(() => App.running && !App.status.effects.bypassed);
                        }
                    },
                    Kirigami.Action {
                        text: main.sidebarHidden ? qsTr("Show the List") : qsTr("Hide the List")
                        tooltip: text
                        icon.name: main.sidebarHidden ? "sidebar-collapse-right-symbolic" : "sidebar-collapse-symbolic"
                        displayHint: Kirigami.DisplayHint.IconOnly | Kirigami.DisplayHint.KeepVisible
                        onTriggered: main.sidebarHidden = !main.sidebarHidden
                    }
                ]
            }

            RowLayout {
                spacing: Kirigami.Units.smallSpacing
                Layout.alignment: Qt.AlignHCenter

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
                        display: main.roomy ? Controls.ToolButton.TextBesideIcon : Controls.ToolButton.IconOnly
                        checkable: true
                        checked: main.page === index
                        autoExclusive: true
                        onClicked: main.show(index)
                    }
                }
            }

            Kirigami.ActionToolBar {
                Layout.preferredWidth: 1
                alignment: Qt.AlignRight
                overflowIconName: "application-menu-symbolic"
                actions: [
                    Kirigami.Action {
                        text: qsTr("Preferences")
                        icon.name: "gtk-preferences-symbolic"
                        displayHint: Kirigami.DisplayHint.AlwaysHide
                        onTriggered: main.openPreferences("")
                    },
                    Kirigami.Action {
                        text: qsTr("Shortcuts")
                        icon.name: "input-keyboard-symbolic"
                        displayHint: Kirigami.DisplayHint.AlwaysHide
                        onTriggered: shortcuts.open()
                    },
                    Kirigami.Action {
                        separator: true
                        displayHint: Kirigami.DisplayHint.AlwaysHide
                    },
                    Kirigami.Action {
                        text: qsTr("Open Share Link…")
                        icon.name: "link-symbolic"
                        displayHint: Kirigami.DisplayHint.AlwaysHide
                        onTriggered: linkDialog.open()
                    },
                    Kirigami.Action {
                        text: qsTr("Copy Share Link")
                        icon.name: "edit-copy-symbolic"
                        displayHint: Kirigami.DisplayHint.AlwaysHide
                        enabled: App.curves.link !== null
                        onTriggered: {
                            clipboard.put(App.curves.link);
                            main.showPassiveNotification(qsTr("The link is copied."));
                        }
                    },
                    Kirigami.Action {
                        text: qsTr("Export Image…")
                        icon.name: "document-export-symbolic"
                        displayHint: Kirigami.DisplayHint.AlwaysHide
                        enabled: App.graph.lines.length > 0
                        onTriggered: imageDialog.start()
                    },
                    Kirigami.Action {
                        separator: true
                        displayHint: Kirigami.DisplayHint.AlwaysHide
                    },
                    Kirigami.Action {
                        text: qsTr("About Squig Effects")
                        icon.name: "help-about-symbolic"
                        displayHint: Kirigami.DisplayHint.AlwaysHide
                        onTriggered: main.pageStack.pushDialogLayer(aboutPage)
                    },
                    Kirigami.Action {
                        text: qsTr("Quit")
                        icon.name: "application-exit-symbolic"
                        displayHint: Kirigami.DisplayHint.AlwaysHide
                        onTriggered: main.close()
                    }
                ]
            }
        }
    }
}
