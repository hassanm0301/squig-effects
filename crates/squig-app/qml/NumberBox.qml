// SPDX-License-Identifier: GPL-3.0-or-later
// A spin box for numbers with decimals and a unit. After EeSpinBox of EasyEffects (GPL-3.0-or-later,
// Wellington Wallace).
import QtQuick
import QtQuick.Controls as Controls
import org.kde.kirigami as Kirigami

Controls.SpinBox {
    id: box

    property real number: 0
    property real low: 0
    property real high: 100
    property real step: 1
    property int decimals: 0
    property string unit: ""
    /// Steps for the mouse wheel with Shift and for the page keys.
    property int pageSteps: 10
    readonly property real factor: Math.pow(10, decimals)

    signal edited(number: real)

    function jump(steps: int) {
        const next = Math.max(low, Math.min(high, number + steps * step));
        if (next !== number)
            edited(next);
    }

    from: Math.round(low * factor)
    to: Math.round(high * factor)
    stepSize: Math.max(1, Math.round(step * factor))
    value: Math.round(number * factor)
    editable: true
    wheelEnabled: true
    inputMethodHints: Qt.ImhFormattedNumbersOnly
    implicitWidth: Kirigami.Units.gridUnit * 6
    onValueModified: edited(value / factor)

    textFromValue: (value, locale) => {
        const text = Number(value / box.factor).toLocaleString(locale, "f", box.decimals);
        return box.unit === "" ? text : `${text} ${box.unit}`;
    }
    valueFromText: (text, locale) => {
        const digits = text.replace(box.unit, "").trim();
        let number = NaN;
        try {
            number = Number.fromLocaleString(locale, digits);
        } catch (e) {
            number = parseFloat(digits.replace(",", "."));
        }
        return isNaN(number) ? box.value : Math.round(number * box.factor);
    }

    Keys.onPressed: event => {
        if (event.key === Qt.Key_PageUp || event.key === Qt.Key_PageDown) {
            jump(event.key === Qt.Key_PageUp ? pageSteps : -pageSteps);
            event.accepted = true;
        }
    }

    WheelHandler {
        acceptedModifiers: Qt.ShiftModifier
        onWheel: event => {
            const delta = event.angleDelta.y !== 0 ? event.angleDelta.y : event.angleDelta.x;
            if (delta !== 0)
                box.jump(delta > 0 ? box.pageSteps : -box.pageSteps);
        }
    }
}
