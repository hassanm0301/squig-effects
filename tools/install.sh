#!/usr/bin/env bash
# Installs Squig Effects for the current user, without root, or removes it again.
# Usage: tools/install.sh [--uninstall]
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
cd "$(dirname "$0")/.."

id=io.github.squigeffects
programs=$HOME/.local/bin
data=${XDG_DATA_HOME:-$HOME/.local/share}
declare -A files=(
  ["target/release/squig-effects"]="$programs/squig-effects"
  ["data/$id.desktop"]="$data/applications/$id.desktop"
  ["data/$id.svg"]="$data/icons/hicolor/scalable/apps/$id.svg"
  ["data/$id.metainfo.xml"]="$data/metainfo/$id.metainfo.xml"
)

# Menus read the folders again on their own. These only make it quicker.
refresh() {
  update-desktop-database -q "$data/applications" 2>/dev/null || true
  touch "$data/icons/hicolor" 2>/dev/null || true
}

case "${1:-}" in
  "") ;;
  --uninstall)
    rm -fv -- "${files[@]}"
    refresh
    echo "Your EQs and backups are still in $data/squig-effects."
    exit 0
    ;;
  *)
    echo "usage: $0 [--uninstall]" >&2
    exit 2
    ;;
esac

export CARGO_TARGET_DIR="$PWD/target"
cargo build --release --locked -p squig-app
for source in "${!files[@]}"; do
  target=${files[$source]}
  mode=644
  [[ $source == target/* ]] && mode=755
  install -Dm"$mode" -- "$source" "$target"
done
# The menu may not know ~/.local/bin, so its entry has the whole path.
sed -i "s|^Exec=squig-effects|Exec=\"$programs/squig-effects\"|" "${files[data/$id.desktop]}"
refresh
echo "Squig Effects is in the menu now, and in $programs."
