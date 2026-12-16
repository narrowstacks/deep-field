#!/bin/bash
# Prints the CHANGELOG.md section for a version (default: VERSION): scripts/release/notes.sh 0.1.0
set -euo pipefail
cd "$(dirname "$0")/../.."
awk -v v="${1:-$(tr -d '[:space:]' < VERSION)}" '
  /^## / { if (found) exit; if (index($0, "[" v "]") || $2 == v) { found = 1; next } }
  found && (seen || NF) { seen = 1; print }
' CHANGELOG.md | sed -e :a -e '/^\n*$/{$d;N;ba' -e '}'
