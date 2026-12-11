#!/usr/bin/env python3
"""Writes the Mac's WallpaperConfig stored properties from the core's field list.

The core's `config_struct!` list in crates/core/src/config.rs is the one list of config fields:
each field's saved key, type, default, doc comment and section. This writes the Swift stored
properties between the markers in Sources/DeepFieldKit/Config/WallpaperConfig.swift, so a field
added, renamed or retyped in the core reaches the Mac without matching it by hand. Swift's
synthesized Codable names each property after its saved key, which is why the Swift name is the
key. Defaults stay in the core: Swift's `WallpaperConfig()` decodes the core's.

    scripts/generate-config-fields.py           write them
    scripts/generate-config-fields.py --check   fail if they are out of date (CI runs this)

Standard library only.
"""

import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RUST = os.path.join(ROOT, "crates/core/src/config.rs")
SWIFT = os.path.join(ROOT, "Sources/DeepFieldKit/Config/WallpaperConfig.swift")
BEGIN = "    // BEGIN generated fields: edit crates/core/src/config.rs, then run scripts/generate-config-fields.py"
END = "    // END generated fields"

# Fields the Swift declares by hand, above the markers, with the type they must have there. Only
# for a field that needs more than a plain stored property: `scene` has a didSet that asks the
# core to swap in the new scene's tilt and image settings.
SWIFT_BY_HAND = {"scene": "SceneKind"}

# Fields no Swift code reads by name, only Codable, so they stay internal to DeepFieldKit; the
# rest are `package`, which the Mac app's target needs (Kit symbols the app uses are `package`).
SWIFT_INTERNAL = {"tdeCycleMinutes", "gasCenterX", "gasCenterY"}

# Rust types whose Swift name differs; any other type keeps its name. Generic types are mapped in
# `swift_type`.
SWIFT_TYPES = {"f64": "Double", "i64": "Int", "bool": "Bool", "String": "String", "Rgb": "RGB",
               "TdeDiskColors": "TDEDiskColors"}

FIELD = re.compile(r'^(\w+)(?: as "(\w+)")?: (.+?) = .+,$')


def camel(name):
    """serde's rename_all = "camelCase", which the config's keys use."""
    head, *rest = name.split("_")
    return head + "".join(p[:1].upper() + p[1:] for p in rest)


def swift_type(rust, where):
    rust = rust.strip()
    m = re.fullmatch(r"(\w+)<(.+)>", rust)
    if not m:
        if not re.fullmatch(r"\w+", rust):
            sys.exit(f"{where}: can't map the type {rust} to Swift")
        return SWIFT_TYPES.get(rust, rust)
    outer, args = m.groups()
    if outer == "Vec":
        return f"[{swift_type(args, where)}]"
    if outer == "Option":
        return f"{swift_type(args, where)}?"
    if outer == "BTreeMap" and args.startswith("String,"):
        return f"[String: {swift_type(args[len('String,'):], where)}]"
    sys.exit(f"{where}: can't map the type {rust} to Swift; teach swift_type in {sys.argv[0]}")


def parse(text):
    """The config_struct! list as items: ("blank",), ("comment", text), or
    ("field", rust name, key, rust type, doc lines)."""
    lines = text.split("\n")
    try:
        start = lines.index("config_struct! {") + 1
        end = lines.index("}", start)
    except ValueError:
        sys.exit(f"{RUST}: can't find the `config_struct! {{` list")
    items, doc = [], []
    for n in range(start, end):
        line = lines[n].strip()
        where = f"config.rs:{n + 1}"
        if not line:
            if doc:
                sys.exit(f"{where}: a doc comment must sit right above its field")
            items.append(("blank",))
        elif line.startswith("///"):
            doc.append(line[3:].strip())
        elif line.startswith("//"):
            if doc:
                sys.exit(f"{where}: a doc comment must sit right above its field")
            items.append(("comment", line[2:].strip()))
        elif line.startswith("#[") and line.endswith("]"):
            continue   # serde attributes say how a value is read, not what the Swift holds
        else:
            m = FIELD.match(line)
            if not m:
                sys.exit(f"{where}: expected one field per line, `name: Type = default,`: {line}")
            name, key, rust = m.groups()
            items.append(("field", name, key or camel(name), rust, doc))
            doc = []
    return items


def swift_block(items):
    names = {i[1]: i[2] for i in items if i[0] == "field"}
    keys = set(names.values())
    for k in list(SWIFT_BY_HAND) + sorted(SWIFT_INTERNAL):
        if k not in keys:
            sys.exit(f"{sys.argv[0]}: {k} is listed in SWIFT_BY_HAND or SWIFT_INTERNAL but isn't a field")

    def swift_doc(text):
        # a field named in a doc comment by its Rust name reads as the Swift one
        return re.sub(r"`(\w+)`", lambda m: f"`{names.get(m.group(1), m.group(1))}`", text)

    out, gap = [], False
    for item in items:
        if item[0] == "blank":
            gap = bool(out)
            continue
        if item[0] == "field" and item[2] in SWIFT_BY_HAND:
            continue
        if gap:
            out.append("")
            gap = False
        if item[0] == "comment":
            out.append(f"    // {item[1]}" if item[1] else "    //")
            continue
        _, name, key, rust, doc = item
        out += [f"    /// {swift_doc(d)}" if d else "    ///" for d in doc]
        access = "" if key in SWIFT_INTERNAL else "package "
        out.append(f"    {access}var {key}: {swift_type(rust, name)}")
    return "\n".join([BEGIN] + out + [END])


def by_hand_check(text, items):
    """The fields in SWIFT_BY_HAND are declared outside the block with the type the core's has."""
    for key, ty in SWIFT_BY_HAND.items():
        rust = next(i[3] for i in items if i[0] == "field" and i[2] == key)
        if swift_type(rust, key) != ty:
            sys.exit(f"{sys.argv[0]}: SWIFT_BY_HAND says {key} is {ty}, but the core's is {rust}")
        if not re.search(rf"^    (package )?var {key}: {re.escape(ty)}(\s|$)", text, re.M):
            sys.exit(f"{os.path.relpath(SWIFT, ROOT)}: declare `var {key}: {ty}` by hand above the "
                     f"generated fields (it's in SWIFT_BY_HAND)")


def main():
    check = "--check" in sys.argv[1:]
    items = parse(open(RUST).read())
    old = open(SWIFT).read()
    if old.count(BEGIN) != 1 or old.count(END) != 1:
        sys.exit(f"{os.path.relpath(SWIFT, ROOT)}: needs one pair of generated-field markers:\n{BEGIN}\n{END}")
    start, end = old.index(BEGIN), old.index(END) + len(END)
    new = old[:start] + swift_block(items) + old[end:]
    outside = old[:start] + old[end:]
    by_hand_check(outside, items)
    if new == old:
        print("up to date")
        return 0
    if check:
        print("out of date (run scripts/generate-config-fields.py): " + os.path.relpath(SWIFT, ROOT))
        return 1
    with open(SWIFT, "w") as f:
        f.write(new)
    print("wrote " + os.path.relpath(SWIFT, ROOT))
    return 0


if __name__ == "__main__":
    sys.exit(main())
