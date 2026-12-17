#!/usr/bin/env bash
# Stop hook: when Claude ends a turn with changes on the branch, run the fast checks, so a rule
# holds even after the instructions are lost to a compaction. Exit 2 sends Claude back with the
# failure on stderr; after three failures in a row it lets the turn end, so an impossible check
# can't stall a session (CI still runs every check before a merge).
set -u
input=$(cat)
cd "${CLAUDE_PROJECT_DIR:-$(dirname "$0")/../..}" || exit 1

# What differs from main: committed on this branch, staged or unstaged, or untracked.
changed=$({
    git diff --name-only main...HEAD
    git diff --name-only HEAD
    git ls-files --others --exclude-standard
} 2>/dev/null | sort -u)
if [ -z "$changed" ]; then
    echo "No changes from main; nothing to check."
    exit 0
fi

session=$(printf '%s' "$input" | python3 -c 'import json, sys; print(json.load(sys.stdin).get("session_id", "none"))' 2>/dev/null || echo none)
count_file="${TMPDIR:-/tmp}/deepfield-stop-hook-$session"
failures=$(cat "$count_file" 2>/dev/null || echo 0)
if [ "$failures" -ge 3 ]; then
    rm -f "$count_file"
    echo "The checks failed three times. Stopping anyway: run just check again before you merge." >&2
    exit 0
fi

fail() {
    echo $((failures + 1)) >"$count_file"
    echo "$1" >&2
    exit 2
}

just check >&2 || fail "just check failed. Fix the errors above, then end the turn again."
if grep -Eq '^(shaders|crates/msl2wgsl|crates/render-wgpu)/' <<<"$changed"; then
    just check-shaders >&2 || fail "just check-shaders failed. Fix the shader, or run just bless if the WGSL change is intended."
fi

rm -f "$count_file"
# Keep this line: a hook with no stdout can look like a missing script to Claude Code.
echo "Checks passed."
