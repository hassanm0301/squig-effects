#!/usr/bin/env bash
# From a share link to an EQ in an isolated EasyEffects, using the interface only. Then asks EasyEffects itself
# what it has loaded. Downloads one model and one target.
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
cd "$(dirname "$0")/../.."

if [[ -z "${EE_SANDBOX:-}" ]]; then
  cargo build -p squig-app
  exec tools/ee-sandbox.sh "$0"
fi

log="$EE_SANDBOX/app.log"
QT_FORCE_STDERR_LOGGING=1 target/debug/squig-effects --script "$PWD/tools/checks/first-path.qml" 2>&1 | tee "$log"
python3 tools/checks/loaded.py "$log"
