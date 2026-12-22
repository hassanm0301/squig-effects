// SPDX-License-Identifier: GPL-3.0-or-later
// Accepts the offer to restore the effects after a crash.
import QtQuick
import io.github.squigeffects

Driver {
    steps: [
        { "name": "see the question", "ready": () => App.status.interrupted, "run": () => console.info(`backup of: ${App.status.interrupted.preset}`) },
        { "name": "press Restore My Effects", "ready": () => control("Restore My Effects")?.enabled, "run": () => press("Restore My Effects") },
        {
            "name": "read the message",
            "ready": () => App.status.busy === null && App.status.messages.length > 0,
            "patience": 20000,
            "run": () => {
                console.info(`message: ${messages()}`);
                expect(App.status.interrupted === null, "the question is still open");
            }
        }
    ]
}
