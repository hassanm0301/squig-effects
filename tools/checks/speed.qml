// SPDX-License-Identifier: GPL-3.0-or-later
// Measures how long the window takes from a click or a mouse movement to the finished picture.
import QtQuick
import io.github.squigeffects

Driver {
    id: t

    property double started: 0
    property bool drawn: false
    property var times: []

    function row(name: string): var {
        return App.curves.rows.find(row => row.name === name);
    }

    function begin() {
        drawn = false;
        started = Date.now();
    }

    /// Waits for the next finished picture.
    function finish() {
        while (!drawn && Date.now() - started < 2000)
            wait(0);
        times.push(Date.now() - started);
    }

    function report(what: string, limit: real) {
        const sorted = [...times].sort((a, b) => a - b);
        const typical = sorted[Math.floor(sorted.length / 2)];
        const slow = sorted[Math.floor(sorted.length * 0.95)];
        console.info(`${what}: typical ${typical} ms, 95 % within ${slow} ms, longest ${sorted[sorted.length - 1]} ms (${times.length} times)`);
        expect(slow <= limit, `${what} takes more than ${limit} ms`);
        times = [];
    }

    /// Clicks a model in the list and waits until the picture with its curve is finished.
    function show(name: string) {
        const entry = control(name);
        const x = entry.width / 3;
        begin();
        mouseClick(entry, x, entry.height / 2);
        while (!App.graph.lines.some(line => line.name.startsWith(name)) && Date.now() - started < 2000)
            wait(0);
        drawn = false;
        finish();
    }

    Connections {
        target: t.window

        function onFrameSwapped() {
            t.drawn = true;
        }
    }

    steps: [
        { "name": "compare four models", "ready": () => App.curves.rows.length > 1 && !App.curves.rows.some(row => row.loading), "run": () => {
            [2, 3, 4].forEach(phone => App.send("show", { "phone": phone, "add": true }));
            App.curves.rows.filter(row => row.kind === "phone").forEach(row => App.send("pin", { "key": row.key }));
            App.send("search", { "text": "moss" });
        } },
        { "name": "load two models", "ready": () => App.curves.rows.length > 4 && control("Hinterland Moss"), "run": () => {
            show("Hinterland Moss");
            show("Hinterland Moss Wireless");
            times = [];
        } },
        { "name": "click them again", "run": () => {
            for (let i = 0; i < 20; ++i)
                show(i % 2 ? "Hinterland Moss Wireless" : "Hinterland Moss");
            report("click on a known model", 100);
        } },
        { "name": "equalize", "run": () => App.send("equalize", { "key": App.curves.rows[0].key }) },
        { "name": "drag a band", "ready": () => App.equalizer.open && waited > 500, "run": () => {
            const handle = find(item => item.Accessible?.name === "Band 6");
            const plot = handle.parent;
            const { x, y } = handle;
            mousePress(handle, 0, 0);
            for (let i = 1; i <= 200; ++i) {
                begin();
                mouseMove(plot, x + 60 * Math.sin(i / 10), y - 50 * Math.sin(i / 15), 0, Qt.LeftButton);
                finish();
            }
            mouseRelease(handle, 0, 0);
            expect(band(6).gain !== 0, "the band did not move");
            report("frame while dragging", 33);
        } }
    ]
}
