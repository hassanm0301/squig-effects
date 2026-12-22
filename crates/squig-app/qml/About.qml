// SPDX-License-Identifier: GPL-3.0-or-later
import org.kde.kirigamiaddons.formcard as FormCard
import io.github.squigeffects

FormCard.AboutPage {
    readonly property string home: "https://github.com/hassanm0301/squig-effects"

    function credit(name: string, task: string, address: string): var {
        return { "name": name, "task": task, "webAddress": address, "emailAddress": "", "ocsUsername": "" };
    }

    aboutData: ({
            "displayName": qsTr("Squig Effects"),
            "productName": "",
            "componentName": "squig-effects",
            "shortDescription": qsTr("Equalize headphones from squig.link in EasyEffects"),
            "homepage": home,
            "bugAddress": `${home}/issues`,
            "version": Backend.version,
            "otherText": qsTr("The measurements belong to the people who made them. Squig Effects shows them straight from their websites. It is not part of squig.link or EasyEffects."),
            "authors": [],
            "credits": [
                credit("PublicGraphTool", qsTr("Graph and AutoEQ, by Haruto Hiroki and contributors"), "https://github.com/HarutoHiroki/PublicGraphTool"),
                credit("CrinGraph", qsTr("The graph that came first, by Marshall Lochbaum"), "https://github.com/mlochbaum/CrinGraph"),
                credit("AutoEq", qsTr("Filter formulas, by Jaakko Pasanen"), "https://github.com/jaakkopasanen/AutoEq"),
                credit("EasyEffects", qsTr("The sound, and the look of this window, by Wellington Wallace and contributors"), "https://github.com/wwmm/easyeffects")
            ],
            "translators": [],
            "licenses": [
                {
                    "name": "GPL-3.0-or-later",
                    "text": Backend.licence(),
                    "spdx": "GPL-3.0-or-later"
                }
            ],
            "copyrightStatement": "",
            "desktopFileName": "io.github.squigeffects"
        })
}
