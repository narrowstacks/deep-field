//! Settings by key, for both apps' `deepfield` command (the Mac through crates/ffi/src/keys.rs). Keys are
//! the saved format's (the config's JSON keys), and nested values take a dotted path
//! (`palette.core`). Colors read and write as hex. Text comes out the way the Mac has always
//! printed it (Foundation's JSON layout and key order), with numbers kept short.

use std::cmp::Ordering;
use std::path::Path;

use serde_json::{Map, Value};

use crate::config::{SceneKind, WallpaperConfig};
use crate::presets::UserPreset;
use crate::settings::{self, Kind};

/// Through text rather than `to_value`, which widens the colors' f32 channels to long f64s
/// (0.824 to 0.8240000009536743); written out they stay as short as the Mac writes them.
pub fn object(c: &WallpaperConfig) -> Map<String, Value> {
    match serde_json::to_string(c).ok().and_then(|t| serde_json::from_str(&t).ok()) {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

/// A key's path. Empty parts are dropped, as Swift's `split` drops them (`.bloom` is `bloom`).
pub fn split(key: &str) -> Vec<&str> {
    key.split('.').filter(|p| !p.is_empty()).collect()
}

pub fn value_at<'a>(path: &[&str], dict: &'a Map<String, Value>) -> Option<&'a Value> {
    let (first, rest) = path.split_first()?;
    let mut current = dict.get(*first)?;
    for p in rest {
        current = current.as_object()?.get(*p)?;
    }
    Some(current)
}

/// A config's values by key path, from the settings table where the path is one of its settings,
/// else from the whole config's JSON, written out once on first need. Either way the value is
/// the one `object` holds.
struct Lookup<'a> {
    config: &'a WallpaperConfig,
    dict: Option<Map<String, Value>>,
}

impl<'a> Lookup<'a> {
    fn new(config: &'a WallpaperConfig) -> Self {
        Lookup { config, dict: None }
    }

    fn dict(&mut self) -> &Map<String, Value> {
        self.dict.get_or_insert_with(|| object(self.config))
    }

