#!/usr/bin/env bash
# Uses the whole window with mouse and keyboard, on made-up data, without network, EasyEffects or a screen.
# Usage: tools/checks/interface.sh [WIDTHxHEIGHT]
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo build -q -p squig-app
folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT

run() {
  local log="$folder/$1.log"
  # Without the settings of this computer, so that the result is the same everywhere.
  env -i HOME="$folder" PATH="$PATH" LANG=C.UTF-8 QT_QPA_PLATFORM=offscreen QT_FORCE_STDERR_LOGGING=1 TMPDIR="$folder" \
    timeout 100 target/debug/squig-effects --sample --size "$size" \
    --script "$PWD/tools/checks/$1.qml" >"$log" 2>&1 || true
  # Mistakes in QML show up as warnings and do not stop the app.
  if grep -qE "TypeError|ReferenceError|Binding loop|Unable to assign|is not a function" "$log"; then
    echo "FAIL: warnings" >>"$log"
  fi
  grep -q "PASS" "$log" && ! grep -q "FAIL" "$log"
}

size=${1:-1200x800}
checks=(interface graph keyboard)
declare -A running
for check in "${checks[@]}"; do
  run "$check" &
  running[$check]=$!
done
result=0
for check in "${checks[@]}"; do
  wait "${running[$check]}" || result=1
  echo "== $check at $size"
  cat "$folder/$check.log"
done
exit "$result"
