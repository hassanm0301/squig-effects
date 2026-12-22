// SPDX-License-Identifier: GPL-3.0-or-later
// Saves a picture of one page and quits. Loaded by the --screenshot option only.
import QtQuick
import QtTest
import io.github.squigeffects

TestCase {
    id: script

    required property var window
    readonly property list<real> warm: [3.4, 2.1, -1.2, -2.6, 0.4, 1.8, -3.1, 2.4, -1.5, 0]
    readonly property list<real> bright: [0, -1.5, -2, 0.5, 0, 1.2, 0.8, 3.2, 2.6, 1.4]

    /// What to do on each page, one step each time everything has loaded.
    readonly property var steps: ({
            "browse": [() => App.send("show", { "phone": 2, "add": true })],
            "equalizer": [() => equalize("Warm", warm), () => App.send("selectBand", { "band": 6 })],
            "library": [
                () => equalize("Warm", warm),
                () => App.send("saveEq"),
                () => App.send("newEq"),
                () => equalize("Bright", bright),
                () => App.send("saveEq"),
                () => App.send("show", { "phone": 12 }),
                () => equalize("Late Night", bright.map(gain => -gain)),
                () => App.send("saveEq"),
                () => App.send("page", { "page": "library" })
            ]
        })[Backend.screenshotPage] ?? []
    property int step: 0

    when: false

    function equalize(name: string, gains: list<real>) {
        App.send("equalize", { "key": App.equalizer.phones[0].key });
        App.send("renameEq", { "name": name });
        gains.forEach((gain, band) => App.send("changeBand", { "band": band, "gain": gain }));
    }

    Timer {
        interval: 200
        repeat: true
        running: true
        onTriggered: {
            if (App.curves.rows.length === 0 || App.curves.rows.some(row => row.loading))
                return;
            if (script.step < script.steps.length) {
                script.steps[script.step++]();
                return;
            }
            // Messages would cover the picture.
            if (App.status.messages.length > 0) {
                App.status.messages.forEach(message => App.send("dismiss", { "id": message.id }));
                interval = 800;
                return;
            }
            script.grabImage(script.window.everything).save(Backend.screenshotFile);
            Qt.exit(0);
        }
    }
}
