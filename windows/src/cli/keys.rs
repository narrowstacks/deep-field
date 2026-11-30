//! Settings by key for the command line (CLI/ConfigKeys.swift). Keys are the saved format's (the
//! config's JSON keys), and nested values take a dotted path (`palette.core`). Colors read and
//! write as hex.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::config::{SceneKind, WallpaperConfig};

/// Through text rather than `to_value`, which widens the colors' f32 channels to long f64s
/// (0.824 to 0.8240000009536743); written out they stay as short as the Mac writes them.
pub fn object(c: &WallpaperConfig) -> Map<String, Value> {
    match serde_json::to_string(c).ok().and_then(|t| serde_json::from_str(&t).ok()) {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

pub fn split(key: &str) -> Vec<&str> {
    key.split('.').collect()
}

pub fn value_at<'a>(path: &[&str], dict: &'a Map<String, Value>) -> Option<&'a Value> {
    let (first, rest) = path.split_first()?;
    let mut current = dict.get(*first)?;
    for p in rest {
        current = current.as_object()?.get(*p)?;
    }
    Some(current)
}

fn set_at(value: Value, path: &[&str], dict: &mut Map<String, Value>) {
    let Some((first, rest)) = path.split_first() else { return };
    if rest.is_empty() {
        dict.insert(first.to_string(), value);
        return;
    }
    let entry = dict.entry(first.to_string()).or_insert_with(|| Value::Object(Map::new()));
    if !entry.is_object() {
        *entry = Value::Object(Map::new());
    }
    if let Value::Object(m) = entry {
        set_at(value, rest, m);
    }
}

// MARK: value types

pub fn is_color(v: &Value) -> bool {
    match v {
        Value::Object(d) => d.len() == 3 && ["r", "g", "b"].iter().all(|k| d.get(*k).is_some_and(Value::is_number)),
        _ => false,
    }
}

pub fn hex(d: &Value) -> String {
    let byte = |k: &str| ((d.get(k).and_then(Value::as_f64).unwrap_or(0.0) * 255.0).round() as i64).clamp(0, 255);
    format!("#{:02x}{:02x}{:02x}", byte("r"), byte("g"), byte("b"))
}

/// `#rgb`, `#rrggbb` or the same without `#`.
pub fn color_from_hex(s: &str) -> Option<Value> {
    let h = s.strip_prefix('#').unwrap_or(s);
    let h: String = if h.len() == 3 { h.chars().flat_map(|c| [c, c]).collect() } else { h.to_string() };
    if h.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(&h, 16).ok()?;
    let c = |shift: u32| (((v >> shift) & 0xff) as f64 / 255.0 * 1000.0).round() / 1000.0;
    Some(serde_json::json!({ "r": c(16), "g": c(8), "b": c(0) }))
}

/// Readable value: colors as hex, scalars bare, everything else compact JSON.
pub fn display(v: &Value) -> String {
    match v {
        _ if is_color(v) => hex(v),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => number(n.as_f64().unwrap_or(0.0)),
        Value::String(s) => s.clone(),
        _ => json(v, false),
    }
}

pub fn number(x: f64) -> String {
    if x == x.round() && x.abs() < 1e15 {
        format!("{}", x as i64)
    } else {
        format!("{x}")
    }
}

/// Objects with their keys sorted, as the Mac prints with `.sortedKeys`.
fn sorted(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            Value::Object(keys.into_iter().map(|k| (k.clone(), sorted(&m[k]))).collect())
        }
        Value::Array(a) => Value::Array(a.iter().map(sorted).collect()),
        _ => v.clone(),
    }
}

pub fn json(v: &Value, pretty: bool) -> String {
    let v = sorted(v);
    if pretty { serde_json::to_string_pretty(&v) } else { serde_json::to_string(&v) }.unwrap_or_default()
}

// MARK: keys

/// Per-scene image and tilt storage is managed by the scene switch, so it's left out.
pub const INTERNAL_KEYS: [&str; 6] = ["sceneImage", "sharedImage", "sceneTilt", "sharedTilt", "phoneFraming", "tdeCycleMinutes"];
pub const IMAGE_KEYS: [&str; 12] = ["saturation", "brightness", "contrast", "blackPoint", "highlights", "vignette", "bloom",
                                    "bloomRadius", "bloomThreshold", "pixelSize", "levels", "dither"];

/// Every settable key path: top-level keys, plus `palette.<color>` and the like for nested objects.
pub fn all_paths(c: &WallpaperConfig) -> Vec<String> {
    let mut out = Vec::new();
    for (key, value) in object(c) {
        if INTERNAL_KEYS.contains(&key.as_str()) {
            continue;
        }
        match &value {
            Value::Object(nested) if !is_color(&value) => out.extend(nested.keys().map(|k| format!("{key}.{k}"))),
            _ => out.push(key),
        }
    }
    out.sort();
    out
}

