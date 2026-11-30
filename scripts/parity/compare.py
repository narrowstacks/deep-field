#!/usr/bin/env python3
"""Compares what the Mac app and the Windows port hand the GPU, scene by scene.

Both write `--snapshot X.png --uniforms X.json` for the same scene, size and time: the frame, and
every buffer the frame bound as plain floats (Dev/UniformTap.swift, windows/render-wgpu/src/uniform_tap.rs).
This runs both over every listed scene at a few times and reports where the buffers or the pixels
differ, so a change to the scene physics, events or config made on one side only shows up.

    scripts/parity/compare.py [--scenes galaxy,pulsar] [--times 10,300] [--out DIR]

Known differences, each with its reason, live in known.json beside this script; anything else
fails. Needs both builds: `swift build -c release` and `cargo build --release` in windows/.
No packages beyond the standard library, so it runs on a bare CI runner.
"""

import argparse
import concurrent.futures
import json
import os
import struct
import subprocess
import sys
import tempfile
import zlib

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))

# float32 values computed in double on both sides: they agree to rounding unless the math does
# not. Absolute for values near zero, relative for the rest.
ABS_TOL = 1e-5
REL_TOL = 1e-4

# Settings over the defaults per scene, so both sides render the same moment. Live Earth follows
# the real clock unless frozen; a future moment also keeps it on the bundled clouds (a past one
# would fetch that day's).
PATCHES = {"liveEarth": {"earthFreezeTime": True, "earthFrozenTime": 4102444800}}   # 2100-01-01

# Events are rare at any given time, so each kind is also forced (--demo ID:START) and caught 12 s
# in, inside even the shortest (24 s). Ids from Scenes/Events.swift: the shared sky's supernova and
# comet on two sky scenes, then each scene's own.
EVENT_START = 300
EVENT_CASES = [("blackHole", 1), ("blackHole", 2), ("galaxy", 1), ("galaxy", 2),
               ("wormhole", 3), ("wormhole", 4), ("wormhole", 5), ("wormhole", 6),
               ("comet", 7), ("comet", 8), ("stellarSurface", 9), ("stellarSurface", 10),
               ("stellarSurface", 11), ("stellarSurface", 12), ("planetaryNebula", 13),
               ("ringedPlanet", 14), ("auroraOrbit", 15), ("gasGiant", 17), ("protoplanetaryDisk", 18),
               ("neutronMerger", 19), ("quasar", 20), ("dysonSwarm", 21), ("roguePlanet", 22),
               ("eclipse", 23), ("blackHoleMerger", 24)]


