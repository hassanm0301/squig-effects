// SPDX-License-Identifier: GPL-3.0-or-later
// From a share link to an EQ in EasyEffects, with mouse and keyboard only.
import QtQuick
import io.github.squigeffects

Driver {
    id: t

    readonly property string link: "https://earphonesarchive.squig.link/headphones/?share=5128_DF_Target,Sennheiser_HD490_Pro_(Mixing_Pads)_(center)"

    function menu(): var {
        return find(item => item.icon?.name === "application-menu-symbolic" && item.visible, window.header);
    }

    steps: [
        { "name": "open the menu", "ready": () => App.running && menu(), "run": () => click(menu()) },
        { "name": "choose Open Share Link", "ready": () => control("Open Share Link…"), "run": () => press("Open Share Link…") },
        { "name": "type the link", "ready": () => control("Share link")?.activeFocus, "run": () => write(link) },
        { "name": "open it", "ready": () => control("Share link").text === link, "run": () => keyClick(Qt.Key_Return) },
        {
            "name": "see both curves",
            "patience": 40000,
            "ready": () => App.curves.rows.length === 2 && App.curves.rows.every(row => !row.loading && !row.error),
            "run": () => {
                console.info(`curves: ${App.curves.rows.map(row => row.name).join(", ")}`);
                console.info(`repo: ${App.repo.name}`);
            }
        },
        { "name": "press Equalize", "ready": () => control("Equalize")?.enabled, "run": () => press("Equalize") },
        { "name": "name the EQ", "ready": () => control("Name of the EQ"), "run": () => {
                click(control("Name of the EQ"));
                keyClick("a", Qt.ControlModifier);
                write("First path");
                keyClick(Qt.Key_Return);
            } },
        {
            "name": "drag the slider of band 3",
            "ready": () => control("Gain of band 3"),
            "run": () => {
                const slider = control("Gain of band 3");
                const middle = slider.height / 2;
                mousePress(slider, slider.width / 2, middle);
                for (let i = 1; i <= 10; ++i)
                    mouseMove(slider, slider.width / 2, middle - i * 2, 0, Qt.LeftButton);
                mouseRelease(slider, slider.width / 2, middle - 20);
                if (App.equalizer.bands[2].gain <= 0)
                    throw new Error("the slider did not move");
            }
        },
        { "name": "open the settings of band 8", "run": () => press("Settings of band 8") },
        { "name": "make it −4.5 dB", "ready": () => control("Gain"), "run": () => {
                click(control("Gain"));
                keyClick("a", Qt.ControlModifier);
                write("-4.5");
                keyClick(Qt.Key_Return);
                if (App.equalizer.bands[7].gain !== -4.5)
                    throw new Error(`the gain is ${App.equalizer.bands[7].gain}`);
            } },
        { "name": "close the settings", "run": () => keyClick(Qt.Key_Escape) },
        { "name": "save", "ready": () => !control("Gain"), "run": () => press("Save") },
        { "name": "press Apply", "ready": () => !App.equalizer.dirty, "run": () => press("Apply") },
        { "name": "confirm", "ready": () => App.apply && !App.apply.loading && control("Apply", window.everything)?.enabled, "run": () => press("Apply", window.everything) },
        {
            "name": "see that it is active",
            "patience": 15000,
            "ready": () => App.status.busy === null && App.status.effects.preset.endsWith("First path"),
            "run": () => {
                console.info(`message: ${messages()}`);
                console.info(`expected: ${JSON.stringify({
                    "preset": App.status.effects.preset,
                    "preamp": App.equalizer.preamp.db,
                    "bands": App.equalizer.bands
                })}`);
            }
        }
    ]
}
