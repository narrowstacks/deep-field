#!/usr/bin/env bash
# The fast checks on what this branch changed: `just check`, plus `just check-shaders` when a
# shader or the translator changed. "Changed" means committed since the branch left origin/main,
# staged, unstaged or untracked. CI still runs everything; this only catches the common slips. The
# Claude Code Stop hook (.claude/hooks/on-stop.sh) runs it before a cloud session may finish.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1

# A cloud checkout's origin/main can be days old, which would count main's own commits as changed.
limit=()
command -v timeout >/dev/null && limit=(timeout 20)
${limit[@]+"${limit[@]}"} git fetch -q origin main 2>/dev/null || true
base=$(git merge-base HEAD origin/main 2>/dev/null || git rev-parse HEAD)
changed=$({
    git diff --name-only "$base"
    git ls-files --others --exclude-standard
} | sort -u)
[[ -n "$changed" ]] || exit 0

# Cloud machines come without just.
command -v just >/dev/null || pip install -q rust-just || exit 1

failed=0
just check || failed=1
if grep -Eq '^(shaders|crates/msl2wgsl|crates/render-wgpu)/' <<<"$changed"; then
    just check-shaders || {
        failed=1
        echo "Fix the shader, or run just bless if the WGSL change is intended."
    }
fi
exit "$failed"