def read_png(path):
    """(width, height, rows of RGB tuples' flat bytes) for an 8-bit RGB or RGBA PNG."""
    with open(path, "rb") as f:
        data = f.read()
    assert data[:8] == b"\x89PNG\r\n\x1a\n", path
    pos, idat, width = 8, b"", 0
    while pos < len(data):
        n, kind = struct.unpack(">I4s", data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + n]
        if kind == b"IHDR":
            width, height, depth, color, _, _, interlace = struct.unpack(">IIBBBBB", body)
            assert depth == 8 and color in (2, 6) and interlace == 0, f"{path}: unsupported PNG"
            bpp = 3 if color == 2 else 4
        elif kind == b"IDAT":
            idat += body
        pos += 12 + n
    raw = zlib.decompress(idat)
    stride = width * bpp
    rows, prev = [], bytearray(stride)
    for y in range(height):
        start = y * (stride + 1)
        kind, line = raw[start], bytearray(raw[start + 1:start + 1 + stride])
        for i in range(stride):
            a = line[i - bpp] if i >= bpp else 0
            b = prev[i]
            c = prev[i - bpp] if i >= bpp else 0
            if kind == 1:
                line[i] = (line[i] + a) & 255
            elif kind == 2:
                line[i] = (line[i] + b) & 255
            elif kind == 3:
                line[i] = (line[i] + (a + b) // 2) & 255
            elif kind == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append(bytes(line[j] for j in range(stride) if j % bpp < 3))
        prev = line
    return width, height, rows


def pixel_difference(a, b):
    """Fraction of pixels whose RGB differs at all."""
    wa, ha, ra = read_png(a)
    wb, hb, rb = read_png(b)
    if (wa, ha) != (wb, hb):
        return 1.0
    differing = 0
    for x, y in zip(ra, rb):
        if x != y:
            differing += sum(1 for i in range(0, len(x), 3) if x[i:i + 3] != y[i:i + 3])
    return differing / (wa * ha)


def close(a, b):
    return abs(a - b) <= ABS_TOL + REL_TOL * max(abs(a), abs(b))


def compare_buffers(swift, rust):
    """Every (buffer, element, field, swift value, rust value) that differs. A padded struct is
    longer on one side; the extra floats must be zero."""
    names = swift.get("names", {})
    out = []
    sb, rb = swift["buffers"], rust["buffers"]
    for key in sorted(set(sb) | set(rb)):
        if key not in sb or key not in rb:
            out.append((key, None, "missing on " + ("Swift" if key not in sb else "Rust"), None, None))
            continue
        if len(sb[key]) != len(rb[key]):
            out.append((key, None, "count", len(sb[key]), len(rb[key])))
            continue
        fields = names.get(key, [])
        for e, (s, r) in enumerate(zip(sb[key], rb[key])):
            for i in range(max(len(s), len(r))):
                x = s[i] if i < len(s) else 0.0
                y = r[i] if i < len(r) else 0.0
                if not close(x, y):
                    out.append((key, e, fields[i] if i < len(fields) else f"[{i}]", x, y))
    return out


def run(cmd, env=None):
    p = subprocess.run(cmd, capture_output=True, text=True, env=env)
    if p.returncode != 0:
        raise RuntimeError(f"{' '.join(cmd)} failed:\n{p.stderr.strip()[-2000:]}")


def listed_scenes(rust):
    p = subprocess.run([rust, "--list-scenes"], capture_output=True, text=True, check=True)
    # hidden scenes the port hasn't done are marked; the Mac's listed scenes are all ported
    return [line.split()[0] for line in p.stdout.splitlines() if line.strip() and "not ported" not in line]


def matches(rule, scene, time, diff):
    key, _, field, _, _ = diff
    return (rule.get("scene", "*") in ("*", scene) and rule.get("time", "*") in ("*", time)
            and rule["buffer"] == key and rule.get("field", "*") in ("*", field))


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--swift", default=os.path.join(ROOT, ".build/release/DeepField"))
    ap.add_argument("--rust", default=os.path.join(ROOT, "windows/target/release/deepfield"))
    ap.add_argument("--scenes", help="comma-separated scene kinds (default: every listed scene)")
    ap.add_argument("--times", default="10,300,5000", help="comma-separated seconds")
    ap.add_argument("--size", default="640x270")
    ap.add_argument("--pixels", type=float, default=0.01,
                    help="largest fraction of differing pixels allowed (dither steps flip a few)")
    ap.add_argument("--known", default=os.path.join(os.path.dirname(__file__), "known.json"))
    ap.add_argument("--out", help="keep the renders and dumps here")
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--no-event-cases", action="store_true", help="skip the forced events")
    a = ap.parse_args()

    out = a.out or tempfile.mkdtemp(prefix="parity-")
    os.makedirs(out, exist_ok=True)
    known = json.load(open(a.known)) if os.path.exists(a.known) else []
    scenes = a.scenes.split(",") if a.scenes else listed_scenes(a.rust)
    times = a.times.split(",")
    # Sparkle is beside the SwiftPM build, not in a bundle; set on the exec itself, since macOS
    # drops DYLD_* through /bin/sh
    env = dict(os.environ, DYLD_FRAMEWORK_PATH=os.path.join(ROOT, ".build/out/Products/Release"))

    def one(scene, time, event=None):
        label = time if event is None else f"{time} event {event}"
        base = os.path.join(out, f"{scene}-{time}" + ("" if event is None else f"-event{event}"))
        common = ["--scene", scene, "--time", time, "--size", a.size]
        if event is not None:
            common += ["--demo", f"{event}:{EVENT_START}"]
        # the Mac takes a patch over --defaults; the port reads a file, leniently over its defaults
        patch = json.dumps(PATCHES.get(scene, {}))
        with open(base + "-config.json", "w") as f:
            f.write(patch)
        run([a.swift, "--snapshot", base + "-swift.png", "--uniforms", base + "-swift.json", "--defaults",
             "--config", patch] + common, env)
        run([a.rust, "--snapshot", base + "-rust.png", "--uniforms", base + "-rust.json",
             "--config", base + "-config.json"] + common)
        diffs = compare_buffers(json.load(open(base + "-swift.json")), json.load(open(base + "-rust.json")))
        return scene, label, diffs, pixel_difference(base + "-swift.png", base + "-rust.png")

    failed, used = False, set()
    with concurrent.futures.ThreadPoolExecutor(a.jobs) as pool:
        jobs = [pool.submit(one, s, t) for s in scenes for t in times]
        if not a.no_event_cases:
            jobs += [pool.submit(one, s, str(EVENT_START + 12), e) for s, e in EVENT_CASES if s in scenes]
        results = []
        for j in jobs:
            try:
                results.append(j.result())
            except RuntimeError as e:
                print(f"ERROR {e}")
                failed = True
    for scene, time, diffs, pixels in sorted(results):
        unexpected = []
        for d in diffs:
            rule = next((i for i, r in enumerate(known) if matches(r, scene, time, d)), None)
            if rule is None:
                unexpected.append(d)
            else:
                used.add(rule)
        ok = not unexpected and pixels <= a.pixels
        failed |= not ok
        status = "ok  " if ok else "FAIL"
        print(f"{status} {scene:20s} t={time:>15s}  pixels {100 * pixels:5.2f}%  "
              f"buffers {len(diffs) - len(unexpected)} known, {len(unexpected)} new")
        for key, e, field, x, y in unexpected[:12]:
            where = key if e is None else f"{key}[{e}].{field}"
            print(f"       {where:34s} swift {x!r:>14}  rust {y!r:>14}")
        if len(unexpected) > 12:
            print(f"       ... {len(unexpected) - 12} more")
    for i, r in enumerate(known):
        if i not in used and not a.scenes:
            print(f"note: known difference no longer seen: {r}")
    print(f"renders and dumps in {out}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