/// `kind`'s own saved keys, with its palette colors as `palette.<color>`, less those the command
/// line doesn't set.
pub fn scene_keys(kind: SceneKind) -> Vec<String> {
    crate::customization::scene_keys(kind).into_iter().filter(|k| !INTERNAL_KEYS.contains(&k.as_str())).collect()
}

/// The allowed values of a choice setting.
pub fn choices(key: &str) -> Option<Vec<&'static str>> {
    WallpaperConfig::choices(key)
}

pub fn suggestions(key: &str, paths: &[String]) -> Vec<String> {
    let k = key.to_lowercase();
    let contains: Vec<String> =
        paths.iter().filter(|p| p.to_lowercase().contains(&k) || k.contains(&p.to_lowercase())).take(5).cloned().collect();
    if !contains.is_empty() {
        return contains;
    }
    let mut near: Vec<(&String, usize)> =
        paths.iter().map(|p| (p, edit_distance(&p.to_lowercase(), &k))).filter(|(_, d)| *d <= 3).collect();
    near.sort_by_key(|(_, d)| *d);
    near.into_iter().take(5).map(|(p, _)| p.clone()).collect()
}

fn edit_distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.is_empty() || b.is_empty() {
        return a.len().max(b.len());
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut prev = row[0];
        row[0] = i;
        for j in 1..=b.len() {
            let cur = row[j];
            row[j] = (row[j] + 1).min(row[j - 1] + 1).min(prev + usize::from(a[i - 1] != b[j - 1]));
            prev = cur;
        }
    }
    row[b.len()]
}

/// "did you mean ...?" for an unknown name, or nothing.
pub fn did_you_mean(near: &[String]) -> String {
    if near.is_empty() { String::new() } else { format!(" (did you mean {}?)", near.join(", ")) }
}

// MARK: assignments

pub struct Assignment {
    pub key: String,
    pub raw: String,
}

pub fn is_assignment(arg: &str) -> bool {
    matches!(arg.find('='), Some(i) if i > 0) && !arg.starts_with('-')
}

pub fn assignments(args: &[String]) -> Result<Vec<Assignment>, String> {
    args.iter()
        .map(|arg| match arg.split_once('=') {
            Some((k, v)) if is_assignment(arg) => Ok(Assignment { key: k.to_string(), raw: v.to_string() }),
            _ => Err(format!("expected KEY=VALUE, got \u{201C}{arg}\u{201D}")),
        })
        .collect()
}

/// A JSON value as an assignment, the way `reset` and `--config` give one.
pub fn assignment_of(key: &str, v: &Value) -> Assignment {
    Assignment { key: key.to_string(), raw: if is_color(v) { display(v) } else { json(v, false) } }
}

/// The raw text as the JSON type the key already holds.
fn parse(raw: &str, current: &Value, key: &str) -> Result<Value, String> {
    let json_value = || serde_json::from_str::<Value>(raw).ok();
    if is_color(current) {
        if let Some(c) = color_from_hex(raw) {
            return Ok(c);
        }
        return match json_value() {
            Some(d) if is_color(&d) => Ok(d),
            _ => Err(format!("{key} is a color: use hex like #ff8a3d")),
        };
    }
    match current {
        Value::Bool(_) => match raw.to_lowercase().as_str() {
            "true" | "yes" | "on" | "1" => Ok(Value::Bool(true)),
            "false" | "no" | "off" | "0" => Ok(Value::Bool(false)),
            _ => Err(format!("{key} is on or off: use true or false")),
        },
        // a whole number stays one for a whole-number setting, which serde won't read from 4.0
        Value::Number(n) => match raw.trim().parse::<f64>() {
            Ok(x) if x.is_finite() && n.is_i64() && x == x.trunc() && x.abs() < 9e15 => Ok(serde_json::json!(x as i64)),
            Ok(x) if x.is_finite() => Ok(serde_json::json!(x)),
            _ => Err(format!("{key} is a number, got \u{201C}{raw}\u{201D}")),
        },
        Value::String(_) => Ok(match json_value() {
            Some(Value::String(s)) => Value::String(s),
            _ => Value::String(raw.to_string()),
        }),
        _ => json_value().ok_or(format!("{key} takes JSON, like {}", json(current, false))),
    }
}

