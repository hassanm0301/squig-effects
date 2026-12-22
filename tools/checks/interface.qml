// SPDX-License-Identifier: GPL-3.0-or-later
// Uses every part of the window on made-up data.
import QtQuick
import io.github.squigeffects

Driver {
    id: t

    function point(number: int): var {
        return find(item => item.place !== undefined && item.values !== undefined && item.index === number - 1);
    }

    function values(number: int): string {
        const one = band(number);
        return [one.freq, one.gain, one.q].join(" ");
    }

    steps: [
        { "name": "press Equalize", "ready": () => control("Equalize")?.enabled, "run": () => press("Equalize") },
        {
            "name": "type into number boxes",
            "ready": () => control("Settings of band 2"),
            "run": () => press("Settings of band 2")
        },
        {
            "name": "read what was typed",
            "ready": () => control("Gain"),
            "run": () => {
                fill("Gain", "99");
                expect(band(2).gain === 36, "too much gain is not limited");
                fill("Gain", "abc");
                expect(band(2).gain === 36, "letters change the number");
                fill("Gain", "2,5 dB");
                expect(band(2).gain === 2.5, "a decimal comma is not understood");
                fill("Gain", "-4.5");
                expect(band(2).gain === -4.5, "a decimal point is not understood");
                fill("Quality", ".7");
                expect(band(2).q === 0.7, "a number without a zero is not understood");
                fill("Frequency", "3456");
                expect(band(2).freq === 3456, "the frequency is wrong");
                keyClick(Qt.Key_Escape);
            }
        },
        {
            "name": "drag a point",
            "ready": () => !control("Gain") && point(3),
            "run": () => {
                const handle = point(3);
                const plot = handle.parent;
                const [x, y] = [handle.x, handle.y];
                mousePress(handle, 0, 0);
                for (let i = 1; i <= 30; ++i)
                    mouseMove(plot, x + 2 * i, y - i, 0, Qt.LeftButton);
                mouseRelease(plot, x + 60, y - 30);
                expect(Math.abs(handle.x - x - 60) < 2 && Math.abs(handle.y - y + 30) < 4, `the point is ${handle.x - x}, ${handle.y - y} away`);
            }
        },
        {
            "name": "drag slowly with Shift",
            "run": () => {
                const handle = point(3);
                const [plot, x, y] = [handle.parent, handle.x, handle.y];
                mousePress(handle, 0, 0);
                // The point stays behind the pointer.
                mouseMove(plot, x + 100, y, 0, Qt.LeftButton, Qt.ShiftModifier);
                mouseRelease(plot, x + 100, y);
                expect(Math.abs(handle.x - x - 10) < 2, `the point moved by ${handle.x - x}`);
            }
        },
        {
            "name": "use the keys on a point",
            "run": () => {
                const before = band(3);
                keyClick(Qt.Key_Up);
                keyClick(Qt.Key_Up, Qt.ShiftModifier);
                expect(Math.abs(band(3).gain - before.gain - 0.6) < 0.01, "Up does not raise the gain");
                keyClick(Qt.Key_Right);
                keyClick(Qt.Key_PageUp);
                expect(band(3).freq > before.freq && band(3).q > before.q, "Right or Page Up does nothing");
                keyClick(Qt.Key_Right, Qt.ControlModifier);
                expect(App.equalizer.selected === 3 && point(4).activeFocus, "Ctrl+Right does not go to the next band");
                keyClick(Qt.Key_Down);
                expect(band(4).gain === -0.5, "Down does not lower the gain");
            }
        },
        {
            "name": "turn the wheel over a point",
            "run": () => {
                const before = band(5).q;
                mouseWheel(point(5), 0, 0, 0, 120);
                expect(band(5).q > before, "the wheel does not change Q");
            }
        },
        {
            "name": "add a point with a double click and delete it",
            "run": () => {
                const plot = point(5).parent;
                mouseDoubleClickSequence(plot, plot.width * 0.85, plot.height * 0.3);
                expect(App.equalizer.bands.length === 11 && App.equalizer.selected === 10, "there is no new band");
                expect(Math.abs(point(11).y - plot.height * 0.3) < 4, "the new point is in the wrong place");
                point(11).forceActiveFocus();
                keyClick(Qt.Key_Delete);
                expect(App.equalizer.bands.length === 10 && point(10).activeFocus, "Delete does not work");
            }
        },
        {
            "name": "undo and redo",
            "run": () => {
                keyClick(Qt.Key_Z, Qt.ControlModifier);
                expect(App.equalizer.bands.length === 11, "Ctrl+Z does nothing");
                keyClick(Qt.Key_Z, Qt.ControlModifier | Qt.ShiftModifier);
                expect(App.equalizer.bands.length === 10, "Ctrl+Shift+Z does nothing");
            }
        },
        { "name": "look for AutoEQ", "run": () => uncover("AutoEQ…") },
        { "name": "open AutoEQ", "ready": () => control("AutoEQ…"), "run": () => press("AutoEQ…") },
        { "name": "run AutoEQ", "ready": () => control("Replace Bands", window.everything)?.enabled, "run": () => press("Replace Bands", window.everything) },
        {
            "name": "save what AutoEQ found",
            "ready": () => !App.equalizer.searching && !control("Number of bands", window.everything),
            "patience": 30000,
            "run": () => {
                expect(App.equalizer.bands.every(band => band.type === "PK"), "there are other filters");
                expect(!App.equalizer.bands.some(band => band.freq === 3456), "the old bands are still there");
                keyClick("s", Qt.ControlModifier);
                expect(!App.equalizer.dirty, "Ctrl+S does not save");
            }
        },
        { "name": "start a second EQ", "run": () => press("New EQ") },
        {
            "name": "leave it without saving",
            "run": () => {
                expect(App.equalizer.name === "My EQ (2)", `the new EQ is called ${App.equalizer.name}`);
                const slider = control("Gain of band 1");
                slider.forceActiveFocus();
                keyClick(Qt.Key_PageDown);
                expect(band(1).gain === -1, "Page Down does not move the slider");
                press("New EQ");
            }
        },
        { "name": "press Save in the question", "ready": () => App.status.unsaved && control("Discard", window.everything)?.enabled, "run": () => press("Save", window.everything) },
        { "name": "go to the library", "ready": () => !App.status.unsaved && !control("Discard", window.everything), "run": () => keyClick("3", Qt.ControlModifier) },
        { "name": "rename an EQ", "ready": () => App.library.eqs.length === 2 && control("Rename"), "run": () => press("Rename") },
        {
            "name": "type the new name",
            "ready": () => control("Name of the EQ", window.everything)?.activeFocus,
            "run": () => {
                write("Loud");
                keyClick(Qt.Key_Return);
            }
        },
        { "name": "duplicate it", "ready": () => App.library.eqs.some(eq => eq.name === "Loud") && !control("Name of the EQ", window.everything), "run": () => press("Duplicate") },
        { "name": "delete one", "ready": () => App.library.eqs.length === 3, "run": () => press("Delete") },
        { "name": "confirm", "ready": () => control("Delete", window.everything)?.enabled, "run": () => press("Delete", window.everything) },
        { "name": "open one", "ready": () => App.library.eqs.length === 2 && !control("Cancel", window.everything), "run": () => press("Open in the Equalizer") },
        { "name": "see it in the equalizer", "ready": () => App.status.page === "equalizer" && App.equalizer.path !== null, "run": () => expect(!App.equalizer.dirty, "it has changes") }
    ]
}