    fn value(&mut self, path: &[&str]) -> Option<Value> {
        match settings::find_path(path) {
            Some(s) => s.saved(self.config),
            None => value_at(path, self.dict()).cloned(),
        }
    }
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
    let h: String = if h.chars().count() == 3 { h.chars().flat_map(|c| [c, c]).collect() } else { h.to_string() };
    if h.len() != 6 {
        return None;
    }
    // Swift's UInt32(_:radix:) takes one sign, and reads "-00000" as 0
    let v = match h.strip_prefix('-') {
        Some(rest) if !rest.starts_with('+') => u32::from_str_radix(rest, 16).ok().filter(|v| *v == 0)?,
        Some(_) => return None,
        None => u32::from_str_radix(&h, 16).ok()?,
    };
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

/// A number for people: whole numbers without a decimal point.
pub fn number(x: f64) -> String {
    if x == x.round() && x.abs() < 1e15 {
        format!("{}", x as i64)
    } else {
        describe(x)
    }
}

/// `x` as Swift's `description` writes it: the shortest digits that read back the same, in
/// exponent form below 1e-4 and from 1e16 up ("1e-05", "1.5e+16"), with ".0" on whole numbers.
pub fn describe(x: f64) -> String {
    if x.is_nan() {
        return "nan".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf" } else { "-inf" }.into();
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0.0" } else { "0.0" }.into();
    }
    // Rust's `{:e}` gives the same shortest digits; only the layout differs
    let sci = format!("{:e}", x.abs());
    let (mantissa, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let sign = if x < 0.0 { "-" } else { "" };
    if !(-4..16).contains(&exp) {
        let m = if digits.len() == 1 { digits } else { format!("{}.{}", &digits[..1], &digits[1..]) };
        format!("{sign}{m}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs())
    } else if exp < 0 {
        format!("{sign}0.{}{digits}", "0".repeat((-exp - 1) as usize))
    } else {
        let whole = exp as usize + 1;
        if digits.len() <= whole {
            format!("{sign}{digits}{}.0", "0".repeat(whole - digits.len()))
        } else {
            format!("{sign}{}.{}", &digits[..whole], &digits[whole..])
        }
    }
}

/// Text as Swift's `Double(_:)` reads it: no surrounding space, decimal or `0x` hex. Only finite
/// values, since every caller rejects the rest.
pub(crate) fn read_number(s: &str) -> Option<f64> {
    let (negative, body) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let x = match body.strip_prefix("0x") {
        Some(h) => read_hex(h)?,
        None => read_decimal(body)?,
    };
    x.is_finite().then_some(if negative { -x } else { x })
}

fn read_decimal(s: &str) -> Option<f64> {
    let (mantissa, exp) = match s.find(['e', 'E']) {
        Some(i) => (&s[..i], Some(&s[i + 1..])),
        None => (s, None),
    };
    let (whole, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() && frac.is_empty() || !digits(whole) || !digits(frac) {
        return None;
    }
    let mut text = format!("{}.{}", if whole.is_empty() { "0" } else { whole }, if frac.is_empty() { "0" } else { frac });
    if let Some(e) = exp {
        let unsigned = e.strip_prefix(['+', '-']).unwrap_or(e);
        if unsigned.is_empty() || !digits(unsigned) {
            return None;
        }
        text += &format!("e{e}");
    }
    text.parse().ok()
}

fn read_hex(s: &str) -> Option<f64> {
    let (mantissa, exp) = match s.find(['p', 'P']) {
        Some(i) => (&s[..i], Some(&s[i + 1..])),
        None => (s, None),
    };
    let (whole, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    if whole.is_empty() && frac.is_empty() {
        return None;
    }
    let mut x = 0.0f64;
    for c in whole.chars().chain(frac.chars()) {
        x = x * 16.0 + c.to_digit(16)? as f64;
    }
    let mut e = -4 * frac.len() as i32;
    if let Some(t) = exp {
        let unsigned = t.strip_prefix(['+', '-']).unwrap_or(t);
        if unsigned.is_empty() || !unsigned.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        e = e.saturating_add(t.parse::<i32>().unwrap_or(if t.starts_with('-') { i32::MIN / 2 } else { i32::MAX / 2 }));
    }
    Some(x * 2f64.powi(e))
}

// MARK: JSON text

/// JSON as the Mac prints it (JSONSerialization with sorted keys): pretty output puts " : "
/// between key and value and a blank line inside an empty list. Numbers come out short, as the
/// saved settings write them, not with the 17 digits JSONSerialization gives.
pub fn json(v: &Value, pretty: bool) -> String {
    let mut out = String::new();
    write_json(v, pretty, 0, &mut out);
    out
}

fn write_json(v: &Value, pretty: bool, indent: usize, out: &mut String) {
    let pad = |n: usize| " ".repeat(n);
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&json_number(n)),
        Value::String(s) => out.push_str(&serde_json::to_string(s).unwrap_or_default()),
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(|x| {
                let mut s = String::new();
                write_json(x, pretty, indent + 2, &mut s);
                s
            }).collect();
            wrap('[', ']', parts, pretty, indent, out, &pad);
        }
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort_by(|a, b| collate(a, b));
            let parts: Vec<String> = keys.into_iter().map(|k| {
                let mut s = serde_json::to_string(k).unwrap_or_default();
                s.push_str(if pretty { " : " } else { ":" });
                write_json(&m[k], pretty, indent + 2, &mut s);
                s
            }).collect();
            wrap('{', '}', parts, pretty, indent, out, &pad);
        }
    }
}

fn wrap(open: char, close: char, parts: Vec<String>, pretty: bool, indent: usize, out: &mut String, pad: &dyn Fn(usize) -> String) {
    out.push(open);
    if pretty {
        out.push('\n');
        let inner: Vec<String> = parts.into_iter().map(|p| format!("{}{p}", pad(indent + 2))).collect();
        out.push_str(&inner.join(",\n"));
        out.push('\n');
        out.push_str(&pad(indent));
    } else {
        out.push_str(&parts.join(","));
    }
    out.push(close);
}

fn json_number(n: &serde_json::Number) -> String {
    if n.is_i64() || n.is_u64() {
        return n.to_string();
    }
    let s = describe(n.as_f64().unwrap_or(0.0));
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

/// Foundation's sorted-keys order: letters ignore case (lowercase first between equals), digit
/// runs compare as numbers, and punctuation comes before digits and digits before letters.
fn collate(a: &str, b: &str) -> Ordering {
    fn rank(c: char) -> (u8, u32) {
        const PUNCTUATION: &str = "_-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
        if let Some(i) = PUNCTUATION.find(c) {
            (0, i as u32)
        } else if c.is_ascii_digit() {
            (1, 0)
        } else if c.is_alphabetic() {
            (2, c.to_lowercase().next().unwrap_or(c) as u32)
        } else {
            (3, c as u32)
        }
    }
    fn tokens(s: &str) -> Vec<(u8, u32, String)> {
        let mut out = Vec::new();
        let mut chars = s.chars().peekable();
        while let Some(c) = chars.next() {
            if c.is_ascii_digit() {
                let mut run = c.to_string();
                while let Some(d) = chars.peek().copied().filter(char::is_ascii_digit) {
                    run.push(d);
                    chars.next();
                }
                out.push((1, 0, run));
            } else {
                let (class, key) = rank(c);
                out.push((class, key, c.to_string()));
            }
        }
        out
    }
    fn numeric(a: &str, b: &str) -> Ordering {
        let (x, y) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
        x.len().cmp(&y.len()).then_with(|| x.cmp(y))
    }
    let (ta, tb) = (tokens(a), tokens(b));
    let primary = ta.iter().zip(&tb).map(|(x, y)| {
        x.0.cmp(&y.0).then_with(|| if x.0 == 1 { numeric(&x.2, &y.2) } else { x.1.cmp(&y.1) })
    }).find(|o| o.is_ne()).unwrap_or_else(|| ta.len().cmp(&tb.len()));
    primary.then_with(|| {
        // between keys equal but for case or leading zeros: lowercase first, then fewer digits
        ta.iter().zip(&tb).map(|(x, y)| {
            let lower = |t: &str| t.chars().all(|c| !c.is_uppercase());
            lower(&y.2).cmp(&lower(&x.2)).then_with(|| x.2.len().cmp(&y.2.len()))
        }).find(|o| o.is_ne()).unwrap_or(Ordering::Equal)
    }).then_with(|| a.cmp(b))
}

// MARK: keys

/// Per-scene image and tilt storage is managed by the scene switch, so it's left out.
pub const INTERNAL_KEYS: [&str; 6] = ["sceneImage", "sharedImage", "sceneTilt", "sharedTilt", "phoneFraming", "tdeCycleMinutes"];
pub const IMAGE_KEYS: [&str; 12] = ["saturation", "brightness", "contrast", "blackPoint", "highlights", "vignette", "bloom",
                                    "bloomRadius", "bloomThreshold", "pixelSize", "levels", "dither"];

/// Every settable key path: top-level keys, plus `palette.<color>` for the palette's colors. The
/// same for every config, since only internal keys are ever left out of the saved JSON.
pub fn all_paths() -> Vec<String> {
    let mut out: Vec<String> =
        settings::all().iter().filter(|s| !s.internal && !s.has_parts).map(|s| s.key.clone()).collect();
    out.sort();
    out
}

/// `kind`'s own saved keys that can be set by name, with its palette colors as `palette.<color>`.
pub fn scene_keys(kind: SceneKind) -> Vec<String> {
    crate::customization::scene_keys(kind).into_iter().filter(|k| !INTERNAL_KEYS.contains(&k.as_str())).collect()
}

/// The keys `deepfield keys` lists: every one, or the scene's own and the image settings.
pub fn listed_keys(c: &WallpaperConfig, all: bool) -> Vec<String> {
    if all {
        all_paths()
    } else {
        scene_keys(c.scene).into_iter().chain(IMAGE_KEYS.iter().map(|k| k.to_string())).collect()
    }
}

/// The allowed values of a choice setting.
pub fn choices(key: &str) -> Option<Vec<&'static str>> {
    WallpaperConfig::choices(key)
}

/// What kind of value a key takes, for `deepfield keys`: its choices, or color, bool, number,
/// text or json.
pub fn kind(key: &str, v: &Value) -> String {
    if let Some(choices) = choices(key) {
        return choices.join("|");
    }
    if is_color(v) {
        return "color".into();
    }
    match v {
        Value::Bool(_) => "bool",
        Value::Number(_) => "number",
        Value::String(_) => "text",
        _ => "json",
    }.into()
}

pub struct Row {
    pub key: String,
    pub value: String,
    pub kind: String,
}

/// The `keys` listing's rows: each key's value for display and its kind.
pub fn rows(c: &WallpaperConfig, keys: &[String]) -> Vec<Row> {
    let mut look = Lookup::new(c);
    keys.iter().filter_map(|key| {
        let v = look.value(&split(key))?;
        Some(Row { key: key.clone(), value: display(&v), kind: kind(key, &v) })
    }).collect()
}

/// Swift's `contains`, which never finds an empty string.
fn has(text: &str, part: &str) -> bool {
    !part.is_empty() && text.contains(part)
}

pub fn suggestions(key: &str, paths: &[String]) -> Vec<String> {
    let k = key.to_lowercase();
    let contains: Vec<String> =
        paths.iter().filter(|p| has(&p.to_lowercase(), &k) || has(&k, &p.to_lowercase())).take(5).cloned().collect();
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

/// Every setting as `deepfield get` prints them, `internal` adding the per-scene storage the
/// scene switch manages.
pub fn settings(c: &WallpaperConfig, internal: bool) -> Map<String, Value> {
    let mut d = object(c);
    if !internal {
        for k in INTERNAL_KEYS {
            d.remove(k);
        }
    }
    d
}

/// The values of `keys`, for `deepfield get`, in the order given. An empty key is the whole
/// config, as the Mac has always printed it.
pub fn get(c: &WallpaperConfig, keys: &[String]) -> Result<Vec<(String, Value)>, String> {
    let mut look = Lookup::new(c);
    keys.iter().map(|key| {
        let path = split(key);
        let v = if path.is_empty() { Some(Value::Object(look.dict().clone())) } else { look.value(&path) };
        v.map(|v| (key.clone(), v)).ok_or_else(|| {
            format!("unknown setting \u{201C}{key}\u{201D}{}", did_you_mean(&suggestions(key, &all_paths())))
        })
    }).collect()
}

// MARK: assignments

#[derive(Clone, Debug, PartialEq)]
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

/// A JSON value as an assignment, the way `reset` and `--config` give one. Colors go as JSON too:
/// as hex they'd round to 1/255 and a reset color wouldn't come back exactly.
pub fn assignment_of(key: &str, v: &Value) -> Assignment {
    Assignment { key: key.to_string(), raw: json(v, false) }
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
        Value::Number(n) => match read_number(raw) {
            // the Mac wrote whole numbers as integers, which a whole-number setting reads if they fit
            Some(x) if n.is_i64() && x == x.trunc() && x.abs() < 9.2e18 => Ok(serde_json::json!(x as i64)),
            Some(x) => Ok(serde_json::json!(x)),
            None => Err(format!("{key} is a number, got \u{201C}{raw}\u{201D}")),
        },
        Value::String(_) => Ok(match json_value() {
            Some(Value::String(s)) => Value::String(s),
            _ => Value::String(raw.to_string()),
        }),
        _ => json_value().ok_or(format!("{key} takes JSON, like {}", json(current, false))),
    }
}

/// Whether the decoder kept a value as given. Numbers compare by value all the way down, so a
/// color typed as {"r":1,...} matches the 1.0 it reads back as.
fn same(a: &Value, b: Option<&Value>) -> bool {
    let Some(b) = b else { return false };
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(0.0), y.as_f64().unwrap_or(0.0));
            (x - y).abs() <= 1e-6 * x.abs().max(1.0)
        }
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| same(v, y.get(k))),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(v, w)| same(v, Some(w))),
        _ => a == b,
    }
}

