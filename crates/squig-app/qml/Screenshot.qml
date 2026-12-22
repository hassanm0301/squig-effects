// SPDX-License-Identifier: GPL-3.0-or-later
// Saves a picture of one page and quits. Loaded by the --screenshot option only.
import QtQuick
import QtTest
import io.github.squigeffects

TestCase {
    id: script

    required property var window

    when: false

    function prepare() {
        if (Backend.screenshotPage === "equalizer") {
            const gains = [3.4, 2.1, -1.2, -2.6, 0.4, 1.8, -3.1, 2.4, -1.5, 0];
            App.send("page", { "page": "equalizer" });
            App.send("renameEq", { "name": "Warm" });
            gains.forEach((gain, band) => App.send("changeBand", { "band": band, "gain": gain }));
            App.send("selectBand", { "band": 6 });
        } else {
            App.send("page", { "page": Backend.screenshotPage });
        }
    }

    Timer {
        property bool prepared: false

        interval: 400
        repeat: true
        running: true
        onTriggered: {
            if (App.curves.rows.length === 0 || App.curves.rows.some(row => row.loading))
                return;
            if (!prepared) {
                prepared = true;
                script.prepare();
                return;
            }
            script.grabImage(script.window.everything).save(Backend.screenshotFile);
            Qt.exit(0);
        }
    }
}
