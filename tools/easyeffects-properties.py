#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Writes the list of EasyEffects settings that a backup reads.

usage: tools/easyeffects-properties.py EASYEFFECTS_SOURCE > crates/squig-easyfx/src/properties.txt

The names come from the setting definitions (src/contents/kcfg) of an EasyEffects source checkout.
"""
import subprocess
import sys
import xml.etree.ElementTree as ElementTree
from pathlib import Path

# Definitions that do not belong to an effect.
OTHER = {"graph", "spectrum", "streaminputs", "streamoutputs", "test_signals"}
KINDS = {"Bool": "bool", "Int": "int", "Enum": "int", "Double": "real", "String": "text"}


def local(tag: str) -> str:
    return tag.rsplit("}", 1)[-1]


def main() -> None:
    source = Path(sys.argv[1])
    version = subprocess.run(
        ["git", "-C", source, "describe", "--tags"], capture_output=True, text=True, check=True
    ).stdout.strip()
    print(f"# EasyEffects {version}, GPL-3.0-or-later. Made by tools/easyeffects-properties.py.")
    print("# [effect], then one setting per line: name, kind, smallest and largest value.")
    for file in sorted((source / "src/contents/kcfg").glob("easyeffects_db_*.kcfg")):
        name = file.stem.removeprefix("easyeffects_db_")
        if name in OTHER:
            continue
        print(f"\n[{name}]")
        for entry in ElementTree.parse(file).getroot().iter():
            if local(entry.tag) != "entry" or entry.get("type") not in KINDS:
                continue
            limits = {local(child.tag): (child.text or "").strip() for child in entry}
            parts = [entry.get("name"), KINDS[entry.get("type")]]
            parts += [limits[key] for key in ("min", "max") if limits.get(key)]
            print(*parts)


if __name__ == "__main__":
    main()