/// `config` with the assignments applied. `scene` goes through the scene switch, so the new scene
/// brings its own tilt and image settings, whatever order they're given in; everything else
/// merges into the saved format and is read with the lenient loader, but without the saved
/// settings' migrations, which would rewrite a color equal to an old tuned one. A value it rejects is an error, one it clamps or wraps is a warning.
pub fn apply(list: &[Assignment], config: &WallpaperConfig, listed_only: bool)
             -> Result<(WallpaperConfig, Vec<String>), String> {
    apply_by(list, config, listed_only, true)
}

/// The assignments, each with the value it asked for.
type Wanted<'a> = Vec<(&'a Assignment, Value)>;

/// `apply`, with `typed` false always taking the JSON way, for comparing the two.
fn apply_by(list: &[Assignment], config: &WallpaperConfig, listed_only: bool, typed: bool)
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
    let by_field = if typed { set_by_field(&rest, &base)? } else { None };
    let (decoded, wanted) = match by_field {
        Some(done) => done,
        None => set_through_json(&rest, &base)?,
    };
    let mut after = Lookup::new(&decoded);
    let mut warnings = Vec::new();
    for (a, v) in wanted {
        let path = split(&a.key);
        let got = after.value(&path);
        let got = got.as_ref();
        // the Customize window's range, and what the saved settings keep past it
        let limits = match path[..] {
            [key] => crate::sliders::limits(key).map(|r| (r.ui, r.allowed)),
            _ => None,
        };
        let tilt_ignored = a.key == "tilt" && !decoded.scene.has_tilt();
        if same(&v, got) {
            if let (Some((ui, _)), Some(x)) = (limits, v.as_f64()) {
                if (x < ui.0 || x > ui.1) && !tilt_ignored {
                    warnings.push(format!("{} is {}, outside the Customize window's {} to {}", a.key, number(x),
                                          number(ui.0), number(ui.1)));
                }
            }
            continue;
        }
        if v.is_string() || is_color(&v) || v.is_boolean() || got.is_none() {
            let mut msg = format!("\u{201C}{}\u{201D} isn't a valid value for {}", a.raw, a.key);
            if let Some(c) = choices(&a.key) {
                msg += &format!(" (choose from {})", c.join(", "));
            }
            return Err(msg);
        }
        if tilt_ignored {
            warnings.push(format!("{} has no tilt, so it wasn't changed", decoded.scene.title()));
            continue;
        }
        let mut msg = format!("{} was changed to {}", a.key, got.map(display).unwrap_or("?".into()));
        if let Some((_, (lo, hi))) = limits {
            msg += &format!(" (it takes {} to {})", number(lo), number(hi));
        }
        warnings.push(msg);
    }
    Ok((decoded, warnings))
}