fn same(a: &Value, b: Option<&Value>) -> bool {
    let Some(b) = b else { return false };
    if let (Value::Number(x), Value::Number(y)) = (a, b) {
        let (x, y) = (x.as_f64().unwrap_or(0.0), y.as_f64().unwrap_or(0.0));
        return (x - y).abs() <= 1e-6 * x.abs().max(1.0);
    }
    json(a, false) == json(b, false)
}

/// `config` with the assignments applied. `scene` goes through the scene switch, so the new scene
/// brings its own tilt and image settings, whatever order they're given in; everything else
/// merges into the saved format and is decoded with the same lenient decoder as the saved
/// settings. A value that decoder rejects is an error, one it clamps or wraps is a warning.
pub fn apply(list: &[Assignment], config: &WallpaperConfig, listed_only: bool)
             -> Result<(WallpaperConfig, Vec<String>), String> {
    let mut base = config.clone();
    let mut rest = Vec::new();
    for a in list {
        if a.key == "scene" {
            base.set_scene(scene_named(&a.raw, listed_only, None)?);
        } else {
            rest.push(a);
        }
    }
    if rest.is_empty() {
        return Ok((base, vec![]));
    }
    let paths = all_paths(&base);
    let mut dict = object(&base);
    let mut wanted = Vec::new();
    for a in rest {
        let path = split(&a.key);
        let current = match value_at(&path, &dict) {
            Some(v) if !INTERNAL_KEYS.contains(&path[0]) => v.clone(),
            _ => {
                return Err(format!("unknown setting \u{201C}{}\u{201D}{}\n`deepfield keys --all` lists them", a.key,
                                   did_you_mean(&suggestions(&a.key, &paths))));
            }
        };
        let v = parse(&a.raw, &current, &a.key)?;
        set_at(v.clone(), &path, &mut dict);
        wanted.push((a, v));
    }
    let text = serde_json::to_string(&Value::Object(dict)).map_err(|e| e.to_string())?;
    let decoded = WallpaperConfig::decode_live(&text).ok_or("those settings don't decode")?;
    let after = object(&decoded);
    let mut warnings = Vec::new();
    for (a, v) in wanted {
        let got = value_at(&split(&a.key), &after);
        if same(&v, got) {
            continue;
        }
        if v.is_string() || is_color(&v) || v.is_boolean() || got.is_none() {
            let mut msg = format!("\u{201C}{}\u{201D} isn't a valid value for {}", a.raw, a.key);
            if let Some(c) = choices(&a.key) {
                msg += &format!(" (choose from {})", c.join(", "));
            }
            return Err(msg);
        }
        if a.key == "tilt" && !decoded.scene.has_tilt() {
            warnings.push(format!("{} has no tilt, so it wasn't changed", decoded.scene.title()));
            continue;
        }
        warnings.push(format!("{} was changed to {}", a.key, got.map(display).unwrap_or("?".into())));
    }
    Ok((decoded, warnings))
}

// MARK: scenes and presets

fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// A number that differs from run to run, for `random`.
fn random_index(n: usize) -> usize {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let mut z = (nanos as u64).wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) % n.max(1) as u64) as usize
}

/// A scene by id or title, ignoring case, spaces and punctuation ("ringed-planet", "Star
/// Close-up"). `random` picks a listed scene other than `current`.
pub fn scene_named(name: &str, listed_only: bool, current: Option<SceneKind>) -> Result<SceneKind, String> {
    let n = norm(name);
    if n == "random" || n == "shuffle" {
        let pool: Vec<SceneKind> = SceneKind::listed().into_iter().filter(|k| Some(*k) != current).collect();
        return Ok(pool.get(random_index(pool.len())).copied().unwrap_or(SceneKind::BlackHole));
    }
    let pool: Vec<SceneKind> = if listed_only { SceneKind::listed() } else { SceneKind::all().to_vec() };
    if let Some(k) = pool.iter().find(|k| norm(k.raw()) == n || norm(k.title()) == n) {
        return Ok(*k);
    }
    let near: Vec<SceneKind> =
        pool.iter().copied().filter(|k| !n.is_empty() && (norm(k.raw()).contains(&n) || norm(k.title()).contains(&n))).collect();
    if near.len() == 1 {
        return Ok(near[0]);
    }
    Err(format!(
        "no scene called \u{201C}{name}\u{201D}{}",
        if near.is_empty() {
            "; `deepfield scenes` lists them".to_string()
        } else {
            format!(" (did you mean {}?)", near.iter().map(|k| k.raw()).collect::<Vec<_>>().join(", "))
        }
    ))
}

/// A path from the command line, relative to the folder it was run in, with `~` for the home
/// folder.
pub fn resolve(path: &str, cwd: &Path) -> PathBuf {
    let p = match path.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default();
            home.join(rest.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(path),
    };
    if p.is_absolute() { p } else { cwd.join(p) }
}

