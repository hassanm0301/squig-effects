// SPDX-License-Identifier: GPL-3.0-or-later
// A spinner for work that takes longer than a moment.
import QtQuick
import QtQuick.Controls as Controls

Controls.BusyIndicator {
    id: spinner

    property bool late: false

    visible: running && late
    onRunningChanged: late = false

    Timer {
        interval: 300
        running: spinner.running
        onTriggered: spinner.late = true
    }
}