/// The assignments merged into the saved format and read back with the lenient loader, which
/// falls back to the default for a value that doesn't read.
fn set_through_json<'a>(rest: &[&'a Assignment], base: &WallpaperConfig) -> Result<(WallpaperConfig, Wanted<'a>), String> {
    let paths = all_paths();
    let mut dict = object(base);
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
        wanted.push((*a, v));
    }
    let text = serde_json::to_string(&Value::Object(dict)).map_err(|e| e.to_string())?;
    let decoded = WallpaperConfig::decode_live(&text).ok_or("those settings don't decode")?;
    Ok((decoded, wanted))
}

/// The assignments set field by field through the settings table, without the JSON. That gives
/// the loader's result when every one names a number, whole number, switch, choice or color that
/// reads as the loader reads it, and `base` comes back from its JSON unchanged: then the loader
/// only sanitizes. None for anything else, which goes through the JSON; an error is the one the
/// JSON way would give first.
fn set_by_field<'a>(rest: &[&'a Assignment], base: &WallpaperConfig)
                    -> Result<Option<(WallpaperConfig, Wanted<'a>)>, String> {
    if !settings::exact_in_json(base) {
        return Ok(None);
    }
    let mut c = base.clone();
    let mut wanted = Vec::new();
    for a in rest {
        let Some(s) = settings::find_path(&split(&a.key)).filter(|s| !s.internal && s.kind != Kind::Json) else {
            return Ok(None);
        };
        let Some(current) = s.saved(&c) else { return Ok(None) };
        let v = parse(&a.raw, &current, &a.key)?;
        if !s.read(&mut c, &v) {
            return Ok(None);
        }
        wanted.push((*a, v));
    }
    Ok(Some((c.sanitized(), wanted)))
}

/// `config` with saved-format values applied by key (`render --config`).
pub fn apply_values(values: &Map<String, Value>, config: &WallpaperConfig, listed_only: bool)
                    -> Result<(WallpaperConfig, Vec<String>), String> {
    let list: Vec<Assignment> = values.iter().map(|(k, v)| assignment_of(k, v)).collect();
    apply(&list, config, listed_only)
}

/// `config` with `keys` put back to their defaults.
pub fn reset(keys: &[String], config: &WallpaperConfig) -> Result<WallpaperConfig, String> {
    let mut defaults = Lookup::new(settings::defaults());
    let list = keys.iter().map(|key| {
        defaults.value(&split(key)).map(|v| assignment_of(key, &v)).ok_or(format!("unknown setting \u{201C}{key}\u{201D}"))
    }).collect::<Result<Vec<Assignment>, String>>()?;
    Ok(apply(&list, config, true)?.0)
}

// MARK: patches

/// Changed settings by key, as their saved JSON: what one writer of config.json changed, to be
/// applied on top of the settings as they are now rather than written over them whole.
pub type Patch = Map<String, Value>;

/// The settings `new` changed from `old`, palette colors one by one (`palette.core`) so two
/// writers changing different colors both keep theirs. Per-scene storage comes too, since a
/// preset or a Reset changes it without a scene switch; a stored value that's gone is null.
pub fn patch_between(old: &WallpaperConfig, new: &WallpaperConfig) -> Patch {
    // Compared with `old` after the scene switch alone: the receiver makes the switch itself,
    // parking and restoring tilts and image settings from its own, maybe newer, storage, so only
    // what the writer changed beyond the switch goes. The palette's colors are settings of
    // their own, so the palette never goes whole.
    let mut switched = old.clone();
    switched.set_scene(new.scene);
    let mut out = Patch::new();
    for s in settings::all() {
        if s.has_parts || (s.same(&switched, new) && (s.key != "scene" || old.scene == new.scene)) {
            continue;
        }
        out.insert(s.key.clone(), s.saved(new).unwrap_or(Value::Null));
    }
    out
}

