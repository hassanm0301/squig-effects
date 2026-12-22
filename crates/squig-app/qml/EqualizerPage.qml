// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import io.github.squigeffects

Item {
    id: page

    readonly property var eq: App.equalizer

    signal browse

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        visible: !page.eq.open
        icon.name: "view-media-equalizer"
        text: qsTr("No model chosen")
        explanation: qsTr("Choose a headphone or earphone first. Its curve shows what your EQ does.")
        helpfulAction: Kirigami.Action {
            icon.name: "audio-headphones-symbolic"
            text: qsTr("Browse Models")
            onTriggered: page.browse()
        }
    }

    BandDialog {
        id: bandDialog
    }

    Controls.ScrollView {
        id: scroll

        anchors.fill: parent
        visible: page.eq.open
        contentWidth: availableWidth
        // Fills the page, and scrolls if a small window has no room for everything.
        contentHeight: Math.max(page.height, column.implicitHeight + 2 * column.y)
        // In a small window the panel for listening is below the bands.
        onContentHeightChanged: if (App.listening)
            (contentItem as Flickable).contentY = contentHeight - page.height

        ColumnLayout {
            id: column

            x: Kirigami.Units.largeSpacing
            y: Kirigami.Units.largeSpacing
            width: scroll.availableWidth - 2 * x
            height: scroll.contentHeight - 2 * y
            spacing: Kirigami.Units.largeSpacing

            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.largeSpacing

                ColumnLayout {
                    spacing: 0

                    Controls.Label {
                        text: qsTr("Name")
                        font: Kirigami.Theme.smallFont
                    }
                    RowLayout {
                        Controls.TextField {
                            id: name

                            Layout.fillWidth: true
                            Layout.preferredWidth: Kirigami.Units.gridUnit * 12
                            Layout.minimumWidth: Kirigami.Units.gridUnit * 6
                            maximumLength: 100
                            text: page.eq.name ?? ""
                            Accessible.name: qsTr("Name of the EQ")
                            onTextEdited: App.send("renameEq", { "name": text })
                        }
                        Rectangle {
                            implicitWidth: Kirigami.Units.smallSpacing * 2
                            implicitHeight: implicitWidth
                            radius: width / 2
                            color: Kirigami.Theme.neutralTextColor
                            opacity: page.eq.dirty ? 1 : 0
                            Accessible.role: Accessible.Indicator
                            Accessible.name: page.eq.dirty ? qsTr("Unsaved changes") : ""

                            HoverHandler {
                                id: dot
                            }
                            Controls.ToolTip.visible: dot.hovered && page.eq.dirty
                            Controls.ToolTip.text: qsTr("Unsaved changes")
                        }
                    }
                }
                ColumnLayout {
                    spacing: 0

                    Controls.Label {
                        text: qsTr("Bands")
                        font: Kirigami.Theme.smallFont
                    }
                    NumberBox {
                        Layout.preferredWidth: Kirigami.Units.gridUnit * 5
                        low: 1
                        high: page.eq.maxBands
                        number: page.eq.bands?.length ?? 1
                        Accessible.name: qsTr("Number of bands")
                        onEdited: number => App.send("bandCount", { "count": number })
                    }
                }
                ColumnLayout {
                    spacing: 0

                    Controls.Label {
                        text: qsTr("Preamp")
                        font: Kirigami.Theme.smallFont
                    }
                    RowLayout {
                        NumberBox {
                            enabled: !(page.eq.preamp?.auto ?? true)
                            low: -36
                            high: 36
                            step: 0.1
                            decimals: 1
                            unit: qsTr("dB")
                            number: page.eq.preamp?.db ?? 0
                            Accessible.name: qsTr("Preamp")
                            onEdited: number => App.send("preamp", { "db": number })
                        }
                        Controls.Switch {
                            text: qsTr("Automatic")
                            checked: page.eq.preamp?.auto ?? true
                            onToggled: {
                                App.send("preamp", { "auto": checked });
                                checked = Qt.binding(() => page.eq.preamp?.auto ?? true);
                            }

                            Controls.ToolTip.visible: hovered
                            Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
                            Controls.ToolTip.text: qsTr("Lowers the level just enough that boosted bands cannot distort")
                        }
                        Kirigami.Icon {
                            visible: page.eq.preamp?.clips ?? false
                            source: "data-warning"
                            color: Kirigami.Theme.neutralTextColor
                            implicitWidth: Kirigami.Units.iconSizes.smallMedium
                            implicitHeight: implicitWidth
                            Accessible.name: clipping.text

                            HoverHandler {
                                id: clipHover
                            }
                            Controls.ToolTip {
                                id: clipping
                                visible: clipHover.hovered
                                text: qsTr("Loud music may distort. %1 or less is safe.").arg(App.decibels(page.eq.preamp?.safe ?? 0))
                            }
                        }
                    }
                }
                Item {
                    Layout.fillWidth: true
                }
            }

            Kirigami.AbstractCard {
                Layout.fillHeight: true
                Layout.maximumHeight: Kirigami.Units.gridUnit * 28
                Layout.maximumWidth: bands.contentWidth + leftPadding + rightPadding
                Layout.fillWidth: true
                Layout.minimumHeight: Kirigami.Units.gridUnit * 9

                contentItem: ListView {
                    id: bands

                    orientation: ListView.Horizontal
                    clip: true
                    model: page.eq.bands?.length ?? 0
                    boundsBehavior: Flickable.StopAtBounds
                    // Dragging must move the sliders and not the list.
                    interactive: false

                    Controls.ScrollBar.horizontal: Controls.ScrollBar {
                        id: bar
                        policy: bands.contentWidth > bands.width ? Controls.ScrollBar.AlwaysOn : Controls.ScrollBar.AlwaysOff
                    }

                    WheelHandler {
                        acceptedModifiers: Qt.NoModifier
                        enabled: bands.contentWidth > bands.width
                        onWheel: event => {
                            const delta = event.angleDelta.x !== 0 ? event.angleDelta.x : event.angleDelta.y;
                            bands.contentX = Math.max(0, Math.min(bands.contentWidth - bands.width, bands.contentX - delta));
                        }
                    }

                    delegate: Band {
                        height: ListView.view.height - (bar.visible ? bar.height : 0)
                        onEditRequested: bandDialog.show(index)
                    }
                }
            }

            Listen {
                Layout.fillWidth: true
                visible: App.listening
            }

            Item {
                Layout.fillHeight: true
                Layout.preferredHeight: 0
            }
        }
    }
}
