#!/usr/bin/env bash
# Kills the app during a live preview and starts it again. The user's own effects must come back completely.
# Usage: tools/checks/crash.sh [app | quit | power]
#   app    only the app crashes (default)
#   quit   the app crashes, and EasyEffects is closed before the next start
#   power  both stop at once, as in a power cut
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
cd "$(dirname "$0")/../.."
kind=${1:-app}

if [[ -z "${EE_SANDBOX:-}" ]]; then
  cargo build -p squig-app
  cargo build -p squig-easyfx --example state
  exec tools/ee-sandbox.sh "$0" "$kind"
fi

app() {
  QT_FORCE_STDERR_LOGGING=1 exec target/debug/squig-effects --sample --easyeffects --script "$PWD/tools/checks/$1"
}
state() {
  target/debug/examples/state
}
socket="$XDG_RUNTIME_DIR/EasyEffectsServer"
send() {
  python3 -c 'import socket, sys
s = socket.socket(socket.AF_UNIX); s.connect(sys.argv[1]); s.sendall(sys.argv[2].encode() + b"\n")' "$socket" "$1"
}

# The user's own effects, with a few settings that no preset file has.
cp tools/checks/mine.json "$XDG_DATA_HOME/easyeffects/output/Mine.json"
send "load_preset:output:Mine"
sleep 1
send "set_property:output:bass_enhancer:0:amount:7.5"
send "set_property:output:equalizer:0:left:band1Gain:-3.25"
state >"$EE_SANDBOX/before.json"

# The real EasyEffects of the desktop may be running, so everything is stopped by its number.
app preview.qml >"$EE_SANDBOX/preview.log" 2>&1 &
app_pid=$!
for _ in {1..200}; do grep -q "PREVIEW: now" "$EE_SANDBOX/preview.log" && break; sleep 0.05; done
grep -q "PREVIEW: now" "$EE_SANDBOX/preview.log" || { cat "$EE_SANDBOX/preview.log"; exit 1; }
if [[ "$kind" == power ]]; then
  kill -KILL "$EE_SANDBOX_PID"
fi
kill -KILL "$app_pid"
if [[ "$kind" == app ]]; then
  state >"$EE_SANDBOX/during.json"
  grep '"preset"' "$EE_SANDBOX/during.json"
elif [[ "$kind" == quit ]]; then
  kill -TERM "$EE_SANDBOX_PID"
fi
sleep 1

(app after-crash.qml)
state >"$EE_SANDBOX/after.json"
tools/checks/same.py "$EE_SANDBOX/before.json" "$EE_SANDBOX/after.json"
echo "PASS ($kind)"
