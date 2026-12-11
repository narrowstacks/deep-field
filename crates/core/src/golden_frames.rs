//! Golden frame buffers: every buffer `frame::bake` and `frame::frame` hand the GPU, for every
//! scene in a few configs, sizes, times and forced events, against the files in `golden_frames/`.
//! Both apps draw from this core, so the parity job can't see a change to a scene's physics; this
//! can. Each file holds a scene's cases as named fields (all-zero fields left out), so a diff
//! reads as which value moved. `events.txt` pins the event schedule's start times.
//!
//! Values are compared within a tolerance, not bit for bit: `sin`, `exp` and `powf` come from
//! each platform's libm, which may differ in the last bit, so the files hold 7 significant
//! digits and a value passes within 1e-5 of itself (relative) plus 1e-6. Counts and the event
//! start times, which are integer or exact arithmetic, must match exactly. After a deliberate
//! change, `DEEPFIELD_BLESS=1 cargo test -p deepfield-core golden_frames` rewrites the files that
//! no longer match (and only those, so blessing on another platform leaves the rest alone).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::config::{PhoneFraming, SceneKind, WallpaperConfig};
use crate::events::{DemoMap, EventSchedule, NAMED, COMET, SUPERNOVA};
use crate::frame::{bake, frame, FrameInput};
use crate::scene_params::rebase_clock;

const REL: f64 = 1e-5;
const ABS: f64 = 1e-6;
/// Live Earth's moment, frozen so the sun, Moon and planets don't follow the wall clock (late
/// January 2026, when the low case's view has planets to label).
const EARTH_DATE: f64 = 1_769_656_000.0;
/// Snapshots use seed 1 too.
const SEED: u64 = 1;
const DESKTOP: (u32, u32) = (1720, 720);
const PHONE: (u32, u32) = (390, 844);
/// Where a forced event starts, and how far into it the frame is (a fraction of its duration).
const DEMO_START: f64 = 1000.0;
const DEMO_AGE: f64 = 0.4;

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/golden_frames")
}

/// Field names and widths in floats of each GPU struct, read from the generated layouts, so the
/// files name `scene.c` rather than an offset.
fn layouts() -> BTreeMap<String, Vec<(String, usize)>> {
    let mut out = BTreeMap::new();
    let mut current: Option<(String, Vec<(String, usize)>)> = None;
    for line in include_str!("gpu_types.rs").lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("pub struct ") {
            current = Some((rest.trim_end_matches(" {").to_string(), Vec::new()));
        } else if line == "}" {
            if let Some((name, fields)) = current.take() {
                out.insert(name, fields);
            }
        } else if let (Some((_, fields)), Some(rest)) = (current.as_mut(), line.strip_prefix("pub ")) {
            let (name, ty) = rest.trim_end_matches(',').split_once(": ").expect("a field");
            let width = match ty {
                "f32" => 1,
                "V4" => 4,
                _ => ty.trim_start_matches("[f32; ").trim_end_matches(']').parse().expect("a float array"),
            };
            fields.push((name.to_string(), width));
        }
    }
    out
}

/// A float in 7 significant digits, as short as it reads.
fn num(x: f32) -> String {
    let r: f64 = format!("{:.6e}", x as f64).parse().unwrap();
    if r == 0.0 {
        "0".into()
    } else if (1e-4..1e7).contains(&r.abs()) {
        format!("{r}")
    } else {
        format!("{r:e}")
    }
}

struct Case {
    name: String,
    c: WallpaperConfig,
    size: (u32, u32),
    t: f64,
    /// where the shaders' clock counts from (0 for a render, `rebase_clock` as the app does)
    base: f64,
    demo: DemoMap,
}

