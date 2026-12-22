#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Checks all QML files. Build the app first, because qmllint needs the generated module.
set -euo pipefail
cd "$(dirname "$0")/.."

lint=$(command -v qmllint6 || command -v qmllint || echo /usr/lib/qt6/bin/qmllint)
qml=${QML_DIR:-/usr/lib/qt6/qml}
generated=$(find target/debug/build -path '*/qml_modules/io/github/squigeffects/qmldir' -printf '%T@ %h\n' |
    sort -rn | head -n 1 | cut -d ' ' -f 2-)
[ -n "$generated" ] || { echo "Run cargo build first" >&2; exit 1; }

# qmllint wants the module's description and its QML files side by side.
imports=$(mktemp -d)
trap 'rm -r "$imports"' EXIT
module="$imports/io/github/squigeffects"
mkdir -p "$module"
cp "$generated"/qmldir "$generated"/*.qmltypes "$module"
ln -s "$PWD/crates/squig-app/qml" "$module/qml"

shopt -s extglob
"$lint" --max-warnings 0 -I "$imports" -I "$qml" crates/squig-app/qml/!(App).qml
# The description that declares the singleton is not next to the file, which qmllint takes for a mistake.
"$lint" --max-warnings 0 --import disable -I "$imports" -I "$qml" crates/squig-app/qml/App.qml
