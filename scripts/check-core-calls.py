#!/usr/bin/env python3
"""Fails when Swift outside the core's wrappers calls a df_* function of deepfield_core.h.

The wrappers are Sources/DeepFieldKit/Core/ and the *Core.swift files. Each string the core
returns is read there through CoreCall's failure rule (required, optional with a fallback, or a
NULL that is an answer), so the rest of the app never decides for itself what a NULL from the core
means. Plain values are checked there too where they have a failure value (-1, NaN); see CoreCall."""
import pathlib
import re
import sys

sources = pathlib.Path(__file__).resolve().parent.parent / "Sources"
wrappers = sources / "DeepFieldKit" / "Core"
call = re.compile(r"\bdf_[a-z0-9_]+")
found = []
for path in sorted(sources.rglob("*.swift")):
    if path.is_relative_to(wrappers) or path.name.endswith("Core.swift"):
        continue
    for n, line in enumerate(path.read_text().splitlines(), 1):
        code = line.split("//", 1)[0]
        for name in call.findall(code):
            found.append(f"{path.relative_to(sources.parent)}:{n}: {name}")
for f in found:
    print(f"{f}: call the core through a wrapper in Sources/DeepFieldKit/Core/ or a *Core.swift file (CoreCall.swift)")
sys.exit(1 if found else 0)