/// The scene's defaults, or every setting it owns moved to `at` of its slider's range, each
/// stepper and choice to one end (`at` past half: the high one), and with `flip` its switches
/// turned over. Generic, so a new scene's settings are covered without a list here.
fn config(kind: SceneKind, varied: Option<(f64, bool)>) -> WallpaperConfig {
    let mut c = WallpaperConfig::default();
    c.set_scene(kind);
    if let Some((at, flip)) = varied {
        let Ok(Value::Object(mut m)) = serde_json::to_value(&c) else { panic!("config as JSON") };
        for (key, v) in m.iter_mut() {
            if !crate::customization::owns(kind, key) {
                continue;
            }
            if let Some(s) = crate::sliders::STEPPERS.iter().find(|s| s.key == key) {
                *v = (if at > 0.5 { s.hi } else { s.lo }).into();
            } else if let (Some(r), Value::Number(_)) = (crate::sliders::range(key), &v) {
                *v = (r.ui.0 + at * (r.ui.1 - r.ui.0)).into();
            } else if let (Some(choices), Value::String(_)) = (WallpaperConfig::choices(key), &v) {
                *v = (if at > 0.5 { choices[choices.len() - 1] } else { choices[1.min(choices.len() - 1)] }).into();
            } else if let (true, Value::Bool(b)) = (flip, &v) {
                *v = (!b).into();
            }
        }
        c = serde_json::from_value(Value::Object(m)).expect("a varied config reads back");
    }
    c.earth_freeze_time = true;
    c.earth_frozen_time = EARTH_DATE;
    c.sanitized()
}

fn cases(kind: SceneKind) -> Vec<Case> {
    let case = |name: &str, c: &WallpaperConfig, size: (u32, u32), t: f64, base: f64, demo: DemoMap| Case {
        name: format!("{name} {}x{} t={t}", size.0, size.1), c: c.clone(), size, t, base, demo,
    };
    let defaults = config(kind, None);
    let mut low = config(kind, Some((0.25, false)));
    let mut high = config(kind, Some((0.8, true)));
    high.phone_framing = Some(PhoneFraming { zoom: 1.8, shift: 0.25 });
    // Live Earth's labels are off by default and the high case turns its planets off
    low.earth_planet_labels = true;
    let mut out = vec![
        case("defaults", &defaults, DESKTOP, 300.0, 0.0, DemoMap::new()),
        // four months in, as the app sees it after a re-base
        case("defaults", &defaults, DESKTOP, 1e7, rebase_clock(1e7), DemoMap::new()),
        case("low", &low, DESKTOP, 4321.5, 0.0, DemoMap::new()),
        case("high phone", &high, PHONE, 777.25, 0.0, DemoMap::new()),
    ];
    // each of the scene's own events, and the shared sky events where the scene draws our sky
    let mut events: Vec<(String, DemoMap, f64)> = NAMED
        .iter()
        .filter(|e| e.2 == Some(kind))
        .map(|e| (e.0.to_string(), [(e.1.id, DEMO_START)].into_iter().collect(), e.1.duration))
        .collect();
    if !kind.draws_real_sky() {
        let both = [(SUPERNOVA.id, DEMO_START), (COMET.id, DEMO_START)].into_iter().collect();
        events.push(("supernova+comet".into(), both, SUPERNOVA.duration.min(COMET.duration)));
    }
    for (name, demo, duration) in events {
        out.push(case(&format!("event {name}"), &defaults, DESKTOP, DEMO_START + DEMO_AGE * duration, 0.0, demo));
    }
    out
}

