// SPDX-License-Identifier: GPL-3.0-or-later
// The frequency graph. All positions come from Rust in pixels of the plot.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtQuick.Shapes
import org.kde.kirigami as Kirigami
import io.github.squigeffects

Rectangle {
    id: graph

    /// The curve to stand out, chosen outside of the graph.
    property int highlighted: -1
    /// Whether points can be added.
    property bool editing: false
    property bool dragging: false
    readonly property var readout: hover.hovered && !dragging ? JSON.parse(reading || "null") : null
    readonly property int strong: readout?.nearest ?? highlighted
    property string reading

    Kirigami.Theme.colorSet: Kirigami.Theme.View
    Kirigami.Theme.inherit: false
    color: Kirigami.Theme.backgroundColor
    Accessible.role: Accessible.Chart
    Accessible.name: qsTr("Frequency graph")
    Accessible.description: App.graph.lines.map(line => line.name).join(", ")

    function sendArea() {
        if (plot.width > 0 && plot.height > 0)
            App.send("area", {
                "left": 0,
                "top": 0,
                "width": plot.width,
                "height": plot.height,
                "label": widest.width + Kirigami.Units.smallSpacing
            });
    }

    /// The names on the curves. Rust needs their sizes to find a place for them.
    readonly property string titles: App.graph.labels ? JSON.stringify([...new Set(App.graph.lines.map(line => line.title))]) : ""
    readonly property real labelLimit: Math.round(plot.width * 0.4)

    function sendLabelSizes() {
        if (titles === "")
            return;
        const sizes = {};
        for (const title of JSON.parse(titles)) {
            const width = Math.ceil(names.advanceWidth(title)) + Kirigami.Units.smallSpacing * 2;
            sizes[title] = [Math.min(width, labelLimit), Math.ceil(names.height)];
        }
        App.send("labelSizes", { "sizes": sizes });
    }

    onTitlesChanged: Qt.callLater(sendLabelSizes)
    onLabelLimitChanged: Qt.callLater(sendLabelSizes)

    FontMetrics {
        id: names
        font: Kirigami.Theme.smallFont
    }
    TextMetrics {
        id: widest
        font: Kirigami.Theme.smallFont
        text: "0000"
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Kirigami.Units.smallSpacing
        spacing: 0

        GraphToolBar {
            Layout.fillWidth: true
        }

        Item {
            id: plot

            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.leftMargin: widest.width
            Layout.rightMargin: Kirigami.Units.gridUnit
            Layout.topMargin: Kirigami.Units.smallSpacing
            Layout.bottomMargin: widest.height + Kirigami.Units.smallSpacing
            onWidthChanged: graph.sendArea()
            onHeightChanged: graph.sendArea()

            Repeater {
                model: App.graph.axes.x.length

                Rectangle {
                    id: column

                    required property int index
                    readonly property var tick: App.graph.axes.x[index] ?? { "at": 0, "label": "", "major": false }

                    x: Math.round(tick.at)
                    width: 1
                    height: plot.height
                    color: Kirigami.Theme.textColor
                    opacity: tick.major ? 0.25 : 0.1
                }
            }

            Repeater {
                model: App.graph.axes.x.length

                Controls.Label {
                    required property int index
                    readonly property var tick: App.graph.axes.x[index] ?? { "at": 0, "label": "" }

                    x: tick.at - width / 2
                    y: plot.height + Kirigami.Units.smallSpacing / 2
                    text: tick.label
                    font: Kirigami.Theme.smallFont
                    color: Kirigami.Theme.disabledTextColor
                }
            }

            Repeater {
                model: App.graph.axes.y.length

                Item {
                    id: row

                    required property int index
                    readonly property var tick: App.graph.axes.y[index] ?? { "at": 0, "label": "", "major": false }

                    y: Math.round(tick.at)
                    width: plot.width

                    Rectangle {
                        width: parent.width
                        height: 1
                        color: Kirigami.Theme.textColor
                        opacity: row.tick.major ? 0.16 : 0.06
                    }
                    Controls.Label {
                        anchors {
                            right: parent.left
                            rightMargin: Kirigami.Units.smallSpacing
                            verticalCenter: parent.top
                        }
                        text: row.tick.label
                        font: Kirigami.Theme.smallFont
                        color: Kirigami.Theme.disabledTextColor
                    }
                }
            }

            Item {
                id: lines

                anchors.fill: parent
                clip: true

                Repeater {
                    model: App.graph.lines.length

                    Shape {
                        id: shape

                        required property int index
                        readonly property var line: App.graph.lines[index] ?? { "key": -2, "color": "black", "stroke": "solid", "weight": "normal", "revision": 0 }
                        readonly property int revision: line.revision
                        readonly property bool dashed: line.stroke === "dashed"
                        readonly property bool dotted: line.stroke === "dotted"
                        readonly property bool dim: line.weight === "dim"
                        readonly property bool chosen: graph.strong === line.key

                        anchors.fill: parent
                        preferredRendererType: Shape.CurveRenderer
                        z: chosen ? 1 : 0
                        opacity: graph.strong >= 0 && !chosen ? 0.3 : dim ? 0.55 : 1

                        ShapePath {
                            strokeColor: shape.line.color
                            strokeWidth: shape.line.weight === "strong" || shape.chosen ? 3 : shape.dashed || shape.dim ? 1.6 : 2.2
                            strokeStyle: shape.dashed || shape.dotted ? ShapePath.DashLine : ShapePath.SolidLine
                            dashPattern: shape.dotted ? [1, 2] : [4, 2]
                            capStyle: ShapePath.FlatCap
                            joinStyle: ShapePath.RoundJoin
                            fillColor: "transparent"

                            PathPolyline {
                                path: shape.revision >= 0 ? Backend.line(shape.index) : []
                            }
                        }
                    }
                }
            }

            Repeater {
                model: App.graph.tags.length

                Controls.Label {
                    id: tag

                    required property int index
                    readonly property var entry: App.graph.tags[index] ?? { "name": "", "color": "black", "x": 0, "y": 0 }

                    x: entry.x
                    y: entry.y
                    width: Math.min(implicitWidth, graph.labelLimit)
                    leftPadding: Kirigami.Units.smallSpacing
                    rightPadding: Kirigami.Units.smallSpacing
                    text: entry.name
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    font: Kirigami.Theme.smallFont
                    color: entry.color

                    background: Rectangle {
                        radius: Kirigami.Units.cornerRadius
                        color: Kirigami.Theme.backgroundColor
                        opacity: 0.7
                    }
                }
            }

            MouseArea {
                anchors.fill: parent
                enabled: graph.editing
                onDoubleClicked: event => App.send("addPoint", { "x": event.x, "y": event.y })
            }

            Repeater {
                id: points

                function goTo(band: int) {
                    App.send("selectBand", { "band": band });
                    points.itemAt(band)?.forceActiveFocus(Qt.ShortcutFocusReason);
                }

                model: App.graph.points.length

                BandPoint {
                    onPressedChanged: graph.dragging = pressed
                    onMoveOn: step => points.goTo((index + step + points.count) % points.count)
                    onRemoved: {
                        const next = Math.max(0, Math.min(index, points.count - 2));
                        App.send("removeBand", { "band": index });
                        points.goTo(next);
                    }
                }
            }

            Rectangle {
                visible: graph.readout !== null
                x: Math.round(graph.readout?.x ?? 0)
                width: 1
                height: plot.height
                color: Kirigami.Theme.textColor
                opacity: 0.6
            }

            HoverHandler {
                id: hover
                onPointChanged: graph.reading = Backend.readout(point.position.x, point.position.y)
            }

            Kirigami.ShadowedRectangle {
                id: box

                readonly property bool onLeft: (graph.readout?.x ?? 0) > plot.width / 2

                visible: graph.readout !== null && graph.readout.levels.length > 0
                x: onLeft ? Kirigami.Units.largeSpacing : plot.width - width - Kirigami.Units.largeSpacing
                y: Kirigami.Units.largeSpacing
                z: 2
                width: levels.implicitWidth + Kirigami.Units.largeSpacing * 2
                height: levels.implicitHeight + Kirigami.Units.smallSpacing * 2
                radius: Kirigami.Units.cornerRadius
                color: Qt.alpha(Kirigami.Theme.backgroundColor, 0.9)
                border {
                    width: 1
                    color: Qt.alpha(Kirigami.Theme.textColor, 0.2)
                }

                ColumnLayout {
                    id: levels

                    anchors.centerIn: parent
                    spacing: 0

                    Controls.Label {
                        text: graph.readout?.frequency ?? ""
                        font.bold: true
                    }
                    Repeater {
                        model: Math.min(graph.readout?.levels.length ?? 0, 10)

                        RowLayout {
                            id: level

                            required property int index
                            readonly property var entry: graph.readout?.levels[index] ?? { "name": "", "color": "black", "level": 0 }

                            Rectangle {
                                implicitWidth: Kirigami.Units.smallSpacing * 2
                                implicitHeight: implicitWidth
                                radius: width / 2
                                color: level.entry.color
                            }
                            Controls.Label {
                                Layout.fillWidth: true
                                Layout.maximumWidth: Kirigami.Units.gridUnit * 14
                                text: level.entry.name
                                textFormat: Text.PlainText
                                font: Kirigami.Theme.smallFont
                                elide: Text.ElideMiddle
                            }
                            Controls.Label {
                                text: App.decibels(level.entry.level)
                                font: Kirigami.Theme.smallFont
                            }
                        }
                    }
                }
            }
        }
    }
}