/// `config` with `patch` applied the way `deepfield set` applies settings, so values are checked
/// and clamped alike for every writer: the scene first, through the scene switch, then the
/// per-scene storage, then the rest. A value that doesn't read is an error and nothing changes.
pub fn apply_patch(patch: &Patch, config: &WallpaperConfig) -> Result<(WallpaperConfig, Vec<String>), String> {
    let mut base = config.clone();
    if let Some(v) = patch.get("scene") {
        let kind = v.as_str().and_then(SceneKind::from_raw).ok_or_else(|| format!("no scene called {}", json(v, false)))?;
        base.set_scene(kind);
    }
    let mut list = Vec::new();
    for (key, v) in patch {
        if key == "scene" {
            continue;
        }
        match settings::find(key) {
            Some(s) if s.internal => {
                if !s.read(&mut base, v) {
                    return Err(format!("\u{201C}{}\u{201D} isn't a valid value for {key}", json(v, false)));
                }
            }
            _ => list.push(assignment_of(key, v)),
        }
    }
    apply(&list, &base, false)
}

// MARK: scenes and presets

fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// A number that differs from run to run, for `random`.
fn random_index(n: usize) -> usize {
    let mut b = [0u8; 8];
    if getrandom::getrandom(&mut b).is_err() {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        b = (nanos as u64).to_le_bytes();
    }
    (u64::from_le_bytes(b) % n.max(1) as u64) as usize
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
    let near: Vec<SceneKind> = pool.iter().copied().filter(|k| has(&norm(k.raw()), &n) || has(&norm(k.title()), &n)).collect();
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

/// Names compared ignoring case as Swift's `caseInsensitiveCompare` does, with full case folding
/// ("STRASSE" is "straße"). Unlike Swift it doesn't treat composed and decomposed accents as equal.
pub(crate) fn same_name(a: &str, b: &str) -> bool {
    let fold = |s: &str| s.to_uppercase().to_lowercase();
    fold(a) == fold(b)
}

/// Applies a preset by name: a `.deepfield` file (`path` is `name` resolved the way the platform
/// resolves paths), else one of the user's `saved` presets, a palette preset, or one of the
/// scene's color presets.
pub fn apply_preset(name: &str, path: &Path, saved: &[UserPreset], c: &mut WallpaperConfig) -> Result<(), String> {
    use crate::presets::FILE_EXTENSION;
    let lower = name.to_lowercase();
    if lower.ends_with(&format!(".{FILE_EXTENSION}")) || lower.ends_with(".json") || path.is_file() {
        let data = std::fs::read(path).map_err(|_| format!("can't read {}", path.display()))?;
        let preset = match serde_json::from_slice::<Value>(&data) {
            Ok(Value::Object(d)) => UserPreset::from_json(&d),
            _ => None,
        };
        *c = preset.ok_or(format!("{} isn't a Deep Field preset", path.display()))?.applied(c);
        return Ok(());
    }
    if let Some(p) = crate::presets::named(saved, name) {
        *c = p.applied(c);
        return Ok(());
    }
    if let Some((_, p)) = crate::palette::PaletteConfig::presets().into_iter().find(|(n, _)| same_name(n, name)) {
        c.palette = p;
        return Ok(());
    }
    if let Some(p) = crate::color_presets::color_presets(c.scene).into_iter().find(|p| same_name(p.name, name)) {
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
    fn a_patch_carries_only_what_changed_and_applies_on_top_of_other_changes() {
        let old = WallpaperConfig::default();
        let mut new = old.clone();
        new.set_scene(SceneKind::Comet);
        new.bloom = 0.7;
        new.palette.core = crate::palette::Rgb { r: 0.25, g: 0.5, b: 1.0 };
        new.phone_framing = Some(crate::config::PhoneFraming { zoom: 1.5, shift: 0.1 });
        let p = patch_between(&old, &new);
        assert!(p.contains_key("scene") && p.contains_key("bloom") && p.contains_key("palette.core") && p.contains_key("phoneFraming"));
        assert!(!p.contains_key("palette") && !p.contains_key("pixelSize"), "{p:?}");
        assert_eq!(apply_patch(&p, &old).unwrap().0, new);
        assert!(patch_between(&new, &new).is_empty());
        // another writer's change to other keys stays
        let mut other = old.clone();
        other.pixel_size = 6;
        other.palette.ring = crate::palette::Rgb { r: 1.0, g: 0.0, b: 0.0 };
        let (merged, warnings) = apply_patch(&p, &other).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!((merged.pixel_size, merged.palette.ring, merged.palette.core), (6, other.palette.ring, new.palette.core));
        assert_eq!((merged.scene, merged.bloom, merged.phone_framing), (SceneKind::Comet, 0.7, new.phone_framing));
        // a stored value cleared comes back as null and clears
        let back = patch_between(&new, &old);
        assert_eq!(back.get("phoneFraming"), Some(&Value::Null));
        assert_eq!(apply_patch(&back, &new).unwrap().0, old);
        // values are checked and clamped as `deepfield set` does
        let mut p = Patch::new();
        p.insert("bloom".into(), serde_json::json!(1e9));
        let (c, w) = apply_patch(&p, &old).unwrap();
        assert!(c.bloom < 1e9 && w.len() == 1, "{w:?}");
        p.insert("scene".into(), serde_json::json!("nowhere"));
        assert!(apply_patch(&p, &old).is_err());
    }

    /// A scene switch replayed on a newer copy parks from that copy's storage: a tilt parked or
    /// shown there since, and another scene's own image settings, stay.
    #[test]
    fn a_scene_switch_keeps_the_receivers_newer_parked_values() {
        assert!(SceneKind::Comet.has_tilt() && SceneKind::BlackHole.has_tilt());
        let mut old = WallpaperConfig::default();
        old.set_scene(SceneKind::Comet);
        old.tilt = 20.0;
        old.set_scene(SceneKind::BlackHole);
        old.tilt = 15.0;
        // the writer switches back to the comet, and changes nothing else
        let mut new = old.clone();
        new.set_scene(SceneKind::Comet);
        let p = patch_between(&old, &new);
        assert_eq!(p.keys().collect::<Vec<_>>(), ["scene"], "{p:?}");
        // meanwhile the receiver parked a newer comet tilt, gave the galaxy image settings of
        // its own, and shows a new black hole tilt
        let mut third = old.clone();
        third.set_scene(SceneKind::Comet);
        third.tilt = 33.0;
        third.set_scene(SceneKind::Galaxy);
        third.set_has_own_image(true);
        third.bloom = 1.3;
        third.set_scene(SceneKind::BlackHole);
        third.tilt = 44.0;
        let (got, _) = apply_patch(&p, &third).unwrap();
        assert_eq!((got.scene, got.tilt), (SceneKind::Comet, 33.0), "the comet's newer parked tilt");
        let mut back = got.clone();
        back.set_scene(SceneKind::BlackHole);
        assert_eq!(back.tilt, 44.0, "the tilt the receiver was showing, parked by its own switch");
        back.set_scene(SceneKind::Galaxy);
        assert_eq!(back.bloom, 1.3, "the galaxy's own image settings");
    }

    /// What one writer changed comes through the patch exactly, for any pair of saveable configs.
    #[test]
    fn seeded_patches_reproduce_the_change() {
        use crate::settings::testing::{config, Seeded};
        let mut r = Seeded(92);
        let (mut tried, mut n) = (0, 0);
        while n < 300 {
            tried += 1;
            let (old, new) = (config(&mut r).sanitized(), config(&mut r).sanitized());
            if !settings::exact_in_json(&old) || !settings::exact_in_json(&new) {
                continue;
            }
            n += 1;
            let p = patch_between(&old, &new);
            let got = apply_patch(&p, &old).unwrap_or_else(|e| panic!("#{tried}: {e}\n{p:?}")).0;
            assert!(got == new, "#{tried}: {:?}", patch_between(&new, &got));
        }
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
        assert!(set(&c, &["bloom= 1"]).is_err());
        assert!(set(&c, &["bloomz=1"]).unwrap_err().contains("did you mean bloom"));
        assert!(set(&c, &["sceneImage={}"]).is_err());
        assert!(set(&c, &[".=1"]).is_err());
        let (_, w) = set(&c, &["bloom=99"]).unwrap();
        assert_eq!(w, ["bloom was changed to 3 (it takes 0 to 3)"]);
        assert_eq!(set(&c, &["bloom=0x1p-2"]).unwrap().0.bloom, 0.25);
    }

    #[test]
    fn numbers_past_the_sliders_are_kept_with_a_warning_up_to_a_margin() {
        let c = WallpaperConfig::default();
        let (n, w) = set(&c, &["diskSize=20", "diskSpeed=2"]).unwrap();
        assert_eq!(n.disk_size, 20.0);
        assert_eq!(w, ["diskSize is 20, outside the Customize window's 8 to 18"]);
        let (n, w) = set(&c, &["diskSize=1e300"]).unwrap();
        assert_eq!(n.disk_size, 28.0);
        assert_eq!(w, ["diskSize was changed to 28 (it takes 4 to 28)"]);
        let (n, w) = set(&c, &["galaxyArms=6", "dysonRings=40"]).unwrap();
        assert_eq!((n.galaxy_arms, n.dyson_rings), (6, 20));
        assert_eq!(w, ["galaxyArms is 6, outside the Customize window's 1 to 4",
                       "dysonRings was changed to 20 (it takes 3 to 20)"]);
        // a scene without a tilt says so rather than warning about the range
        let (_, w) = set(&c, &["scene=liveEarth", "tilt=40"]).unwrap();
        assert_eq!(w, ["Live Earth has no tilt, so it wasn't changed"]);
    }

    #[test]
    fn json_colors_with_whole_numbers_are_kept() {
        let c = WallpaperConfig::default();
        let (n, w) = set(&c, &[r#"palette.core={"r":1,"g":0,"b":0.5}"#]).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(display(value_at(&["palette", "core"], &object(&n)).unwrap()), "#ff0080");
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
        assert!(scene_named("", true, None).unwrap_err().contains("lists them"));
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
        let paths = all_paths();
        for &k in SceneKind::ALL {
            for key in scene_keys(k) {
                assert!(paths.contains(&key), "{k:?}: {key}");
            }
        }
        for key in IMAGE_KEYS {
            assert!(paths.contains(&key.to_string()), "{key}");
        }
    }

    /// Setting through the settings table gives what the JSON way does, config, warnings and
    /// errors alike, for assignments of every kind, good and bad, on many configs.
    #[test]
    fn set_by_field_matches_the_json_way() {
        use crate::settings::testing::{config, Seeded};
        let mut r = Seeded(11);
        let keys: Vec<String> = crate::settings::all().iter().map(|s| s.key.clone())
            .chain(["bloomz", ".bloom", "bloom.", "palette.nope", "sceneTilt.comet", "scene", "tilt", "", "palette.core.r"]
                .map(String::from)).collect();
        let raws = ["0.6", "4", "4.5", "-3", "1e300", "0x10", "99", "abc", "true", "off", "yes", "#ffd27a", "abc", "#12",
                    r#"{"r":1,"g":0,"b":0.5}"#, r#"{"r":1e-300,"g":0,"b":0}"#, r#"{"r":1,"g":0}"#, "plaid", "blueNoise",
                    "yellow", r#"["yellow","redDwarf"]"#, "{}", "null", "comet", "\"barred\"", "9.3e18"];
        let (mut fast, mut errors, mut warned, mut odd) = (0, 0, 0, 0);
        for i in 0..1000 {
            let c = config(&mut r);
            let list: Vec<Assignment> = (0..1 + r.below(3)).map(|_| {
                let key = r.pick(&keys).clone();
                let s = crate::settings::find(&key);
                // mostly a value the setting could take
                let raw = match (r.below(3), s) {
                    (0, _) | (_, None) => r.pick(&raws).to_string(),
                    (_, Some(s)) => match (&s.choices, s.kind) {
                        (Some(choices), _) => r.pick(choices).to_string(),
                        (_, Kind::Number) => describe((r.unit() - 0.2) * 50.0),
                        (_, Kind::Whole) => format!("{}", r.below(30) as i64 - 5),
                        (_, Kind::Bool) => r.pick(&["on", "false"]).to_string(),
                        (_, Kind::Color) => format!("#{:06x}", r.next() & 0xffffff),
                        _ => r.pick(&raws).to_string(),
                    },
                };
                Assignment { key, raw }
            }).collect();
            let want = apply_by(&list, &c, i % 2 == 0, false);
            // then as text, where a NaN kept by both equals itself
            let got = apply_by(&list, &c, i % 2 == 0, true);
            if got != want {
                assert_eq!(format!("{got:?}"), format!("{want:?}"), "{list:?} on {c:?}");
            }
            odd += usize::from(!crate::settings::exact_in_json(&c));
            let base = if list.iter().any(|a| a.key == "scene") { None } else { Some(&c) };
            fast += usize::from(base.is_some_and(|b| {
                let rest: Vec<&Assignment> = list.iter().collect();
                matches!(set_by_field(&rest, b), Ok(Some(_)))
            }));
            match want {
                Err(_) => errors += 1,
                Ok((_, w)) => warned += usize::from(!w.is_empty()),
            }
        }
        // each way and each outcome comes up often
        assert!(fast > 300 && errors > 100 && warned > 100 && odd > 70,
                "{fast} set by field, {errors} errors, {warned} warned, {odd} with a NaN or infinity");
    }

    /// The listings read through the settings table give what reading the config's JSON gives.
    #[test]
    fn listings_match_the_saved_json() {
        use crate::settings::testing::{config, Seeded};
        let mut r = Seeded(3);
        for _ in 0..100 {
            let c = config(&mut r);
            let dict = object(&c);
            let mut paths = Vec::new();
            for (key, value) in &dict {
                match value {
                    _ if INTERNAL_KEYS.contains(&key.as_str()) => {}
                    Value::Object(nested) if !is_color(value) => paths.extend(nested.keys().map(|k| format!("{key}.{k}"))),
                    _ => paths.push(key.clone()),
                }
            }
            paths.sort();
            assert_eq!(all_paths(), paths);
            let keys: Vec<String> = paths.iter().cloned().chain(["", ".bloom", "palette", "sceneTilt", "sharedImage",
                "phoneFraming", "sceneImage.blackHole.bloom", "palette.nope", "nosuch"].map(String::from)).collect();
            let want: Vec<(String, String, String)> = keys.iter().filter_map(|k| {
                let v = value_at(&split(k), &dict)?;
                Some((k.clone(), display(v), kind(k, v)))
            }).collect();
            let got: Vec<(String, String, String)> = rows(&c, &keys).into_iter().map(|r| (r.key, r.value, r.kind)).collect();
            assert_eq!(got, want);
            for k in &keys {
                let path = split(k);
                let want = if path.is_empty() { Some(Value::Object(dict.clone())) } else { value_at(&path, &dict).cloned() };
                assert_eq!(get(&c, std::slice::from_ref(k)).ok().map(|v| v[0].1.clone()), want, "{k}");
            }
        }
        let defaults = object(&WallpaperConfig::default());
        for &k in SceneKind::ALL {
            let mut want: Vec<String> = defaults.keys()
                .filter(|key| crate::customization::owns(k, key) && !INTERNAL_KEYS.contains(&key.as_str())).cloned().collect();
            want.sort();
            want.extend(crate::customization::own_keys(k).2.into_iter().map(|c| format!("palette.{c}")));
            assert_eq!(scene_keys(k), want);
        }
    }

    #[test]
    fn hex_colors_in_every_form() {
        let hex_of = |s: &str| color_from_hex(s).map(|v| hex(&v));
        assert_eq!(hex_of("#abc").as_deref(), Some("#aabbcc"));
        assert_eq!(hex_of("abc").as_deref(), Some("#aabbcc"));
        assert_eq!(hex_of("#FF8A3D").as_deref(), Some("#ff8a3d"));
        assert_eq!(hex_of("#+fffff").as_deref(), Some("#0fffff"));
        assert_eq!(hex_of("#-00000").as_deref(), Some("#000000"));
        for bad in ["#-00001", "#-+0000", "#+-0000", "#--0000", "#ggg", "#12345", "#1234567", "", "#"] {
            assert_eq!(hex_of(bad), None, "{bad}");
        }
    }

    #[test]
    fn suggestions_by_part_then_by_spelling() {
        let paths = all_paths();
        assert_eq!(suggestions("bloomz", &paths), ["bloom"]);
        assert!(suggestions("BLOOM", &paths).contains(&"bloom".to_string()));
        assert!(suggestions("palete.core", &paths).contains(&"palette.core".to_string()));
        assert!(suggestions("xyzzyq", &paths).is_empty());
        assert!(suggestions("", &paths).iter().all(|p| p.chars().count() <= 3));
        assert_eq!(edit_distance("kitten", "sitting"), 3);
        assert_eq!(edit_distance("", "abc"), 3);
        assert_eq!(did_you_mean(&[]), "");
    }

    #[test]
    fn get_takes_paths_the_way_the_mac_did() {
        let c = WallpaperConfig::default();
        let whole = get(&c, &["".into()]).unwrap();
        assert_eq!(whole[0].1, Value::Object(object(&c)));
        assert_eq!(get(&c, &[".bloom".into()]).unwrap()[0].1, get(&c, &["bloom".into()]).unwrap()[0].1);
        assert!(get(&c, &["bloomz".into()]).unwrap_err().contains("did you mean bloom"));
        assert!(set(&c, &["..=1"]).unwrap_err().starts_with("unknown setting"));
        assert!(set(&c, &["bloom.=0.5"]).is_ok());
    }

    #[test]
    fn reset_and_saved_format_values() {
        let c = set(&WallpaperConfig::default(), &["bloom=0.9", "palette.core=#123456"]).unwrap().0;
        let back = reset(&["bloom".into(), "palette.core".into()], &c).unwrap();
        assert_eq!(back, WallpaperConfig::default());
        assert!(reset(&["nosuch".into()], &c).unwrap_err().contains("unknown setting"));
        let values = serde_json::json!({ "bloom": 0.5, "palette.core": { "r": 1, "g": 0, "b": 0 } });
        let (n, w) = apply_values(values.as_object().unwrap(), &WallpaperConfig::default(), false).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(n.bloom, 0.5);
        assert_eq!(display(value_at(&["palette", "core"], &object(&n)).unwrap()), "#ff0000");
    }

    #[test]
    fn presets_by_file_or_name() {
        let dir = std::env::temp_dir().join(format!("deepfield-keys-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Synthwave")).unwrap();
        let mut look = WallpaperConfig::default();
        look.bloom = 0.77;
        let file = UserPreset::new("File", look.clone()).file_data(false);
        std::fs::write(dir.join("look.DEEPFIELD"), &file).unwrap();
        let apply = |name: &str, saved: &[UserPreset]| {
            let mut c = WallpaperConfig::default();
            apply_preset(name, &dir.join(name), saved, &mut c).map(|_| c)
        };
        // a file, whatever the extension's case
        assert_eq!(apply("look.DEEPFIELD", &[]).unwrap().bloom, 0.77);
        assert!(apply("gone.Json", &[]).unwrap_err().starts_with("can't read"));
        // a folder isn't a preset file, so the name goes on to the palettes
        let palette = crate::palette::PaletteConfig::presets().into_iter().find(|(n, _)| *n == "Synthwave").unwrap().1;
        assert_eq!(apply("Synthwave", &[]).unwrap().palette, palette);
        // saved presets come before palettes, by name ignoring case
        let mut mine = UserPreset::new("Straße", look.clone());
        mine.config.bloom = 0.42;
        assert_eq!(apply("STRASSE", &[mine.clone()]).unwrap().bloom, 0.42);
        let synth = UserPreset::new("synthwave", mine.config.clone());
        assert_eq!(apply("Synthwave", &[synth]).unwrap().bloom, 0.42);
        // the space around a typed name doesn't count, as everywhere presets are named
        assert_eq!(apply(" Straße ", &[mine]).unwrap().bloom, 0.42);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn numbers_read_and_print_as_swift_does() {
        for (s, x) in [("0x10", Some(16.0)), ("0x.8", Some(0.5)), ("5.", Some(5.0)), (".5", Some(0.5)), ("+5", Some(5.0)),
                       ("1E3", Some(1000.0)), (" 4", None), ("4 ", None), ("0X1A", None), ("1e", None), ("inf", None),
                       ("nan", None), ("1e400", None), ("0x1.8p", None), ("", None), (".", None), ("1_0", None)] {
            assert_eq!(read_number(s), x, "{s}");
        }
        for (x, s) in [(1.0, "1.0"), (0.1, "0.1"), (1e-5, "1e-05"), (1.5e-7, "1.5e-07"), (1e15, "1000000000000000.0"),
                       (1e16, "1e+16"), (1.2345e16, "1.2345e+16"), (-0.0, "-0.0"), (1e300, "1e+300"), (0.0001, "0.0001")] {
            assert_eq!(describe(x), s);
        }
    }

    #[test]
    fn json_is_laid_out_like_foundations() {
        let v = serde_json::json!({ "b": [1, 2.5], "a": { "x": null }, "e": [], "B": true, "a10": 1, "a9": 1 });
        assert_eq!(json(&v, false), r#"{"a":{"x":null},"a9":1,"a10":1,"b":[1,2.5],"B":true,"e":[]}"#);
        assert_eq!(json(&v, true), "{\n  \"a\" : {\n    \"x\" : null\n  },\n  \"a9\" : 1,\n  \"a10\" : 1,\n  \"b\" : [\n    1,\n    2.5\n  ],\n  \"B\" : true,\n  \"e\" : [\n\n  ]\n}");
    }
}
