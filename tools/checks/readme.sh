#!/usr/bin/env bash
# Prints the commands that README.md gives below a line, so that a machine can follow the same steps as a person.
# Usage: tools/checks/readme.sh "Fedora:"
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
cd "$(dirname "$0")/../.."
commands=$(awk -v line="$1" '
  $0 == line { found = 1 }
  inside && /^```/ { exit }
  inside
  found && /^```sh/ { inside = 1 }' README.md)
[[ -n "$commands" ]] || { echo "README.md has no commands below \"$1\"" >&2; exit 1; }
echo "$commands"
