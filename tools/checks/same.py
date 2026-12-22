#!/usr/bin/env python3
"""Compares two outputs of the example `state`. Numbers may differ by 0.00001, because saving changes a gain by less
than that for a moment."""
# SPDX-License-Identifier: GPL-3.0-or-later
import json
import sys


def number(value):
    try:
        return float(value)
    except (TypeError, ValueError):
        return None


def compare(a, b, place=""):
    if isinstance(a, dict) and isinstance(b, dict):
        for key in sorted(a.keys() | b.keys()):
            yield from compare(a.get(key), b.get(key), f"{place}/{key}")
    elif a != b:
        x, y = number(a), number(b)
        if x is None or y is None or abs(x - y) > 1e-5:
            yield f"{place}: {a} became {b}"


before, after = (json.load(open(path, encoding="utf-8")) for path in sys.argv[1:3])
differences = list(compare(before, after))
print("\n".join(differences) or f"the same {sum(len(e['settings']) for e in after['effects'].values())} settings and more")
sys.exit(bool(differences))