/// A case's buffers as text, and any field that isn't finite.
fn dump(case: &Case, layouts: &BTreeMap<String, Vec<(String, usize)>>, bad: &mut Vec<String>) -> String {
    let (w, h) = case.size;
    let c = &case.c;
    let b = bake(c, w, h);
    let events = EventSchedule::new(SEED);
    // Live Earth is frozen at EARTH_DATE, so the wall clock is never read
    let input = FrameInput {
        elapsed: case.t, clock_base: case.base, width: w, height: h, events: &events, demo: &case.demo, orbit_time: None,
        bloom_on: c.bloom > 0.0, wall_clock: 0.0, earth_time_lapse: 0.0, calm: false,
    };
    let f = frame(c, &b, &input);
    let mut out = format!("== {}\n", case.name);
    out += &format!(
        "counts planets={} stars={} lights={} sky_planets={} labels={} shells={}\n",
        f.planets.len(), f.stars.len(), f.lights.len(), f.sky_planets.len(), f.labels.len(), b.shells
    );
    let mut put = |prefix: &str, layout: &str, floats: &[f32]| {
        let fields = &layouts[layout];
        assert_eq!(fields.iter().map(|f| f.1).sum::<usize>(), floats.len(), "{layout}'s layout");
        let mut at = 0;
        for (field, width) in fields {
            let v = &floats[at..at + width];
            at += width;
            if v.iter().any(|x| !x.is_finite()) {
                bad.push(format!("{}: {prefix}.{field} = {v:?}", case.name));
            }
            if v.iter().any(|&x| x != 0.0) {
                out += &format!("{prefix}.{field} {}\n", v.iter().map(|&x| num(x)).collect::<Vec<_>>().join(" "));
            }
        }
    };
    fn fl<T: bytemuck::Pod>(v: &[T]) -> &[f32] {
        bytemuck::cast_slice(v)
    }
    put("bake", "BakeParams", fl(&[b.params]));
    put("bake.scene", "SceneParamsGpu", fl(&[b.scene]));
    put("frame", "FrameParams", fl(&[f.frame]));
    put("palette", "PaletteGpu", fl(&[f.palette]));
    put("events", "EventsGpu", fl(&[f.events]));
    put("galaxy", "GalaxyGpu", fl(&[f.galaxy]));
    put("scene", "SceneParamsGpu", fl(&[f.scene]));
    // the lists, one item at a time so a single item still reads as an index
    for (prefix, layout, floats) in [("planet", "PlanetGpu", fl(&f.planets)), ("star", "StarGpu", fl(&f.stars)),
                                     ("light", "LightGpu", fl(&f.lights)), ("sky_planet", "SkyPlanetGpu", fl(&f.sky_planets))] {
        let size: usize = layouts[layout].iter().map(|f| f.1).sum();
        for (n, item) in floats.chunks(size).enumerate() {
            put(&format!("{prefix}[{n}]"), layout, item);
        }
    }
    for (n, l) in f.labels.iter().enumerate() {
        if l.iter().any(|x| !x.is_finite()) {
            bad.push(format!("{}: label[{n}] = {l:?}", case.name));
        }
        out += &format!("label[{n}] {}\n", l.iter().map(|&x| num(x)).collect::<Vec<_>>().join(" "));
    }
    out
}

/// A file's cases: each header line, its exact lines (`counts`), and its values by field.
type Parsed = Vec<(String, Vec<String>, BTreeMap<String, Vec<f64>>)>;

fn parse(text: &str) -> Parsed {
    let mut out: Parsed = Vec::new();
    for line in text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if let Some(name) = line.strip_prefix("== ") {
            out.push((name.to_string(), Vec::new(), BTreeMap::new()));
            continue;
        }
        let Some(case) = out.last_mut() else { continue };
        if line.starts_with("counts ") {
            case.1.push(line.to_string());
        } else {
            let mut words = line.split(' ');
            let field = words.next().unwrap().to_string();
            case.2.insert(field, words.map(|w| w.parse().unwrap_or(f64::NAN)).collect());
        }
    }
    out
}

/// What differs between the golden text and today's, beyond the tolerance.
fn differences(golden: &str, now: &str) -> Vec<String> {
    let (g, n) = (parse(golden), parse(now));
    let mut out = Vec::new();
    let names = |p: &Parsed| p.iter().map(|c| c.0.clone()).collect::<Vec<_>>();
    if names(&g) != names(&n) {
        out.push(format!("cases differ: golden {:?}, now {:?}", names(&g), names(&n)));
        return out;
    }
    for ((name, gx, gv), (_, nx, nv)) in g.iter().zip(&n) {
        if gx != nx {
            out.push(format!("{name}: golden {gx:?}, now {nx:?}"));
        }
        let fields: std::collections::BTreeSet<&String> = gv.keys().chain(nv.keys()).collect();
        for field in fields {
            let (a, b) = (gv.get(field), nv.get(field));
            let width = a.or(b).map_or(0, Vec::len);
            let zeros = vec![0.0; width];
            let (a, b) = (a.unwrap_or(&zeros), b.unwrap_or(&zeros));
            let close = a.len() == b.len()
                && a.iter().zip(b).all(|(x, y)| (x - y).abs() <= ABS + REL * x.abs().max(y.abs()));
            if !close {
                out.push(format!("{name}: {field} golden {a:?}, now {b:?}"));
            }
        }
    }
    out
}

