#!/usr/bin/env python3
"""Compares the frame time of two builds (or two versions of the shaders) and says whether the
difference is outside the noise, then checks that they draw the same pixels.

A single `--benchmark` run can't settle a shader change: another app on the GPU, a clock change or
the GPU warming up moves it by more than most edits do (a baseline once ran 2 to 3 ms slow and
made a slower change look 15% faster). So this runs baseline (A) and candidate (B) in turns, in
fresh processes, alternating which goes first (AB, BA, AB, ...) so a drift hits both alike. Each
run renders `--warmup` dropped frames and then `--frames` timed ones, and counts as the median of
those. Every round pairs an A run with the B run beside it, and the verdict comes from the B/A
ratios: their median, with a 95% interval over the rounds that assumes nothing about the noise.

    # shaders only: one dev-shaders build, the shaders at a git ref against the working tree
    scripts/bench/ab.py --base main --scene eclipse --size 3840x2160
    # any change: two builds (see docs/DEVELOPMENT.md for making the baseline one)
    scripts/bench/ab.py --a ../base/target/release/deepfield --b target/release/deepfield --scene eclipse
    # the noise floor: the same build against itself
    scripts/bench/ab.py --scene eclipse --rounds 10

Exit codes: 0 when it ran (whatever the verdict), 1 on an error, 3 when `--pixels` found frames
that differ. Only the standard library is used, so it runs as is on macOS, Windows and Linux.
"""
import argparse
import hashlib
import json
import math
import os
import pathlib
import struct
import subprocess
import sys
import tarfile
import tempfile
import zlib

REPO = pathlib.Path(__file__).resolve().parent.parent.parent

# Settings whose values reach different shader paths, rendered one by one in the pixel check
# (`--vary` replaces these). A scene missing here is checked at its defaults.
DEFAULT_VARY = {
    "eclipse": [("eclipseWorld", ["rock", "ice", "desert", "basalt"])],
}


# ---------------------------------------------------------------- statistics

def median(xs):
    return quantile(xs, 0.5)


def quantile(xs, q):
    """Linear interpolation between the closest ranks (numpy's default)."""
    s = sorted(xs)
    if not s:
        raise ValueError("no samples")
    pos = (len(s) - 1) * q
    lo = math.floor(pos)
    hi = min(lo + 1, len(s) - 1)
    return s[lo] + (s[hi] - s[lo]) * (pos - lo)


