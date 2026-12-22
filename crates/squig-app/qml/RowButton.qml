// SPDX-License-Identifier: GPL-3.0-or-later
// A small button with an icon and its name as a tool tip.
import QtQuick
import QtQuick.Controls as Controls
import org.kde.kirigami as Kirigami

Controls.ToolButton {
    display: Controls.ToolButton.IconOnly
    Controls.ToolTip.visible: hovered
    Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
    Controls.ToolTip.text: text
}