/// Compares `text` with the golden file `name`, or with DEEPFIELD_BLESS set rewrites the file
/// if it differs. Returns what differs.
fn check(name: &str, text: &str, same: impl Fn(&str, &str) -> Vec<String>) -> Vec<String> {
    let path = dir().join(name);
    let golden = std::fs::read_to_string(&path).unwrap_or_default();
    let diffs = if golden.is_empty() { vec![format!("no {}", path.display())] } else { same(&golden, text) };
    if !diffs.is_empty() && std::env::var_os("DEEPFIELD_BLESS").is_some() {
        std::fs::create_dir_all(dir()).unwrap();
        std::fs::write(&path, text).unwrap();
        return Vec::new();
    }
    diffs.into_iter().map(|d| format!("{name}: {d}")).collect()
}

/// Every scene's buffers in each case match its golden file, and every value is finite.
#[test]
fn golden_frames() {
    let layouts = layouts();
    let (mut diffs, mut bad) = (Vec::new(), Vec::new());
    let mut cases_run = 0;
    for &kind in SceneKind::ALL {
        let mut text = format!(
            "# {}: the buffers frame() hands the GPU. Rewrite after a deliberate change with\n\
             # DEEPFIELD_BLESS=1 cargo test -p deepfield-core golden_frames\n",
            kind.title()
        );
        for case in cases(kind) {
            text += &dump(&case, &layouts, &mut bad);
            cases_run += 1;
        }
        diffs.extend(check(&format!("{}.txt", kind.raw()), &text, differences));
    }
    assert!(bad.is_empty(), "values that aren't finite:\n{}", bad.join("\n"));
    let shown: Vec<&String> = diffs.iter().take(40).collect();
    assert!(
        diffs.is_empty(),
        "{} values differ from the golden frames (of {cases_run} cases); if the change is deliberate, run\n\
         DEEPFIELD_BLESS=1 cargo test -p deepfield-core golden_frames and review the diff:\n{}",
        diffs.len(),
        shown.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n")
    );
}

/// Every event kind's start times over the first hour for two seeds, exactly: they're integer
/// and plain f64 arithmetic, the same on every platform.
#[test]
fn golden_event_starts() {
    let c = WallpaperConfig::default();
    let mut text = String::from(
        "# Event starts (seconds) in the first hour, as --list-events gives them. Rewrite after a\n\
         # deliberate change with DEEPFIELD_BLESS=1 cargo test -p deepfield-core golden_event_starts\n",
    );
    for seed in [1, 2] {
        for (id, name, starts) in EventSchedule::new(seed).list(60.0, &c) {
            let starts: Vec<String> = starts.iter().map(i64::to_string).collect();
            text += &format!("seed {seed} {name} ({id}): {}\n", starts.join(" "));
        }
    }
    let diffs = check("events.txt", &text, |g, n| if g == n { Vec::new() } else { vec!["start times differ".into()] });
    assert!(diffs.is_empty(), "{diffs:?}; if deliberate, rerun with DEEPFIELD_BLESS=1 and review the diff");
}

/// The tolerance passes a last-bit difference and catches a real one.
#[test]
fn tolerance_is_tight() {
    let g = "== a\ncounts x\nscene.a 1 0.5 1000 0\n";
    assert!(differences(g, "== a\ncounts x\nscene.a 1.000001 0.5 1000.001 1e-7\n").is_empty());
    assert_eq!(differences(g, "== a\ncounts x\nscene.a 1.0001 0.5 1000 0\n").len(), 1);
    assert_eq!(differences(g, "== a\ncounts x\nscene.a 1 0.5 1000 0\nscene.b 0.01 0 0 0\n").len(), 1);
    assert_eq!(differences(g, "== a\ncounts y\nscene.a 1 0.5 1000 0\n").len(), 1);
    assert_eq!(num(1.0), "1");
    assert_eq!(num(0.1), "0.1");
    assert_eq!(num(1e7), "1e7");
    assert_eq!(num(std::f32::consts::PI), "3.141593");
}

