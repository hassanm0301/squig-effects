#!/usr/bin/env bash
# Uses the whole window with mouse and keyboard, on made-up data, without network, EasyEffects or a screen.
# Usage: tools/checks/interface.sh [WIDTHxHEIGHT]
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo build -q -p squig-app
log=$(mktemp)
trap 'rm -f "$log"' EXIT
env -u DISPLAY -u WAYLAND_DISPLAY QT_QPA_PLATFORM=offscreen QT_FORCE_STDERR_LOGGING=1 \
  timeout 100 target/debug/squig-effects --sample --size "${1:-1200x800}" \
  --script "$PWD/tools/checks/interface.qml" 2>&1 | tee "$log"
# Mistakes in QML show up as warnings and do not stop the app.
if grep -E "TypeError|ReferenceError|Binding loop|Unable to assign|is not a function" "$log"; then
  echo "FAIL: warnings"
  exit 1
fi
grep -q "PASS" "$log"
