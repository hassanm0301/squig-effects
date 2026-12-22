// SPDX-License-Identifier: GPL-3.0-or-later
// Turns the live preview on and goes on changing the EQ until somebody stops the app.
import QtQuick
import io.github.squigeffects

Driver {
    id: t

    property int moves: 0

    steps: [
        { "name": "press Equalize", "ready": () => App.running && control("Equalize")?.enabled, "run": () => press("Equalize") },
        { "name": "press Live Preview", "ready": () => control("Live Preview")?.enabled, "run": () => press("Live Preview") },
        {
            "name": "drag a point",
            "ready": () => App.status.previewing,
            "run": () => {
                const slider = control("Gain of band 6");
                mousePress(slider, slider.width / 2, slider.height / 2);
                move.start();
            }
        },
        { "name": "be stopped", "ready": () => false, "patience": 30000, "run": () => {} }
    ]

    Timer {
        id: move

        interval: 16
        repeat: true
        onTriggered: {
            const slider = t.control("Gain of band 6");
            t.moves += 1;
            t.mouseMove(slider, slider.width / 2, slider.height / 2 + 30 * Math.sin(t.moves / 10), 0, Qt.LeftButton);
            if (t.moves === 30)
                console.info("PREVIEW: now");
        }
    }
}
