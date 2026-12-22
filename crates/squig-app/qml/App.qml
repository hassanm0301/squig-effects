// SPDX-License-Identifier: GPL-3.0-or-later
// What the app shows and the way to ask it for something. All pages use this.
pragma Singleton
import QtQuick
import io.github.squigeffects

QtObject {
    id: app

    readonly property var status: JSON.parse(Backend.status)
    readonly property var repos: JSON.parse(Backend.repos)
    readonly property var repo: JSON.parse(Backend.repo)
    readonly property var models: JSON.parse(Backend.models)
    readonly property var curves: JSON.parse(Backend.curves)
    readonly property var targets: JSON.parse(Backend.targets)
    readonly property var graph: JSON.parse(Backend.graph)
    readonly property var equalizer: JSON.parse(Backend.equalizer)
    readonly property var library: JSON.parse(Backend.library)
    readonly property var apply: JSON.parse(Backend.apply)
    readonly property var preferences: JSON.parse(Backend.preferences)

    readonly property var sound: JSON.parse(Backend.sound)

    readonly property bool running: status.effects.state === "running"

    /// Whether the *Listen* panel is open.
    property bool listening: false

    /// Number of the current drag. All changes of one drag are undone together.
    property int gesture: 0

    function send(action: string, values: var) {
        Backend.send(JSON.stringify(Object.assign({ "action": action }, values)));
    }

    /// Translates a message that Rust has written.
    function sentence(message: var): string {
        if (!message)
            return "";
        let text = qsTranslate("Messages", message.text);
        (message.args ?? []).forEach((value, i) => text = text.replace(`%${i + 1}`, () => value));
        return text;
    }

    /// A name from outside as the text of a button. A single & would mark a shortcut.
    function label(name: string): string {
        return name.replace(/&/g, "&&");
    }

    function number(value: real, decimals: int): string {
        return Number(value).toLocaleString(Qt.locale(), "f", decimals);
    }

    function decibels(value: real): string {
        return qsTr("%1 dB").arg(number(value, 1));
    }

    function frequency(value: real): string {
        if (value < 1000)
            return qsTr("%1 Hz").arg(number(value, value < 100 && value % 1 !== 0 ? 1 : 0));
        return qsTr("%1 kHz").arg(number(value / 1000, value % 1000 === 0 ? 0 : value % 100 === 0 ? 1 : 2));
    }

    function size(bytes: real): string {
        return Qt.locale().formattedDataSize(bytes, 1, Locale.DataSizeSIFormat);
    }

    function openLink(link: string) {
        Qt.openUrlExternally(link);
    }
}
