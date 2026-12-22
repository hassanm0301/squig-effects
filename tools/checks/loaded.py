#!/usr/bin/env python3
"""Compares what EasyEffects has loaded with the line "expected: {...}" in a log. Only for the sandbox."""
# SPDX-License-Identifier: GPL-3.0-or-later
import json
import os
import re
import socket
import sys

assert os.environ.get("EE_SANDBOX"), "run this with tools/ee-sandbox.sh"
TYPES = {"PK": "1", "LSQ": "5", "HSQ": "3"}


def ask(command):
    with socket.socket(socket.AF_UNIX) as connection:
        connection.settimeout(3)
        connection.connect(os.environ["XDG_RUNTIME_DIR"] + "/EasyEffectsServer")
        connection.sendall(command.encode() + b"\n")
        return connection.recv(4096).decode().strip()


def value(name):
    return ask(f"get_property:output:equalizer:0:{name}")


def main():
    log = open(sys.argv[1], encoding="utf-8").read()
    expected = json.loads(re.search(r"expected: (\{.*\})", log).group(1))
    # The app leaves out bands that change nothing.
    bands = [band for band in expected["bands"] if band["enabled"] and band["gain"] != 0]
    wrong = []

    def compare(what, found, wanted):
        same = found == wanted if isinstance(wanted, str) else abs(float(found) - wanted) <= 1e-3 * max(1, abs(wanted))
        if not same:
            wrong.append(f"{what}: {found} instead of {wanted}")

    compare("preset", ask("get_last_loaded_preset:output"), expected["preset"])
    compare("bypass", ask("get_global_bypass"), "2")
    compare("number of bands", value("numBands"), str(len(bands)))
    compare("input gain", value("inputGain"), expected["preamp"])
    for side in ("left", "right"):
        for number, band in enumerate(bands):
            start = f"{side}:band{number}"
            compare(f"{start} type", value(f"{start}Type"), TYPES[band["type"]])
            compare(f"{start} mode", value(f"{start}Mode"), "6")
            compare(f"{start} frequency", value(f"{start}Frequency"), band["freq"])
            compare(f"{start} gain", value(f"{start}Gain"), band["gain"])
            compare(f"{start} quality", value(f"{start}Q"), band["q"])
    print("\n".join(wrong) or f"PASS: EasyEffects has the EQ, {len(bands)} bands on both sides")
    return bool(wrong)


sys.exit(main())
