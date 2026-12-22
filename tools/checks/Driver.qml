// SPDX-License-Identifier: GPL-3.0-or-later
// Uses the app like a person: finds controls by what they say, clicks and types. The checks next to this file
// describe the steps. Loaded with the hidden option --script.
import QtQuick
import QtTest
import io.github.squigeffects

TestCase {
    id: driver

    /// Set by the app.
    required property var window
    /// Each step has a name, `ready` (optional: wait until it returns true), `patience` (optional: how long) and
    /// `run`.
    property var steps: []
    /// Longest wait for one step, in milliseconds.
    property int patience: 5000

    property int step: 0
    property int waited: 0

    when: false

    function children(item: var): var {
        const all = [...(item.children ?? [])];
        const content = item.contentItem;
        if (content && content !== item && !all.includes(content))
            all.push(content);
        return all;
    }

    /// The first visible item for which `accept` is true. Things on top of others are searched first.
    function find(accept: var, from: var): var {
        const start = from ? [from] : [window.everything, window.header, window.contentItem];
        for (const root of start) {
            const waiting = [root];
            while (waiting.length > 0) {
                const item = waiting.shift();
                if (!item || item.visible === false)
                    continue;
                if (accept(item))
                    return item;
                waiting.push(...children(item));
            }
        }
        return null;
    }

    function says(item: var, text: string): bool {
        const shown = `${item.text ?? ""}`.replace(/&(?!&)/g, "").replace(/&&/g, "&");
        return shown === text || item.Accessible?.name === text;
    }

    /// A button, box or text field, but not its label.
    function control(text: string, from: var): var {
        const usable = item => item.availableWidth !== undefined || item.placeholderText !== undefined;
        return find(item => usable(item) && says(item, text), from);
    }

    /// Scrolls until an item can be seen.
    function reveal(item: var) {
        for (let view = item.parent; view; view = view.parent) {
            if (view.contentY === undefined || view.contentItem === undefined)
                continue;
            const top = item.mapToItem(view, 0, 0).y;
            if (top < 0)
                view.contentY += top;
            else if (top + item.height > view.height)
                view.contentY += top + item.height - view.height;
        }
    }

    function click(item: var) {
        if (!item)
            throw new Error("there is nothing to click");
        if (item.enabled === false)
            throw new Error(`${item} is disabled`);
        reveal(item);
        mouseClick(item, item.width / 2, item.height / 2);
    }

    function expect(condition: bool, text: string) {
        if (!condition)
            throw new Error(text);
    }

    function band(number: int): var {
        return App.equalizer.bands[number - 1];
    }

    /// Replaces what is in a box or text field.
    function fill(text: string, content: string, from: var) {
        const box = control(text, from);
        click(box);
        keyClick("a", Qt.ControlModifier);
        write(content);
        keyClick(Qt.Key_Return);
    }

    function press(text: string, from: var) {
        const found = control(text, from);
        if (!found)
            throw new Error(`"${text}" is not on the screen`);
        click(found);
    }

    /// The button for what does not fit into the toolbar at the bottom, or null.
    function overflow(): var {
        return control("More Actions", window.pageStack.currentItem.footer);
    }

    /// Opens the menu that holds an action if there is no space for its button, as with large letters.
    function uncover(text: string) {
        if (!control(text))
            click(overflow());
    }

    function write(text: string) {
        for (const letter of text)
            keyClick(letter);
    }

    function picture(file: string) {
        grabImage(window.everything).save(file);
    }

    function messages(): string {
        return App.status.messages.map(App.sentence).join(" | ");
    }

    function fail(text: string) {
        console.warn(`FAIL: ${text}. Messages: ${messages()}`);
        Qt.exit(1);
    }

    function advance() {
        const step = steps[driver.step];
        if (!step) {
            console.info("PASS: all steps are done");
            Qt.exit(0);
            return;
        }
        if (step.ready && !step.ready()) {
            waited += clock.interval;
            if (waited < (step.patience ?? patience))
                clock.start();
            else
                fail(`"${step.name}" was not possible in time`);
            return;
        }
        try {
            step.run();
        } catch (error) {
            fail(`"${step.name}": ${error.message ?? error}`);
            return;
        }
        console.info(`done: ${step.name}`);
        driver.step += 1;
        waited = 0;
        clock.start();
    }

    // Runs once at a time, because clicks and keys let the app handle other events in between.
    Timer {
        id: clock

        interval: 50
        running: true
        onTriggered: driver.advance()
    }
}
