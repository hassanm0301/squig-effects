// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound
import QtQml
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import org.kde.kirigamiaddons.settings as KirigamiSettings
import io.github.squigeffects

KirigamiSettings.ConfigurationView {
    id: view

    title: qsTr("Preferences")
    modules: [
        KirigamiSettings.ConfigurationModule {
            moduleId: "library"
            icon.name: "user-bookmarks-symbolic"
            text: qsTr("Library")
            page: () => view.libraryPage
        },
        KirigamiSettings.ConfigurationModule {
            moduleId: "backups"
            icon.name: "backup-symbolic"
            text: qsTr("Backups")
            page: () => view.backupsPage
        },
        KirigamiSettings.ConfigurationModule {
            moduleId: "graph"
            icon.name: "office-chart-line"
            text: qsTr("Graph")
            page: () => view.graphPage
        },
        KirigamiSettings.ConfigurationModule {
            moduleId: "autoeq"
            icon.name: "view-media-equalizer"
            text: qsTr("AutoEQ")
            page: () => view.autoEqPage
        },
        KirigamiSettings.ConfigurationModule {
            moduleId: "repos"
            icon.name: "server-database-symbolic"
            text: qsTr("Repos")
            page: () => view.reposPage
        }
    ]

    /// Path of a folder as an address.
    function address(path: string): url {
        return `file://${path.split("/").map(encodeURIComponent).join("/")}`;
    }

    component Number: FormCard.AbstractFormDelegate {
        id: row

        property alias number: box.number
        property alias low: box.low
        property alias high: box.high
        property alias step: box.step
        property alias decimals: box.decimals
        property alias unit: box.unit

        signal edited(number: real)

        background: null
        focusPolicy: Qt.NoFocus
        contentItem: RowLayout {
            Controls.Label {
                Layout.fillWidth: true
                text: row.text
                wrapMode: Text.Wrap
            }
            NumberBox {
                id: box
                Accessible.name: row.text
                onEdited: number => row.edited(number)
            }
        }
    }

    readonly property Component libraryPage: Component {
        FormCard.FormCardPage {
            id: page

            property string chosen

            title: qsTr("Library")

            FolderDialog {
                id: folders
                currentFolder: view.address(App.preferences.library)
                onAccepted: {
                    page.chosen = decodeURIComponent(`${selectedFolder}`.replace(/^file:\/\//, ""));
                    question.open();
                }
            }
            Kirigami.PromptDialog {
                id: question

                title: qsTr("Move Your EQs?")
                subtitle: qsTr("New EQs will be saved in %1. What about the ones you have?").arg(page.chosen)
                standardButtons: Kirigami.Dialog.NoButton
                customFooterActions: [
                    Kirigami.Action {
                        icon.name: "folder-symbolic"
                        text: qsTr("Move Existing EQs")
                        onTriggered: {
                            question.close();
                            App.send("libraryFolder", { "folder": page.chosen, "move": true });
                        }
                    },
                    Kirigami.Action {
                        text: qsTr("Use the New Folder as It Is")
                        onTriggered: {
                            question.close();
                            App.send("libraryFolder", { "folder": page.chosen, "move": false });
                        }
                    }
                ]
            }

            FormCard.FormHeader {
                title: qsTr("Folder for your EQs")
            }
            FormCard.FormCard {
                FormCard.FormTextDelegate {
                    text: App.preferences.library
                    description: qsTr("It has one folder for each repo, and in there one for each model.")
                }
                FormCard.FormDelegateSeparator {}
                FormCard.FormButtonDelegate {
                    icon.name: "folder-symbolic"
                    text: App.preferences.moving ? qsTr("Moving…") : qsTr("Change…")
                    enabled: !App.preferences.moving
                    onClicked: folders.open()
                }
                FormCard.FormDelegateSeparator {}
                FormCard.FormButtonDelegate {
                    icon.name: "folder-open-symbolic"
                    text: qsTr("Open folder")
                    onClicked: Qt.openUrlExternally(view.address(App.preferences.library))
                }
            }
        }
    }

    readonly property Component backupsPage: Component {
        FormCard.FormCardPage {
            title: qsTr("Backups")

            Kirigami.PromptDialog {
                id: clear

                title: qsTr("Delete All Backups?")
                subtitle: qsTr("You can no longer bring back the effects that were active before you applied an EQ. Your EQs and your EasyEffects presets are not touched.")
                standardButtons: Kirigami.Dialog.NoButton
                customFooterActions: [
                    Kirigami.Action {
                        icon.name: "edit-delete-symbolic"
                        text: qsTr("Delete")
                        onTriggered: {
                            clear.close();
                            App.send("clearBackups");
                        }
                    },
                    Kirigami.Action {
                        icon.name: "dialog-cancel-symbolic"
                        text: qsTr("Cancel")
                        onTriggered: clear.close()
                    }
                ]
            }

            FormCard.FormHeader {
                title: App.preferences.backups.length === 0 ? qsTr("No backups yet") : qsTr("%1 backups, %2").arg(App.preferences.backups.length).arg(App.size(App.preferences.backupSize))
            }
            FormCard.FormCard {
                FormCard.FormButtonDelegate {
                    icon.name: "folder-open-symbolic"
                    text: qsTr("Open folder")
                    enabled: App.preferences.backups.length > 0
                    onClicked: Qt.openUrlExternally(view.address(App.preferences.backupFolder))
                }
                FormCard.FormDelegateSeparator {}
                FormCard.FormButtonDelegate {
                    icon.name: "edit-delete-symbolic"
                    text: qsTr("Clear backups…")
                    enabled: App.preferences.backups.length > 0
                    onClicked: clear.open()
                }
            }
            FormCard.FormHeader {
                visible: App.preferences.backups.length > 0
                title: qsTr("Made before each change to EasyEffects")
            }
            FormCard.FormCard {
                visible: App.preferences.backups.length > 0

                Repeater {
                    model: App.preferences.backups.length

                    FormCard.AbstractFormDelegate {
                        id: backup

                        required property int index
                        readonly property var row: App.preferences.backups[index] ?? { "time": "", "reason": "", "detail": "", "preset": "", "effects": 0, "id": "" }

                        background: null
                        contentItem: RowLayout {
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 0

                                Controls.Label {
                                    Layout.fillWidth: true
                                    text: new Date(backup.row.time).toLocaleString(Qt.locale(), Locale.ShortFormat)
                                }
                                Controls.Label {
                                    Layout.fillWidth: true
                                    text: {
                                        const before = backup.row.preset === "" ? qsTr("%n effect(s)", "", backup.row.effects) : backup.row.preset;
                                        switch (backup.row.reason) {
                                        case "apply":
                                            return qsTr("%1, before applying %2").arg(before).arg(backup.row.detail);
                                        case "restore":
                                            return qsTr("%1, before restoring").arg(before);
                                        }
                                        return qsTr("%1, before a live preview").arg(before);
                                    }
                                    textFormat: Text.PlainText
                                    wrapMode: Text.Wrap
                                    font: Kirigami.Theme.smallFont
                                    color: Kirigami.Theme.disabledTextColor
                                }
                            }
                            Controls.Button {
                                icon.name: "edit-undo-symbolic"
                                text: qsTr("Restore")
                                enabled: App.running && App.status.busy === null
                                onClicked: App.send("restore", { "backup": backup.row.id })
                            }
                        }
                    }
                }
            }
        }
    }

    readonly property Component graphPage: Component {
        FormCard.FormCardPage {
            title: qsTr("Graph")

            FormCard.FormHeader {
                title: qsTr("Curves")
            }
            FormCard.FormCard {
                FormCard.FormComboBoxDelegate {
                    readonly property list<string> modes: ["repo", "db", "hz"]

                    text: qsTr("Normalise")
                    displayMode: FormCard.FormComboBoxDelegate.ComboBox
                    editable: false
                    model: [qsTr("As the repo"), qsTr("Equal loudness"), qsTr("At a frequency")]
                    currentIndex: App.graph.normalization.own ? modes.indexOf(App.graph.normalization.mode) : 0
                    onActivated: index => App.send("normalization", { "mode": modes[index] })
                }
                Number {
                    readonly property bool loudness: App.graph.normalization.mode === "db"

                    text: loudness ? qsTr("Loudness") : qsTr("Frequency")
                    enabled: App.graph.normalization.own
                    number: App.graph.normalization.value
                    low: loudness ? 0 : 20
                    high: loudness ? 100 : 20000
                    unit: loudness ? qsTr("dB") : qsTr("Hz")
                    onEdited: number => App.send("normalization", { "mode": App.graph.normalization.mode, "value": number })
                }
                FormCard.FormDelegateSeparator {}
                Number {
                    text: qsTr("Smoothing")
                    number: App.graph.smoothing
                    low: 0
                    high: 20
                    step: 0.5
                    decimals: 1
                    onEdited: number => App.send("smoothing", { "level": number })
                }
            }
            FormCard.FormHeader {
                title: qsTr("Playback")
            }
            FormCard.FormCard {
                FormCard.FormComboBoxDelegate {
                    readonly property list<int> rates: [44100, 48000, 88200, 96000, 176400, 192000]

                    text: qsTr("Sample rate")
                    description: qsTr("The graph shows filters as they work at this rate. EasyEffects always uses the real one. Between 48 kHz and 96 kHz or more, treble bands differ by up to about 1 dB.")
                    displayMode: FormCard.FormComboBoxDelegate.ComboBox
                    editable: false
                    model: rates.map(rate => qsTr("%1 kHz").arg(App.number(rate / 1000, rate % 1000 === 0 ? 0 : 1)))
                    currentIndex: rates.indexOf(App.graph.sampleRate)
                    onActivated: index => App.send("sampleRate", { "rate": rates[index] })
                }
            }
        }
    }

    readonly property Component autoEqPage: Component {
        FormCard.FormCardPage {
            id: page

            readonly property var limits: App.preferences.autoeq

            function change(name: string, index: int, value: real) {
                const limits = JSON.parse(JSON.stringify(page.limits));
                if (index < 0)
                    limits[name] = value;
                else
                    limits[name][index] = value;
                App.send("autoEqLimits", { "limits": limits });
            }

            title: qsTr("AutoEQ")

            FormCard.FormHeader {
                title: qsTr("Limits for the filters")
            }
            FormCard.FormCard {
                Number {
                    text: qsTr("Number of bands")
                    low: 1
                    high: 20
                    number: page.limits.bands
                    onEdited: number => page.change("bands", -1, number)
                }
                Number {
                    text: qsTr("Lowest frequency")
                    low: 20
                    high: 20000
                    unit: qsTr("Hz")
                    number: page.limits.freq[0]
                    onEdited: number => page.change("freq", 0, number)
                }
                Number {
                    text: qsTr("Highest frequency")
                    low: 20
                    high: 20000
                    unit: qsTr("Hz")
                    number: page.limits.freq[1]
                    onEdited: number => page.change("freq", 1, number)
                }
                Number {
                    text: qsTr("Lowest gain")
                    low: -20
                    high: 20
                    step: 0.5
                    decimals: 1
                    unit: qsTr("dB")
                    number: page.limits.gain[0]
                    onEdited: number => page.change("gain", 0, number)
                }
                Number {
                    text: qsTr("Highest gain")
                    low: -20
                    high: 20
                    step: 0.5
                    decimals: 1
                    unit: qsTr("dB")
                    number: page.limits.gain[1]
                    onEdited: number => page.change("gain", 1, number)
                }
                Number {
                    text: qsTr("Lowest Q")
                    low: 0.1
                    high: 5
                    step: 0.1
                    decimals: 1
                    number: page.limits.q[0]
                    onEdited: number => page.change("q", 0, number)
                }
                Number {
                    text: qsTr("Highest Q")
                    low: 0.1
                    high: 5
                    step: 0.1
                    decimals: 1
                    number: page.limits.q[1]
                    onEdited: number => page.change("q", 1, number)
                }
            }
        }
    }

    readonly property Component reposPage: Component {
        FormCard.FormCardPage {
            title: qsTr("Repos")

            FormCard.FormHeader {
                title: qsTr("Repos you added")
            }
            FormCard.FormCard {
                FormCard.FormTextDelegate {
                    visible: App.repos.custom.length === 0
                    text: qsTr("None")
                    description: qsTr("Add one under Browse, in the list of repos.")
                }
                Repeater {
                    model: App.repos.custom.length

                    FormCard.FormTextDelegate {
                        id: custom

                        required property int index
                        readonly property var row: App.repos.custom[index] ?? { "name": "", "url": "", "id": "" }

                        text: row.name
                        description: row.url
                        trailing: RowButton {
                            icon.name: "edit-delete-symbolic"
                            text: qsTr("Remove %1").arg(custom.row.name)
                            onClicked: App.send("removeRepo", { "id": custom.row.id })
                        }
                    }
                }
            }
            FormCard.FormHeader {
                title: qsTr("Downloaded data")
            }
            FormCard.FormCard {
                FormCard.FormButtonDelegate {
                    icon.name: "view-refresh-symbolic"
                    text: qsTr("Refresh the list of repos")
                    enabled: !App.repos.loading
                    onClicked: App.send("refreshSites")
                }
                FormCard.FormDelegateSeparator {}
                FormCard.FormButtonDelegate {
                    icon.name: "edit-clear-all-symbolic"
                    text: qsTr("Clear cache")
                    description: qsTr("%1 of lists and measurements").arg(App.size(App.preferences.cache))
                    enabled: App.preferences.cache > 0
                    onClicked: App.send("clearCache")
                }
            }
        }
    }
}
