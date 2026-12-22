// SPDX-License-Identifier: GPL-3.0-or-later
// Every control has a name for screen readers, and Tab reaches it, on each page and in each dialog.
import QtQuick
import io.github.squigeffects

Driver {
    id: check

    function named(item: var): string {
        return `${item.Accessible?.name || item.text || ""}`;
    }

    /// The name of the item or of the row it belongs to.
    function nameOf(item: var): string {
        let owner = item;
        while (owner && named(owner) === "")
            owner = owner.parent;
        return owner ? named(owner) : "";
    }

    function chain(item: var): string {
        const kinds = [];
        for (let parent = item; parent && kinds.length < 6; parent = parent.parent)
            kinds.push(`${parent}`.replace(/\(.*/, "").replace(/_QML.*/, ""));
        return kinds.join(" in ");
    }

    /// Everything that can be used and is on the screen.
    function usable(from: var): var {
        const found = [];
        const waiting = [...from];
        const seen = new Set();
        while (waiting.length > 0) {
            const item = waiting.shift();
            if (!item || item.visible === false || seen.has(item))
                continue;
            seen.add(item);
            const control = item.availableWidth !== undefined && item.focusPolicy !== undefined && (item.focusPolicy & Qt.TabFocus);
            if ((control || item.activeFocusOnTab === true) && item.enabled !== false)
                found.push(item);
            waiting.push(...children(item));
        }
        return found;
    }

    /// Presses Tab until the first control comes again, and returns all controls on the way.
    function tour(): var {
        const reached = [];
        for (let i = 0; i < 200; ++i) {
            keyClick(Qt.Key_Tab);
            const item = window.activeFocusItem;
            if (!item || reached.includes(item))
                break;
            reached.push(item);
        }
        return reached;
    }

    /// `wanted` must be reached with Tab. In a dialog, `foreign` must not be.
    function look(where: string, wanted: var, foreign: var) {
        const nameless = usable([window.everything, window.header, window.contentItem]).filter(item => nameOf(item) === "");
        expect(nameless.length === 0, `${where}: without a name: ${nameless.map(chain).join("; ")}`);
        const names = tour().map(nameOf);
        console.info(`${where}: ${names.join(" | ")}`);
        const missed = wanted.filter(name => !names.includes(name));
        expect(missed.length === 0, `${where}: Tab does not reach ${missed.join(", ")}`);
        const outside = (foreign ?? []).filter(name => names.includes(name));
        expect(outside.length === 0, `${where}: Tab leaves the dialog and reaches ${outside.join(", ")}`);
    }

    /// The preferences are in a window of their own, which cannot be reached with simulated keys.
    function preferences(): var {
        return Array.from(window.contentItem.resources).find(item => `${item}`.startsWith("PreferencesView"));
    }

    function lookAtPreferences(module: string) {
        const view = preferences();
        const shown = view.configViewItem;
        const page = shown.pageForModule(Array.from(view.modules).find(entry => entry.moduleId === module));
        if (shown.pageStack.currentItem !== page)
            shown.pageStack.replace(page);
        expect(shown.pageStack.currentItem === page, `"${module}" is not shown`);
        const controls = usable([page]);
        const nameless = controls.filter(item => nameOf(item) === "");
        expect(nameless.length === 0, `without a name: ${nameless.map(chain).join("; ")}`);
        const reached = new Set();
        for (let item = page; item && !reached.has(item); item = item.nextItemInFocusChain())
            reached.add(item);
        const missed = controls.filter(item => !reached.has(item));
        console.info(`preferences, ${module}: ${controls.map(nameOf).join(" | ")}`);
        expect(missed.length === 0, `Tab does not reach ${missed.map(nameOf).join(", ")}`);
    }

    /// Something opened with this control, and its animation is over.
    function opened(text: string): bool {
        return waited >= 500 && control(text, window.everything);
    }

    function closed(): bool {
        return !control("Cancel", window.everything) && !control("Close", window.everything);
    }

    steps: [
        { "name": "wait for curves", "ready": () => App.curves.rows.length > 1 && !App.curves.rows.some(row => row.loading), "run": () => App.send("toggleTarget", { "name": "Diffuse Field" }) },
        { "name": "browse", "ready": () => App.targets.adjust !== null, "run": () => look("browse", ["Equalize", "Display", "Effects", "Browse", "Library"]) },
        { "name": "open display", "run": () => press("Display") },
        { "name": "display", "ready": () => opened("Preference bounds"), "run": () => {
            look("display", ["Height", "Normalise", "Smoothing", "Names on the curves", "Preference bounds"]);
            keyClick(Qt.Key_Escape);
        } },
        { "name": "equalize", "ready": () => !control("Preference bounds", window.everything), "run": () => press("Equalize") },
        { "name": "open listen", "ready": () => App.equalizer.open, "run": () => App.listening = true },
        { "name": "equalizer", "run": () => {
            look("equalizer", ["Save", "Settings of band 1"]);
            const button = control("AutoEQ…") ?? overflow();
            expect(tour().includes(button), `Tab does not reach ${nameOf(button)}`);
            uncover("AutoEQ…");
        } },
        { "name": "open AutoEQ", "ready": () => control("AutoEQ…"), "run": () => press("AutoEQ…") },
        { "name": "autoeq", "ready": () => opened("Cancel"), "run": () => {
            look("autoeq", ["Cancel"], ["Settings of band 1", "Library"]);
            keyClick(Qt.Key_Escape);
        } },
        { "name": "open a band", "ready": closed, "run": () => press("Settings of band 2") },
        { "name": "band", "ready": () => opened("Quality"), "run": () => {
            look("band", ["Type", "Frequency", "Reset the frequency", "Gain", "Reset the gain", "Quality", "Reset the quality", "Enabled"], ["Settings of band 1", "Library"]);
            keyClick(Qt.Key_Escape);
        } },
        { "name": "save", "ready": () => !control("Reset the gain", window.everything), "run": () => {
            App.send("saveEq");
            App.send("prepareApply");
        } },
        { "name": "apply", "ready": () => App.apply && opened("Cancel"), "run": () => {
            look("apply", ["Cancel"], ["Settings of band 1", "Library"]);
            keyClick(Qt.Key_Escape);
        } },
        { "name": "go to the library", "ready": () => !App.apply && closed(), "run": () => keyClick("3", Qt.ControlModifier) },
        { "name": "library", "ready": () => App.library.eqs.length === 1 && !control("Settings of band 1"), "run": () => look("library", ["Browse"]) },
        { "name": "open the preferences", "run": () => keyClick(",", Qt.ControlModifier) },
        ...["library", "backups", "graph", "autoeq", "repos"].map(module => ({ "name": `preferences: ${module}`, "ready": () => preferences()?.configViewItem?.pageStack.currentItem, "run": () => lookAtPreferences(module) }))
    ]
}
