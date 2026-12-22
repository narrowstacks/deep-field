#!/usr/bin/env python3
"""Fails when Sources/DeepFieldKit imports a Mac-only framework.

DeepFieldKit is the library future iOS and tvOS apps share, so AppKit, Sparkle and the other
Mac-only frameworks stay in the app target (Sources/DeepField)."""
import pathlib
import re
import sys

MAC_ONLY = ("AppKit", "Cocoa", "Sparkle", "ServiceManagement", "AppIntents", "Photos")
kit = pathlib.Path(__file__).resolve().parent.parent / "Sources" / "DeepFieldKit"
# `import X`, `@testable import X`, `import class X.Y`, `@_exported import X.Sub`
pattern = re.compile(
    r"^\s*(@\w+\s+)*import\s+((class|struct|enum|protocol|typealias|func|var|let)\s+)?"
    r"(" + "|".join(MAC_ONLY) + r")([.\s]|$)"
)
found = []
for path in sorted(kit.rglob("*.swift")):
    for n, line in enumerate(path.read_text().splitlines(), 1):
        if pattern.match(line):
            found.append(f"{path.relative_to(kit.parent.parent)}:{n}: {line.strip()}")
for f in found:
    print(f"{f}: Sources/DeepFieldKit imports a Mac-only framework; keep that code in Sources/DeepField")
sys.exit(1 if found else 0)
