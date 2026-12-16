#!/usr/bin/env python3
"""Fails when the built app's App Intents metadata lacks the Focus filter or a Shortcuts action.

scripts/build-app.sh extracts the metadata and checks only that the file exists. Without an entry
macOS doesn't offer that intent (App/FocusFilter.swift).
    scripts/check-app-intents.py [build/DeepField.app]"""
import json
import pathlib
import sys

app = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "build/DeepField.app")
data = app / "Contents/Resources/Metadata.appintents/extract.actionsdata"
actions = set(json.loads(data.read_text())["actions"])
missing = {"DeepFieldFocusFilter", "ApplyPresetIntent", "SetSceneIntent"} - actions
if missing:
    sys.exit(f"the App Intents metadata lacks {sorted(missing)}; it lists {sorted(actions)}")
print(f"{data}: lists {', '.join(sorted(actions))}")
