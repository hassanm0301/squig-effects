// SPDX-License-Identifier: GPL-3.0-or-later
// Chooses the target of the equalizer.
import QtQuick
import QtQuick.Controls as Controls
import io.github.squigeffects

Controls.ComboBox {
    readonly property var targets: App.equalizer.targets ?? []

    model: [qsTr("None"), ...targets.map(target => target.label)]
    currentIndex: targets.findIndex(target => target.name === App.equalizer.target) + 1
    Accessible.name: qsTr("Target")
    onActivated: index => App.send("equalizerTarget", { "name": index === 0 ? "" : targets[index - 1].name })
}
