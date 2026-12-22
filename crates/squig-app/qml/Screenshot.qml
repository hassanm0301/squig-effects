// SPDX-License-Identifier: GPL-3.0-or-later
// Saves a picture of one page and quits. Loaded by the --screenshot option only.
import QtQuick
import QtTest
import io.github.squigeffects

TestCase {
    id: script

    required property var window

    when: false

    Component.onCompleted: {
        window.page = Math.max(0, ["browse", "equalizer", "library"].indexOf(Backend.screenshotPage));
        timer.start();
    }

    Timer {
        id: timer
        interval: 1000
        onTriggered: {
            script.grabImage(script.window.everything).save(Backend.screenshotFile);
            Qt.quit();
        }
    }
}
