#!/usr/bin/env python3
"""Fails when a "--option" string in Sources/DeepField is missing from DevCommands.knownFlags.

The Mac executable rejects unknown --options at launch, so a new dev flag that isn't listed
would be refused. The `deepfield` subcommand options (CLI/) and the render argument test
(Dev/CustomizationCheck.swift) and the core check of `customize --section` (Dev/CoreCheck.swift) are
parsed elsewhere and skipped."""
import pathlib
import re
import sys

root = pathlib.Path(__file__).resolve().parent.parent / "Sources" / "DeepField"
dev = (root / "Dev" / "DevCommands.swift").read_text()
block = re.search(r"knownFlags: Set<String> = \[(.*?)\n    \]", dev, re.S).group(1)
known = set(re.findall(r'"(--[a-z-]+)"', block))

skip = {
    root / "Dev" / "CustomizationCheck.swift",
    root / "Dev" / "CoreCheck.swift",
    root / "Dev" / "DevCommands.swift",
}
missing = {}
for path in root.rglob("*.swift"):
    if path in skip or path.relative_to(root).parts[0] == "CLI":
        continue
    for flag in re.findall(r'"(--[a-z-]+)"', path.read_text()):
        if flag not in known:
            missing.setdefault(flag, path.relative_to(root))
for flag, path in sorted(missing.items()):
    print(f"{flag} ({path}) is not in DevCommands.knownFlags")
sys.exit(1 if missing else 0)
