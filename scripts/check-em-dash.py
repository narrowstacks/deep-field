#!/usr/bin/env python3
"""Fails when a text file git sees (tracked, or untracked and not ignored) contains the em dash
character (U+2014).

The house style never uses it (code, comments, docs, changelog), and a check holds that where a
line in CLAUDE.md alone does not."""
import pathlib
import subprocess
import sys

root = pathlib.Path(__file__).resolve().parent.parent
DASH = "\u2014"
# git grep skips binary files (-I) and lists line numbers, so the output points at each hit.
result = subprocess.run(
    ["git", "grep", "--untracked", "-nI", "-e", DASH],
    cwd=root,
    capture_output=True,
    text=True,
)
if result.returncode == 0:
    for line in result.stdout.splitlines():
        print(f"{line}\n  ^ em dash: use a comma, colon, parentheses, a period or ' - ' instead")
    sys.exit(1)
# 1 means no match; anything else is git failing, which must not pass as clean.
sys.exit(0 if result.returncode == 1 else result.returncode)