/// Presets by name (PresetLookup): the user's saved presets first, then the palette presets,
/// then the scene's own color presets; or a `.deepfield` file.
pub fn apply_preset(name: &str, c: &mut WallpaperConfig, cwd: &Path) -> Result<(), String> {
    use crate::presets::{read_file, PresetStore, FILE_EXTENSION};
    let path = resolve(name, cwd);
    let lower = name.to_lowercase();
    if lower.ends_with(&format!(".{FILE_EXTENSION}")) || lower.ends_with(".json") || path.is_file() {
        *c = read_file(&path)?.applied(c);
        return Ok(());
    }
    if let Some(p) = PresetStore::load().named(name) {
        *c = p.applied(c);
        return Ok(());
    }
    if let Some((_, p)) = crate::palette::PaletteConfig::presets().into_iter().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
        c.palette = p;
        return Ok(());
    }
    if let Some(p) = crate::color_presets::color_presets(c.scene).into_iter().find(|p| p.name.eq_ignore_ascii_case(name)) {
        p.apply(c);
        return Ok(());
    }
    Err(format!("no preset called \u{201C}{name}\u{201D}; `deepfield presets` lists them"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(c: &WallpaperConfig, args: &[&str]) -> Result<(WallpaperConfig, Vec<String>), String> {
        let list = assignments(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())?;
        apply(&list, c, true)
    }

    #[test]
    fn assignments_take_each_type() {
        let c = WallpaperConfig::default();
        let (n, w) = set(&c, &["bloom=0.6", "pixelSize=4", "dither=blueNoise", "palette.core=#ffd27a", "darkMatter=off"]).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(n.bloom, 0.6);
        assert_eq!(n.pixel_size, 4);
        assert_eq!(n.dither.raw(), "blueNoise");
        assert!(!n.dark_matter);
        assert_eq!(display(value_at(&["palette", "core"], &object(&n)).unwrap()), "#ffd27a");
    }

    #[test]
    fn bad_values_are_errors_and_clamps_are_warnings() {
        let c = WallpaperConfig::default();
        assert!(set(&c, &["dither=plaid"]).unwrap_err().contains("choose from"));
        assert!(set(&c, &["bloom=lots"]).is_err());
        assert!(set(&c, &["bloomz=1"]).unwrap_err().contains("did you mean bloom"));
        assert!(set(&c, &["sceneImage={}"]).is_err());
        let (_, w) = set(&c, &["bloom=99"]).unwrap();
        assert_eq!(w.len(), 1, "{w:?}");
    }

    #[test]
    fn a_color_equal_to_an_old_saved_one_is_kept() {
        // the comet dust's tuned light, which the saved-config loader would migrate to its pick
        let c = WallpaperConfig::default();
        let (n, w) = set(&c, &[r#"cometDustColor={"r":1.0,"g":0.85,"b":0.6}"#]).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!((n.comet_dust_color.r, n.comet_dust_color.g, n.comet_dust_color.b), (1.0, 0.85, 0.6));
    }

    #[test]
    fn scene_switches_bring_their_own_settings() {
        let c = WallpaperConfig::default();
        // in either order, the tilt given is the new scene's
        let (a, _) = set(&c, &["tilt=20", "scene=comet"]).unwrap();
        let (b, _) = set(&c, &["scene=comet", "tilt=20"]).unwrap();
        assert_eq!((a.scene, a.tilt), (SceneKind::Comet, 20.0));
        assert_eq!(a, b);
    }

    #[test]
    fn scenes_by_name() {
        assert_eq!(scene_named("ringed planet", true, None).unwrap(), SceneKind::RingedPlanet);
        assert_eq!(scene_named("RINGED-PLANET", true, None).unwrap(), SceneKind::RingedPlanet);
        assert_ne!(scene_named("random", true, Some(SceneKind::Comet)).unwrap(), SceneKind::Comet);
        assert!(scene_named("nosuch", true, None).is_err());
    }

    #[test]
    fn choices_come_from_the_enums() {
        assert!(choices("dither").unwrap().contains(&"blueNoise"));
        assert!(choices("galaxyType").unwrap().contains(&"barred"));
        assert!(choices("bloom").is_none());
        assert!(choices("palette").is_none());
    }

    #[test]
    fn every_scene_key_exists() {
        let paths = all_paths(&WallpaperConfig::default());
        for &k in SceneKind::ALL {
            for key in scene_keys(k) {
                assert!(paths.contains(&key), "{k:?}: {key}");
            }
        }
        for key in IMAGE_KEYS {
            assert!(paths.contains(&key.to_string()), "{key}");
        }
    }
}
