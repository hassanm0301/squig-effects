// SPDX-License-Identifier: GPL-3.0-or-later
// A curve that is on the graph.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import io.github.squigeffects

Controls.Control {
    id: control

    required property int index
    readonly property var row: App.curves.rows[index] ?? { "key": -1, "name": "", "kind": "target", "color": "black" }
    readonly property bool isPhone: row.kind === "phone"

    /// The user wants this curve as a file.
    signal save

    function change(action: string, values: var) {
        App.send(action, Object.assign({ "key": control.row.key }, values));
    }

    hoverEnabled: true
    padding: Kirigami.Units.smallSpacing
    leftPadding: Kirigami.Units.largeSpacing
    rightPadding: Kirigami.Units.largeSpacing

    background: Rectangle {
        color: Kirigami.Theme.hoverColor
        opacity: control.hovered ? 0.12 : 0
    }

    contentItem: ColumnLayout {
        spacing: Kirigami.Units.smallSpacing

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing

            Controls.AbstractButton {
                id: swatch

                implicitWidth: Kirigami.Units.gridUnit * 1.2
                implicitHeight: implicitWidth
                text: qsTr("Change the colour of %1").arg(control.row.name)
                Accessible.name: text
                onClicked: control.change("recolor")

                background: Rectangle {
                    radius: Kirigami.Units.cornerRadius
                    color: control.row.color
                    opacity: control.row.hidden ? 0.4 : 1
                    border {
                        width: swatch.visualFocus ? 2 : 0
                        color: Kirigami.Theme.focusColor
                    }
                }

                Controls.ToolTip.visible: hovered
                Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
                Controls.ToolTip.text: qsTr("Change the colour")
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0

                Controls.Label {
                    Layout.fillWidth: true
                    text: control.row.name
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    opacity: control.row.hidden ? 0.6 : 1
                }
                Controls.Label {
                    Layout.fillWidth: true
                    visible: text !== ""
                    text: control.row.error ? App.sentence(control.row.error) : [control.row.repo, control.row.price].filter(part => part).join(" · ")
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    font: Kirigami.Theme.smallFont
                    color: control.row.error ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.disabledTextColor
                }
            }

            Delayed {
                implicitWidth: Kirigami.Units.iconSizes.smallMedium
                implicitHeight: implicitWidth
                running: control.row.loading ?? false
            }

            Kirigami.Icon {
                id: warning

                visible: control.row.imbalance ?? false
                source: "data-warning"
                color: Kirigami.Theme.neutralTextColor
                implicitWidth: Kirigami.Units.iconSizes.smallMedium
                implicitHeight: implicitWidth
                Accessible.name: qsTr("Left and right differ a lot")

                HoverHandler {
                    id: warningHover
                }
                Controls.ToolTip.visible: warningHover.hovered
                Controls.ToolTip.text: qsTr("Left and right differ a lot")
            }

            RowButton {
                visible: control.row.error ? true : false
                icon.name: "view-refresh-symbolic"
                text: qsTr("Try again")
                onClicked: control.change("retry")
            }
            RowButton {
                visible: control.isPhone
                enabled: !control.row.error
                icon.name: "view-media-equalizer"
                text: qsTr("Equalize")
                onClicked: control.change("equalize")
            }
            RowButton {
                enabled: !control.row.error
                icon.name: "format-align-vertical-center"
                text: qsTr("Use as a baseline")
                checkable: true
                checked: control.row.baseline ?? false
                onClicked: control.change("baseline")
            }
            RowButton {
                visible: control.isPhone
                icon.name: "window-pin"
                text: qsTr("Keep when another model is chosen")
                checkable: true
                checked: control.row.pinned ?? false
                onClicked: control.change("pin")
            }
            RowButton {
                icon.name: control.row.hidden ? "view-hidden" : "view-visible"
                text: qsTr("Hide")
                checkable: true
                checked: control.row.hidden ?? false
                onClicked: control.change("hide")
            }
            RowButton {
                visible: (control.row.saveAs ?? null) !== null
                enabled: !control.row.error
                icon.name: "document-save-symbolic"
                text: qsTr("Save as a text file")
                onClicked: control.save()
            }
            RowButton {
                visible: control.row.kind !== "eq"
                icon.name: "list-remove-symbolic"
                text: qsTr("Remove from the graph")
                onClicked: control.change("remove")
            }
        }

        Flow {
            Layout.fillWidth: true
            Layout.leftMargin: Kirigami.Units.gridUnit * 1.2 + Kirigami.Units.smallSpacing
            visible: control.isPhone && !control.row.error
            spacing: Kirigami.Units.smallSpacing

            Controls.ComboBox {
                visible: (control.row.variants?.length ?? 0) > 1
                width: Math.min(implicitWidth, Kirigami.Units.gridUnit * 14)
                model: control.row.variants ?? []
                currentIndex: control.row.variant ?? 0
                Accessible.name: qsTr("Variant")
                onActivated: index => control.change("variant", { "variant": index })
            }
            Controls.ComboBox {
                readonly property list<string> sides: ["both", "average", "left", "right"]

                visible: control.row.sides ?? false
                model: [qsTr("Left and right"), qsTr("Average"), qsTr("Left"), qsTr("Right")]
                currentIndex: sides.indexOf(control.row.side ?? "both")
                Accessible.name: qsTr("Channel")
                onActivated: index => control.change("side", { "side": sides[index] })
            }
            Controls.ComboBox {
                visible: (control.row.samples ?? 0) > 1
                model: [qsTr("Average of samples"), qsTr("All samples"), ...Array.from({ "length": control.row.samples ?? 0 }, (_, i) => qsTr("Sample %1").arg(i + 1))]
                currentIndex: control.row.sample === "all" ? 1 : control.row.sample === "average" ? 0 : (control.row.sample ?? 0) + 2
                Accessible.name: qsTr("Sample")
                onActivated: index => control.change("sample", { "sample": index === 0 ? "average" : index === 1 ? "all" : index - 2 })
            }
            Controls.ComboBox {
                readonly property var names: control.row.compensations ?? []

                visible: names.length > 0
                width: Math.min(implicitWidth, Kirigami.Units.gridUnit * 14)
                model: [qsTr("No compensation"), ...names]
                currentIndex: names.indexOf(control.row.compensation ?? "") + 1
                Accessible.name: qsTr("Compensation")
                onActivated: index => {
                    control.change("compensate", { "target": index === 0 ? "" : names[index - 1] });
                    currentIndex = Qt.binding(() => names.indexOf(control.row.compensation ?? "") + 1);
                }

                Controls.ToolTip.visible: hovered
                Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
                Controls.ToolTip.text: qsTr("Subtract a target from the measurement")
            }
            NumberBox {
                number: control.row.offset ?? 0
                low: -100
                high: 100
                step: 0.5
                decimals: 1
                unit: qsTr("dB")
                Accessible.name: qsTr("Offset")
                onEdited: number => control.change("offset", { "offset": number })

                Controls.ToolTip.visible: hovered
                Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
                Controls.ToolTip.text: qsTr("Move the curve up or down")
            }
            Controls.Label {
                visible: (control.row.score ?? null) !== null
                height: Kirigami.Units.gridUnit * 1.8
                verticalAlignment: Text.AlignVCenter
                // A small number means stars. Everything else is shown as written.
                text: /^[1-5]$/.test(control.row.score ?? "") ? "★".repeat(control.row.score) + "☆".repeat(5 - control.row.score) : control.row.score ?? ""
                textFormat: Text.PlainText
                Accessible.name: qsTr("Score: %1").arg(control.row.score ?? "")
            }
            Controls.ToolButton {
                visible: (control.row.review ?? null) !== null
                icon.name: "globe"
                text: qsTr("Review")
                onClicked: App.openLink(control.row.review)
            }
            Controls.ToolButton {
                visible: (control.row.shop ?? null) !== null
                icon.name: "globe"
                text: qsTr("Shop")
                onClicked: App.openLink(control.row.shop)
            }
        }
    }
}
