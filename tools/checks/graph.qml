// SPDX-License-Identifier: GPL-3.0-or-later
// Uses everything that changes the graph, and the sounds, on made-up data.
import QtCore
import QtQuick
import io.github.squigeffects

Driver {
    id: t

    /// The file dialogs belong to the desktop, so the steps name the files themselves.
    readonly property string folder: `${StandardPaths.writableLocation(StandardPaths.TempLocation)}/squig-check-${Date.now()}`

    function row(name: string): var {
        return App.curves.rows.find(row => row.name === name);
    }

    function line(name: string): var {
        return App.graph.lines.find(line => line.name === name);
    }

    function graph(): var {
        return find(item => item.readout !== undefined && item.strong !== undefined);
    }

    /// Goes to another entry of a closed list with the arrow keys.
    function choose(text: string, steps: int, from: var) {
        const box = control(text, from);
        if (!box)
            throw new Error(`"${text}" is not on the screen`);
        box.forceActiveFocus();
        for (let i = 0; i < Math.abs(steps); ++i)
            keyClick(steps > 0 ? Qt.Key_Down : Qt.Key_Up);
    }

    Image {
        id: exported
    }

    steps: [
        {
            "name": "find a model by its name",
            "ready": () => App.curves.rows.length > 0 && !App.curves.rows.some(row => row.loading),
            "run": () => {
                keyClick("f", Qt.ControlModifier);
                expect(control("Search").activeFocus, "Ctrl+F does nothing");
                keyClick(Qt.Key_F9);
                expect(!control("Search"), "F9 does not hide the list");
                keyClick("f", Qt.ControlModifier);
                expect(control("Search").activeFocus, "Ctrl+F does not bring the list back");
                write("two pro");
            }
        },
        { "name": "add it with Ctrl", "ready": () => App.models.rows.length === 1 && control("Aurora Two Pro"), "run": () => mouseClick(control("Aurora Two Pro"), 40, 10, Qt.LeftButton, Qt.ControlModifier) },
        {
            "name": "show the average",
            "ready": () => line("Aurora Two Pro") && line("Aurora One (Leather Pads)"),
            "run": () => {
                press("Average");
                expect(line("Average"), "there is no average");
            }
        },
        {
            "name": "show the model alone",
            "run": () => {
                press("Aurora Two Pro");
                expect(!row("Average") && !row("Aurora One (Leather Pads)"), "the other curves are still there");
                expect(line("Aurora Two Pro (L)") && line("Aurora Two Pro (R)"), "a single model does not show both sides");
            }
        },
        {
            "name": "point at a row",
            "ready": () => control("Hide"),
            "run": () => {
                const name = control("Change the colour of Aurora Two Pro");
                mouseMove(name, 5, 5);
                expect(graph().strong === row("Aurora Two Pro").key, "its curve does not stand out");
            }
        },
        {
            "name": "point at the graph",
            "run": () => {
                const [left, top, width, height] = App.graph.area;
                mouseMove(graph(), left + width / 2, top + height / 2);
                expect(graph().readout.levels.length === App.graph.lines.length, "the levels are not shown");
                mouseMove(window.header, 5, 5);
                expect(graph().readout === null, "the levels are still shown");
            }
        },
        {
            "name": "choose the left side",
            "ready": () => control("Channel"),
            "run": () => {
                choose("Channel", 2);
                expect(row("Aurora Two Pro").side === "left" && !line("Aurora Two Pro (R)"), "the right side is still there");
            }
        },
        {
            "name": "move the curve",
            "run": () => {
                fill("Offset", "-3");
                expect(row("Aurora Two Pro").offset === -3, "the offset is not taken");
            }
        },
        { "name": "compensate it", "run": () => choose("Compensation", 1) },
        {
            "name": "go back",
            "ready": () => row("Aurora Two Pro").compensation === "Coupler Difference",
            "run": () => {
                choose("Compensation", -1);
                expect(row("Aurora Two Pro").compensation === null, "it is still compensated");
            }
        },
        {
            "name": "use a baseline",
            "run": () => {
                press("Use as a baseline");
                expect(App.graph.baseline === "Aurora Two Pro", "there is no baseline");
                press("Baseline: Aurora Two Pro");
                expect(App.graph.baseline === null, "the baseline is still there");
            }
        },
        {
            "name": "hide and show it, and change its colour",
            "run": () => {
                press("Hide");
                expect(!line("Aurora Two Pro (L)"), "it is not hidden");
                press("Hide");
                const color = row("Aurora Two Pro").color;
                press("Change the colour of Aurora Two Pro");
                expect(row("Aurora Two Pro").color !== color, "it has the same colour");
            }
        },
        { "name": "show a target", "run": () => App.send("toggleTarget", { "name": "Diffuse Field" }) },
        {
            "name": "tilt it",
            "ready": () => App.targets.adjust !== null,
            "run": () => {
                // It may be too far down for the mouse.
                const boxes = ["Tilt", "Bass"].map(name => control(`${name} of the target`));
                boxes[1].forceActiveFocus();
                keyClick(Qt.Key_Backtab, Qt.ShiftModifier);
                expect(boxes[0].activeFocus, "Shift+Tab does not go to the tilt");
                write("-1.5");
                keyClick(Qt.Key_Return);
                expect(row("Diffuse Field (Tilt: -1.5 dB/oct, Bass: 4 dB)"), `it is called ${App.curves.rows.map(row => row.name)}`);
            }
        },
        { "name": "open the display settings", "run": () => press("Display") },
        {
            "name": "show bounds and names",
            "ready": () => control("Preference bounds", window.everything),
            "run": () => {
                press("Preference bounds", window.everything);
                press("Names on the curves", window.everything);
                choose("Normalise", 2, window.everything);
                fill("Level or frequency for normalising", "700", window.everything);
                expect(App.graph.normalization.value === 700, `it is ${App.graph.normalization.value}`);
                choose("Height", 3, window.everything);
                expect(App.graph.scale === "40", `the height is ${App.graph.scale}`);
            }
        },
        {
            "name": "zoom in",
            "ready": () => App.graph.lines.some(line => line.stroke === "dotted") && App.graph.tags.length > 0,
            "run": () => {
                keyClick(Qt.Key_Escape);
                press("Bass");
                expect(App.graph.zoom === "bass", "the range is the same");
                press("Full");
            }
        },
        {
            "name": "export a picture",
            "run": () => {
                App.send("exportImage", { "file": `${t.folder}.png` });
                expect(messages().includes(".png"), "there is no message");
                exported.source = `${t.folder}.png`;
            }
        },
        {
            "name": "save the curve as text and show the file",
            "ready": () => exported.status === Image.Ready,
            "run": () => {
                expect(exported.sourceSize.width === 2400, `the picture is ${exported.sourceSize.width} wide`);
                expect(control("Save as a text file"), "the curve cannot be saved");
                App.send("saveCurve", { "key": row("Aurora Two Pro").key, "file": `${t.folder}.txt` });
                App.send("addFiles", { "files": [`${t.folder}.txt`] });
            }
        },
        {
            "name": "equalize the file",
            "ready": () => App.curves.rows.filter(row => row.kind === "phone").length === 2,
            "run": () => {
                const own = App.curves.rows.filter(row => row.kind === "phone")[1];
                App.send("remove", { "key": row("Aurora Two Pro").key });
                expect(own.name.startsWith("squig-check"), `the file is called ${own.name}`);
                press("Equalize");
            }
        },
        {
            "name": "open the sounds",
            // The messages are in front of the page for a moment.
            "ready": () => App.equalizer.open && control("Listen") && App.status.messages.length === 0,
            "patience": 15000,
            "run": () => {
                expect(App.equalizer.model.startsWith("squig-check"), "another model is equalized");
                press("Listen");
            }
        },
        {
            "name": "play a tone",
            "ready": () => control("Play"),
            "run": () => {
                press("Play");
                expect(App.sound.playing, "nothing plays");
                fill("Lowest frequency", "2000");
                expect(App.sound.frequency === 2000, "the tone is outside of its range");
                press("Sweep");
                expect(App.sound.sweep, "the tone does not move");
            }
        },
        {
            "name": "play noise and stop it",
            "ready": () => JSON.parse(Backend.soundPlace()).frequency > 2010,
            "run": () => {
                choose("Sound", 1);
                expect(App.sound.playing && App.sound.kind === "noise", "there is no noise");
                control("Volume").forceActiveFocus();
                keyClick(Qt.Key_Right);
                expect(App.sound.volume === 0.13, `the volume is ${App.sound.volume}`);
                press("Stop");
                expect(!App.sound.playing, "it does not stop");
            }
        },
        {
            "name": "look for a model without a measurement",
            "run": () => {
                keyClick("1", Qt.ControlModifier);
                keyClick("f", Qt.ControlModifier);
                keyClick("a", Qt.ControlModifier);
                write("teapot");
            }
        },
        { "name": "show it", "ready": () => App.models.rows.length === 1 && control("Tanuki Teapot"), "run": () => press("Tanuki Teapot") },
        {
            "name": "it can only be tried again",
            "ready": () => row("Tanuki Teapot")?.error && control("Try again"),
            "run": () => {
                const buttons = control("Try again").parent;
                expect(!control("Equalize", buttons).enabled, "a model without a curve can be equalized");
                expect(!control("Use as a baseline", buttons).enabled, "a model without a curve can be the baseline");
                press("Try again");
            }
        },
        { "name": "remove it", "ready": () => row("Tanuki Teapot").error, "run": () => click(control("Remove from the graph", control("Try again").parent)) },
        { "name": "it is gone", "ready": () => !row("Tanuki Teapot"), "run": () => {} }
    ]
}
