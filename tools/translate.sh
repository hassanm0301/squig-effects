#!/usr/bin/env bash
# Collects every text of the app in a file for one language. Run it again to take over new texts.
# Usage: tools/translate.sh LANGUAGE, for example tools/translate.sh pt_BR
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
cd "$(dirname "$0")/.."
WRITE_MESSAGES=1 cargo test -q -p squig-session all_texts_can_be_translated >/dev/null
[[ $# -eq 1 ]] || exit 0
for lupdate in /usr/lib/qt6/bin/lupdate lupdate-qt6 lupdate6 lupdate; do
  command -v "$lupdate" >/dev/null && break
done
file="crates/squig-app/i18n/qml_$1.ts"
"$lupdate" crates/squig-app/qml crates/squig-app/cpp crates/squig-app/i18n/messages.js -source-language en -target-language "$1" -ts "$file"
echo "Edit $file with Qt Linguist or a text editor, then build the app and start it with LANGUAGE=$1."