def median_ci(xs, level=0.95):
    """A distribution-free interval for the median of `xs`: the k-th smallest and k-th largest
    values, with k the largest rank whose binomial tails stay within 1 - level (the sign test's
    interval). It assumes nothing about the noise's shape, which a busy GPU makes lopsided, and
    a bootstrap with a handful of rounds is overconfident (four A/A rounds that all came out one way
    looked like a 9% change). Returns (low, high, coverage), or None when there are too few values
    for that level (under 6 at 95%)."""
    s = sorted(xs)
    n = len(s)
    best = None
    for k in range(1, n // 2 + 1):
        tail = sum(math.comb(n, i) for i in range(k)) / 2 ** n
        if 2 * tail <= 1 - level:
            best = (s[k - 1], s[n - k], 1 - 2 * tail)
    return best


def compare(a_runs, b_runs, min_effect):
    """The verdict on paired runs: a_runs[i] and b_runs[i] ran next to each other (ms per frame).
    Changes are in percent of A, negative meaning B is faster."""
    if len(a_runs) != len(b_runs) or not a_runs:
        raise ValueError("compare needs paired runs")
    changes = [(b / a - 1) * 100 for a, b in zip(a_runs, b_runs)]
    change = median(changes)
    ci = median_ci(changes)
    a_med = median(a_runs)
    r = {
        "a_ms": a_med, "b_ms": median(b_runs),
        "a_range": [min(a_runs), max(a_runs)], "b_range": [min(b_runs), max(b_runs)],
        # how far A itself moved between rounds: the drift interleaving protects against
        "a_drift_pct": (max(a_runs) - min(a_runs)) / a_med * 100,
        "change_pct": change, "changes_pct": changes,
        "ci_pct": list(ci[:2]) if ci else None, "ci_coverage": ci[2] if ci else None,
        # half the middle spread of the pair changes: what one more round would typically move by
        "pair_noise_pct": (quantile(changes, 0.75) - quantile(changes, 0.25)) / 2,
        "b_faster_rounds": sum(c < 0 for c in changes), "rounds": len(changes),
        "min_effect_pct": min_effect,
    }
    if ci is None:
        r["verdict"] = "too few rounds"
        r["summary"] = (f"B is {change:+.1f}% against A, but {len(changes)} rounds can't separate that from "
                        "the noise: use --rounds 8 or more.")
        return r
    lo, hi, coverage = ci
    interval = f"{coverage * 100:.0f}% interval {lo:+.1f}% to {hi:+.1f}%"
    if lo > 0 or hi < 0:
        word = "faster" if change < 0 else "slower"
        if min(abs(lo), abs(hi)) >= min_effect:
            r["verdict"] = word
            r["summary"] = f"B is {abs(change):.1f}% {word} than A ({interval}), outside the noise."
        else:
            r["verdict"] = "likely " + word
            r["summary"] = (f"B is likely {abs(change):.1f}% {word} than A ({interval}), but the interval "
                            f"reaches inside {min_effect:g}%: run more rounds to settle it.")
    else:
        r["verdict"] = "same"
        r["summary"] = (f"No difference outside the noise: B is {change:+.1f}% against A, and the "
                        f"{interval} includes no change.")
    return r


# ---------------------------------------------------------------- PNG

def png_pixels(path):
    """(width, height, channels, bytes) of an 8-bit, non-interlaced PNG, or None for any other
    kind (compared byte for byte instead)."""
    data = pathlib.Path(path).read_bytes()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        return None
    pos, idat, hdr = 8, [], None
    while pos < len(data):
        length, kind = struct.unpack(">I4s", data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            hdr = struct.unpack(">IIBBBBB", body)
        elif kind == b"IDAT":
            idat.append(body)
        elif kind == b"IEND":
            break
    if hdr is None:
        return None
    w, h, depth, color, _, _, interlace = hdr
    channels = {0: 1, 2: 3, 4: 2, 6: 4}.get(color)
    if depth != 8 or channels is None or interlace:
        return None
    raw = zlib.decompress(b"".join(idat))
    stride = w * channels
    out = bytearray(h * stride)
    prev = bytearray(stride)
    for y in range(h):
        f = raw[y * (stride + 1)]
        line = bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for i in range(stride):
            left = line[i - channels] if i >= channels else 0
            up = prev[i]
            if f == 1:
                line[i] = (line[i] + left) & 255
            elif f == 2:
                line[i] = (line[i] + up) & 255
            elif f == 3:
                line[i] = (line[i] + ((left + up) >> 1)) & 255
            elif f == 4:
                ul = prev[i - channels] if i >= channels else 0
                p = left + up - ul
                pa, pb, pc = abs(p - left), abs(p - up), abs(p - ul)
                line[i] = (line[i] + (left if pa <= pb and pa <= pc else up if pb <= pc else ul)) & 255
        out[y * stride:(y + 1) * stride] = line
        prev = line
    return w, h, channels, bytes(out)


def pixel_diff(path_a, path_b):
    """None when the images match, else a short description of how they differ."""
    a, b = pathlib.Path(path_a).read_bytes(), pathlib.Path(path_b).read_bytes()
    if a == b:
        return None
    pa, pb = png_pixels(path_a), png_pixels(path_b)
    if pa is None or pb is None:
        return "files differ (not an 8-bit PNG, so pixels weren't compared)"
    if pa[:3] != pb[:3]:
        return f"sizes differ ({pa[0]}x{pa[1]} against {pb[0]}x{pb[1]})"
    w, h, ch, da = pa
    db = pb[3]
    if da == db:
        return None   # same pixels, different encoding
    differing, worst = 0, 0
    for i in range(0, len(da), ch):
        d = max(abs(da[i + k] - db[i + k]) for k in range(ch))
        if d:
            differing += 1
            worst = max(worst, d)
    return f"{differing} of {w * h} pixels differ ({differing / (w * h) * 100:.2f}%), by up to {worst}/255"


# ---------------------------------------------------------------- running the app

class Side:
    def __init__(self, name, binary, shaders, bindings):
        self.name, self.binary, self.shaders, self.bindings = name, binary, shaders, bindings
        # the Mac app takes --config as JSON, the wgpu one as a file
        self.mac = pathlib.Path(binary).name == "DeepField"

    def env(self):
        env = dict(os.environ)
        if self.shaders:
            env["DEEPFIELD_METAL"] = str(self.shaders)
        if self.bindings:
            env["DEEPFIELD_SHADERS"] = str(self.bindings)
        # a `swift build` binary finds Sparkle here; set from Python, since macOS drops DYLD_* on
        # its way through the shell or /usr/bin/env
        sparkle = pathlib.Path(self.binary).parent.parent / "out" / "Products" / "Release"
        if self.mac and sparkle.is_dir() and "DYLD_FRAMEWORK_PATH" not in env:
            env["DYLD_FRAMEWORK_PATH"] = str(sparkle)
        return env

    def describe(self):
        s = str(self.binary)
        if self.shaders:
            s += f" with the shaders in {self.shaders}"
        return s

    def config_args(self, config, scratch):
        if not config:
            return ["--defaults"]
        if self.mac:
            return ["--defaults", "--config", json.dumps(config)]
        text = json.dumps(config, sort_keys=True)
        path = pathlib.Path(scratch) / f"config-{hashlib.sha1(text.encode()).hexdigest()[:12]}.json"
        path.write_text(text)
        return ["--defaults", "--config", str(path)]

    def run(self, args):
        p = subprocess.run([str(self.binary), *args], env=self.env(), capture_output=True, text=True, timeout=900)
        if p.returncode != 0:
            raise SystemExit(f"{self.name} failed ({p.returncode}): {' '.join(map(str, args))}\n{p.stdout}{p.stderr}")
        return p


def bench_once(side, scene, o, config, scratch, tag):
    out = pathlib.Path(scratch) / f"bench-{side.name}-{tag}.json"
    args = ["--benchmark", *side.config_args(config, scratch), "--scene", scene, "--size", o.size,
            "--time", str(o.time), "--frames", str(o.frames), "--warmup", str(o.warmup), "--bench-out", str(out)]
    if o.no_events:
        args.append("--no-events")
    side.run(args)
    if not out.exists():
        raise SystemExit(f"{side.name}: {side.binary} wrote no --bench-out file; is it older than this script?")
    d = json.loads(out.read_text())
    run = d["runs"][0]
    if side.shaders and not d["shaders"].startswith("DEEPFIELD_METAL="):
        raise SystemExit(f"{side.name}: {side.binary} ignored DEEPFIELD_METAL (it read {d['shaders']}). "
                         "Build it with the dev-shaders feature: cargo build --release --features dev-shaders "
                         "(windows\\scripts\\dev.ps1 -DevShaders on Windows).")
    metric = o.metric
    if metric == "gpu" and not run.get("gpu_ms"):
        raise SystemExit(f"{d['device']} has no GPU timestamps; use --metric wall")
    if metric == "state" and not run.get("state_ms"):
        raise SystemExit(f"{side.name}: --metric state needs a Mac build with scene state samples")
    samples = run[f"{metric}_ms"]
    if median(samples) <= 0:
        raise SystemExit(f"{side.name}: {d['device']} reported frames taking no time; try --metric wall")
    return d, run, samples


def benchmark(a, b, scene, o, config, scratch):
    print(f"\n{scene}: {o.rounds} rounds of {o.frames} frames at {o.size} from t = {o.time:g} s "
          f"({o.warmup} warm-up frames each), {o.metric} time")
    for i in range(o.warmup_runs):
        # the first launch pays for cold caches and a sleeping GPU
        for side in (a, b):
            bench_once(side, scene, o, config, scratch, f"{scene}-warm{i}")
    a_runs, b_runs, info = [], [], None
    for i in range(o.rounds):
        order = (a, b) if i % 2 == 0 else (b, a)
        got = {}
        for side in order:
            d, run, samples = bench_once(side, scene, o, config, scratch, f"{scene}-{i}")
            info = info or d
            got[side.name] = median(samples)
        a_runs.append(got["A"])
        b_runs.append(got["B"])
        print(f"  round {i + 1:>2} ({order[0].name}{order[1].name}): A {got['A']:.3f} ms, B {got['B']:.3f} ms, "
              f"B/A {got['B'] / got['A']:.3f}")
    r = compare(a_runs, b_runs, o.min_effect)
    r["scene"], r["device"], r["a_runs"], r["b_runs"] = scene, info["device"], a_runs, b_runs
    print(f"  on {info['device']} ({info['backend']})")
    print(f"  A: median {r['a_ms']:.3f} ms per frame (runs {r['a_range'][0]:.3f} to {r['a_range'][1]:.3f})")
    print(f"  B: median {r['b_ms']:.3f} ms per frame (runs {r['b_range'][0]:.3f} to {r['b_range'][1]:.3f})")
    print(f"  B was faster in {r['b_faster_rounds']} of {r['rounds']} rounds; a round's B/A typically moves "
          f"by {r['pair_noise_pct']:.1f}%")
    print(f"  {r['summary']}")
    if r["a_drift_pct"] > 10:
        print(f"  Note: A's own runs spread over {r['a_drift_pct']:.0f}%. "
              "Close other busy apps and repeat the test for a tighter interval.")
    return r


def variants(scene, o):
    """Config patches the pixel check renders for a scene: every combination of the --vary values."""
    vary = DEFAULT_VARY.get(scene, []) if o.vary is None else o.vary
    combos = [{}]
    for key, values in vary:
        combos = [{**c, key: v} for c in combos for v in values]
    return combos


def pixel_check(a, b, scene, o, base_config, scratch):
    sizes = o.pixel_sizes.split(",")
    times = [float(t) for t in o.pixel_times.split(",")]
    cases = [(v, s, t) for v in variants(scene, o) for s in sizes for t in times]
    print(f"\n{scene}: pixel check, {len(cases)} frames")
    failures = []
    for n, (patch, size, t) in enumerate(cases):
        config = {**(base_config or {}), **patch}
        label = ", ".join([*(f"{k}={v}" for k, v in patch.items()), size, f"t={t:g}"])
        paths = {}
        for side in (a, b):
            path = pathlib.Path(scratch) / f"px-{scene}-{n}-{side.name}.png"
            args = ["--snapshot", str(path), *side.config_args(config, scratch), "--scene", scene,
                    "--size", size, "--time", str(t)]
            if o.no_events:
                args.append("--no-events")
            side.run(args)
            paths[side.name] = (path, args)
        diff = pixel_diff(paths["A"][0], paths["B"][0])
        if diff is None:
            print(f"  same    {label}")
            continue
        # a frame A can't repeat says nothing about B
        again = pathlib.Path(scratch) / f"px-{scene}-{n}-A2.png"
        args = list(paths["A"][1])
        args[1] = str(again)
        a.run(args)
        if pixel_diff(paths["A"][0], again) is not None:
            print(f"  ?       {label}: A doesn't repeat this frame, so it can't be compared")
            continue
        print(f"  DIFFERS {label}: {diff}")
        failures.append({"case": label, "diff": diff})
    return failures


# ---------------------------------------------------------------- setup

def extract(ref, paths, dest):
    """The repo's `paths` as they are at git `ref`, under `dest`."""
    p = subprocess.run(["git", "-C", str(REPO), "archive", "--format=tar", ref, *paths],
                       capture_output=True)
    if p.returncode != 0:
        raise SystemExit(f"git archive {ref}: {p.stderr.decode().strip()}")
    with tempfile.TemporaryFile() as f:
        f.write(p.stdout)
        f.seek(0)
        with tarfile.open(fileobj=f) as t:
            if hasattr(tarfile, "data_filter"):
                t.extractall(dest, filter="data")
            else:
                t.extractall(dest)


def default_binary():
    mac = REPO / ".build" / "release" / "DeepField"
    if sys.platform == "darwin" and mac.exists():
        return mac
    exe = "deepfield.exe" if os.name == "nt" else "deepfield"
    return REPO / "target" / "release" / exe


def scalar(v):
    """A --vary value: a number or true/false as JSON, anything else as a string."""
    try:
        return json.loads(v)
    except ValueError:
        return v


def parse_vary(specs):
    if specs is None:
        return None
    out = []
    for s in specs:
        if s == "none":
            continue
        key, _, values = s.partition("=")
        if not values:
            raise SystemExit(f"--vary expects KEY=V1,V2 (got {s})")
        out.append((key, [scalar(v) for v in values.split(",")]))
    return out


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0],
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--a", type=pathlib.Path, help="baseline binary (default: this repo's release build)")
    ap.add_argument("--b", type=pathlib.Path, help="candidate binary (default: the same as --a)")
    ap.add_argument("--a-shaders", type=pathlib.Path, help="a repo 'shaders' folder for A (sets DEEPFIELD_METAL)")
    ap.add_argument("--b-shaders", type=pathlib.Path, help="a repo 'shaders' folder for B (sets DEEPFIELD_METAL)")
    ap.add_argument("--base", metavar="REF",
                    help="A runs the shaders at this git ref, B the working tree's (needs a dev-shaders build)")
    ap.add_argument("--scene", action="append", required=True, help="scene kind (repeat, or comma-separate)")
    ap.add_argument("--size", default="3840x2160")
    ap.add_argument("--time", type=float, default=300)
    ap.add_argument("--frames", type=int, default=120, help="timed frames per run")
    ap.add_argument("--warmup", type=int, default=30, help="dropped frames at the start of each run")
    ap.add_argument("--warmup-runs", type=int, default=1, help="untimed runs of each side before the rounds")
    ap.add_argument("--rounds", type=int, default=10, help="A and B runs side by side, alternating order")
    ap.add_argument("--metric", choices=["gpu", "wall", "state"], default="gpu",
                    help="GPU timestamps, wall (wgpu drained or Mac CPU encode), or state (Mac CPU scene work)")
    ap.add_argument("--min-effect", type=float, default=1.0,
                    help="percent a change must clear to count as faster or slower (default 1)")
    ap.add_argument("--config", help="JSON settings both sides start from (on top of the defaults)")
    ap.add_argument("--no-events", action="store_true")
    ap.add_argument("--pixels", action="store_true", help="also check both sides draw the same frames")
    ap.add_argument("--pixels-only", action="store_true", help="only the pixel check")
    ap.add_argument("--pixel-sizes", default="1720x720,853x480")
    ap.add_argument("--pixel-times", default="10,300,1234.5")
    ap.add_argument("--vary", action="append",
                    help="KEY=V1,V2: render each value in the pixel check (repeatable; 'none' for defaults only)")
    ap.add_argument("--json", type=pathlib.Path, help="write every number here")
    ap.add_argument("--keep", type=pathlib.Path, help="keep the runs and frames in this folder")
    o = ap.parse_args(argv)
    o.vary = parse_vary(o.vary)
    if o.rounds < 1 or o.frames < 1:
        raise SystemExit("--rounds and --frames take a number above 0")

    scenes = [s for spec in o.scene for s in spec.split(",") if s]
    config = json.loads(o.config) if o.config else None
    a_bin = (o.a or default_binary()).resolve()
    b_bin = (o.b or a_bin).resolve()
    for b in {a_bin, b_bin}:
        if not b.exists():
            raise SystemExit(f"{b} doesn't exist: build it first (see docs/DEVELOPMENT.md, Comparing performance)")

    scratch_dir = tempfile.TemporaryDirectory(prefix="deepfield-ab-")
    scratch = o.keep or pathlib.Path(scratch_dir.name)
    scratch.mkdir(parents=True, exist_ok=True)
    a_shaders, b_shaders, a_bind, b_bind = o.a_shaders, o.b_shaders, None, None
    if o.base:
        base = scratch / "base"
        # the WGSL bindings moved under crates/ in December 2026; older refs keep them at the root
        bind = "crates/render-wgpu/wgsl"
        if subprocess.run(["git", "-C", str(REPO), "cat-file", "-e", f"{o.base}:{bind}"],
                          capture_output=True).returncode != 0:
            bind = "render-wgpu/wgsl"
        extract(o.base, ["shaders", bind], base)
        a_shaders, a_bind = base / "shaders", base / bind
        b_shaders, b_bind = b_shaders or REPO / "shaders", REPO / "crates" / "render-wgpu" / "wgsl"
    a = Side("A", a_bin, a_shaders and a_shaders.resolve(), a_bind)
    b = Side("B", b_bin, b_shaders and b_shaders.resolve(), b_bind)
    print(f"A: {a.describe()}" + (f" (git {o.base})" if o.base else ""))
    print(f"B: {b.describe()}")
    if a_bin == b_bin and a.shaders == b.shaders:
        print("A and B are the same build: this measures the noise floor (expect 'no difference').")

    report = {"a": a.describe(), "b": b.describe(), "scenes": []}
    differs = False
    for scene in scenes:
        entry = {"scene": scene}
        if not o.pixels_only:
            entry["metric"] = o.metric
            entry["timing"] = benchmark(a, b, scene, o, config, scratch)
        if o.pixels or o.pixels_only:
            entry["pixel_failures"] = pixel_check(a, b, scene, o, config, scratch)
            differs |= bool(entry["pixel_failures"])
        report["scenes"].append(entry)

    if o.pixels or o.pixels_only:
        print("\nPixels: " + ("A and B draw different frames (listed above)." if differs
                              else "every frame checked is identical."))
    if o.json:
        o.json.write_text(json.dumps(report, indent=2))
    return 3 if differs else 0


if __name__ == "__main__":
    sys.exit(main())
