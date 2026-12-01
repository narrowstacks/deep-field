//! Every setting by its saved key, in one table built from `config_struct!`'s field list: what
//! kind of value it takes, typed get and set, its range (from the slider table), whether it
//! changes the bake, and which scenes own it. The command line's keys, the per-scene reset and
//! tweens read it, so a setting is reached without writing the whole config out as JSON. Saved
//! files still go through the JSON loader (`WallpaperConfig::decode`).

use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::{whole, ImageSettings, PhoneFraming, SceneKind, StarType, WallpaperConfig, BAKE_KEYS};
use crate::palette::{PaletteConfig, Rgb};
use crate::sliders::Range;

/// What a setting holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Number,
    Whole,
    Bool,
    /// One of a string-backed enum's raw values.
    Choice,
    Color,
    /// Anything else (the palette as a whole, star lists, per-scene storage), as its saved JSON.
    Json,
}

/// A setting's value.
#[derive(Clone, Debug, PartialEq)]
pub enum Typed {
    Number(f64),
    Whole(i64),
    Bool(bool),
    Choice(&'static str),
    Color(Rgb),
    Json(Value),
}

/// A config field's type, as the settings table reaches it. Every field type needs one, so a
/// new type is a compile error until it says what kind of setting it is.
pub trait Field: Sized {
    const KIND: Kind;
    fn typed(&self) -> Typed;
    fn from_typed(v: &Typed) -> Option<Self>;
    /// The value as the config's own Deserialize reads this field from JSON.
    fn read(v: &Value) -> Option<Self>;
    /// The value as the saved JSON holds it, colors as short as they're written.
    fn saved(&self) -> Value;
    /// None for a value the saved JSON leaves out (an Option that's None).
    fn saved_unless_skipped(&self) -> Option<Value> {
        Some(self.saved())
    }
    /// Whether every number in it is finite. JSON has no NaN or infinity, so only then does the
    /// value come back the same from its saved JSON.
    fn finite(&self) -> bool {
        true
    }
    fn choices() -> Option<Vec<&'static str>> {
        None
    }
}

/// Written out and read back, as `keys::object` does for the whole config: `to_value` would
/// widen a color's f32 channels to long f64s (0.824 to 0.8240000009536743).
fn through_text<T: Serialize>(v: &T) -> Value {
    serde_json::to_string(v).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
}

impl Field for f64 {
    const KIND: Kind = Kind::Number;
    fn typed(&self) -> Typed {
        Typed::Number(*self)
    }
    fn from_typed(v: &Typed) -> Option<Self> {
        match v {
            Typed::Number(x) => Some(*x),
            _ => None,
        }
    }
    fn read(v: &Value) -> Option<Self> {
        f64::deserialize(v).ok()
    }
    fn saved(&self) -> Value {
        Value::from(*self)
    }
    fn finite(&self) -> bool {
        self.is_finite()
    }
}

/// Every whole-number field is read with `config::whole`, as Swift's JSONDecoder reads an Int
/// (`settings` tests that each one is).
impl Field for i64 {
    const KIND: Kind = Kind::Whole;
    fn typed(&self) -> Typed {
        Typed::Whole(*self)
    }
    fn from_typed(v: &Typed) -> Option<Self> {
        match v {
            Typed::Whole(x) => Some(*x),
            _ => None,
        }
    }
    fn read(v: &Value) -> Option<Self> {
        whole(v).ok()
    }
    fn saved(&self) -> Value {
        Value::from(*self)
    }
}

impl Field for bool {
    const KIND: Kind = Kind::Bool;
    fn typed(&self) -> Typed {
        Typed::Bool(*self)
    }
    fn from_typed(v: &Typed) -> Option<Self> {
        match v {
            Typed::Bool(x) => Some(*x),
            _ => None,
        }
    }
    fn read(v: &Value) -> Option<Self> {
        bool::deserialize(v).ok()
    }
    fn saved(&self) -> Value {
        Value::Bool(*self)
    }
}

fn rgb_finite(c: &Rgb) -> bool {
    c.r.is_finite() && c.g.is_finite() && c.b.is_finite()
}

impl Field for Rgb {
    const KIND: Kind = Kind::Color;
    fn typed(&self) -> Typed {
        Typed::Color(*self)
    }
    fn from_typed(v: &Typed) -> Option<Self> {
        match v {
            Typed::Color(x) => Some(*x),
            _ => None,
        }
    }
    fn read(v: &Value) -> Option<Self> {
        Rgb::deserialize(v).ok()
    }
    fn saved(&self) -> Value {
        through_text(self)
    }
    fn finite(&self) -> bool {
        rgb_finite(self)
    }
}

/// Every f64 in a scene's image settings (a test checks none is missing).
fn image_floats(s: &mut ImageSettings) -> [&mut f64; 9] {
    [&mut s.saturation, &mut s.brightness, &mut s.contrast, &mut s.black_point, &mut s.highlights, &mut s.vignette,
     &mut s.bloom, &mut s.bloom_radius, &mut s.bloom_threshold]
}

/// Every f64 in the phone framing (a test checks none is missing).
fn framing_floats(f: &mut PhoneFraming) -> [&mut f64; 2] {
    [&mut f.zoom, &mut f.shift]
}

fn image_finite(s: &ImageSettings) -> bool {
    let mut s = *s;
    image_floats(&mut s).iter().all(|x| x.is_finite())
}

fn framing_finite(f: &PhoneFraming) -> bool {
    let mut f = *f;
    framing_floats(&mut f).iter().all(|x| x.is_finite())
}

/// Field types held as their saved JSON, with what makes each finite.
macro_rules! json_fields {
    ($($ty:ty, skip: $skip:expr, finite: $finite:expr;)*) => {$(
        impl Field for $ty {
            const KIND: Kind = Kind::Json;
            fn typed(&self) -> Typed {
                Typed::Json(self.saved())
            }
            fn from_typed(v: &Typed) -> Option<Self> {
                match v {
                    Typed::Json(j) => Self::read(j),
                    _ => None,
                }
            }
            fn read(v: &Value) -> Option<Self> {
                <$ty>::deserialize(v).ok()
            }
            fn saved(&self) -> Value {
                through_text(self)
            }
            fn saved_unless_skipped(&self) -> Option<Value> {
                let skip: fn(&$ty) -> bool = $skip;
                (!skip(self)).then(|| self.saved())
            }
            fn finite(&self) -> bool {
                let finite: fn(&$ty) -> bool = $finite;
                finite(self)
            }
        }
    )*};
}

json_fields! {
    PaletteConfig, skip: |_| false, finite: |p| PALETTE_COLORS.iter().all(|k| palette_color(p, k).is_some_and(|c| rgb_finite(&c)));
    Vec<StarType>, skip: |_| false, finite: |_| true;
    BTreeMap<String, ImageSettings>, skip: |_| false, finite: |m| m.values().all(image_finite);
    Option<ImageSettings>, skip: Option::is_none, finite: |s| s.as_ref().is_none_or(image_finite);
    BTreeMap<String, f64>, skip: |_| false, finite: |m| m.values().all(|x| x.is_finite());
    Option<PhoneFraming>, skip: Option::is_none, finite: |f| f.as_ref().is_none_or(framing_finite);
}

/// The palette's colors, each a setting of its own as `palette.<key>`.
macro_rules! palette_colors {
    ($($key:literal $field:ident),* $(,)?) => {
        /// The palette's color keys, in its declaration order.
        pub const PALETTE_COLORS: &[&str] = &[$($key),*];
        fn palette_color(p: &PaletteConfig, key: &str) -> Option<Rgb> {
            match key {
                $($key => Some(p.$field),)*
                _ => None,
            }
        }
        fn palette_color_mut<'a>(p: &'a mut PaletteConfig, key: &str) -> Option<&'a mut Rgb> {
            match key {
                $($key => Some(&mut p.$field),)*
                _ => None,
            }
        }
    };
}

palette_colors! {
    "receding" receding, "approaching" approaching, "core" core, "ring" ring, "nebulaA" nebula_a, "nebulaB" nebula_b,
    "farA" far_a, "farB" far_b, "starWarm" star_warm, "starCool" star_cool, "galaxy" galaxy, "galaxyCore" galaxy_core,
    "galaxyArms" galaxy_arms, "galaxyNebula" galaxy_nebula, "galaxyDust" galaxy_dust,
}

/// One config field, written by `config_struct!`.
pub struct FieldDef {
    /// The Rust name.
    pub name: &'static str,
    /// The saved key, where it isn't the camelCase name.
    pub rename: Option<&'static str>,
    pub kind: Kind,
    pub choices: fn() -> Option<Vec<&'static str>>,
    pub get: fn(&WallpaperConfig) -> Typed,
    /// False, leaving the config as it was, for a value of another kind or an unknown choice.
    pub set: fn(&mut WallpaperConfig, &Typed) -> bool,
    pub saved: fn(&WallpaperConfig) -> Option<Value>,
    /// From JSON, as the config's Deserialize reads the field; false if it doesn't read.
    pub read: fn(&mut WallpaperConfig, &Value) -> bool,
    pub copy: fn(&mut WallpaperConfig, &WallpaperConfig),
    pub same: fn(&WallpaperConfig, &WallpaperConfig) -> bool,
    pub finite: fn(&WallpaperConfig) -> bool,
}

#[derive(Clone, Copy)]
enum Access {
    Field(&'static FieldDef),
    /// A palette color, by its key in the palette.
    Palette(&'static str),
}

/// One setting: a config field, or a palette color as `palette.<key>`.
pub struct Setting {
    /// The saved key, or the dotted path of a palette color.
    pub key: String,
    pub kind: Kind,
    pub choices: Option<Vec<&'static str>>,
    /// The Customize window's range and what the command line may set (`sliders::limits`).
    pub range: Option<Range>,
    /// Whether a change needs the ray lookups baked again (`config::BAKE_KEYS`).
    pub rebakes: bool,
    /// The scenes whose own settings it's part of, which their Reset puts back
    /// (`customization::owns`; a palette color by `own_keys`).
    pub owners: Vec<SceneKind>,
    /// Per-scene storage the scene switch manages (`keys::INTERNAL_KEYS`), not set by name.
    pub internal: bool,
    /// The palette, whose colors are settings of their own.
    pub has_parts: bool,
    access: Access,
}

impl Setting {
    pub fn get(&self, c: &WallpaperConfig) -> Typed {
        match self.access {
            Access::Field(f) => (f.get)(c),
            Access::Palette(k) => Typed::Color(palette_color(&c.palette, k).unwrap_or_default()),
        }
    }

    /// Sets a value of the setting's own kind, as is: nothing is clamped. False, leaving the
    /// config as it was, for another kind or an unknown choice.
    pub fn set(&self, c: &mut WallpaperConfig, v: &Typed) -> bool {
        match (self.access, v) {
            (Access::Field(f), _) => (f.set)(c, v),
            (Access::Palette(k), Typed::Color(x)) => palette_color_mut(&mut c.palette, k).map(|p| *p = *x).is_some(),
            _ => false,
        }
    }

    /// The value as the saved JSON holds it, or None where it's left out.
    pub fn saved(&self, c: &WallpaperConfig) -> Option<Value> {
        match self.access {
            Access::Field(f) => (f.saved)(c),
            Access::Palette(k) => palette_color(&c.palette, k).map(|x| x.saved()),
        }
    }

    /// Sets the value from JSON, read as the config's Deserialize reads it.
    pub fn read(&self, c: &mut WallpaperConfig, v: &Value) -> bool {
        match self.access {
            Access::Field(f) => (f.read)(c, v),
            Access::Palette(k) => match (Rgb::read(v), palette_color_mut(&mut c.palette, k)) {
                (Some(x), Some(p)) => {
                    *p = x;
                    true
                }
                _ => false,
            },
        }
    }

    /// Takes the value `from` has.
    pub fn copy(&self, c: &mut WallpaperConfig, from: &WallpaperConfig) {
        match self.access {
            Access::Field(f) => (f.copy)(c, from),
            Access::Palette(k) => {
                if let (Some(p), Some(x)) = (palette_color_mut(&mut c.palette, k), palette_color(&from.palette, k)) {
                    *p = x;
                }
            }
        }
    }

    pub fn same(&self, a: &WallpaperConfig, b: &WallpaperConfig) -> bool {
        match self.access {
            Access::Field(f) => (f.same)(a, b),
            Access::Palette(k) => palette_color(&a.palette, k) == palette_color(&b.palette, k),
        }
    }

    pub fn owned_by(&self, kind: SceneKind) -> bool {
        self.owners.contains(&kind)
    }

    /// A palette color, rather than a config field.
    pub fn is_part(&self) -> bool {
        matches!(self.access, Access::Palette(_))
    }
}

struct Table {
    list: Vec<Setting>,
    index: HashMap<String, usize>,
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut list = Vec::new();
        for f in WallpaperConfig::FIELDS {
            let key = f.rename.map_or_else(|| crate::config::camel_case(f.name), str::to_string);
            let has_parts = key == "palette";
            list.push(Setting {
                kind: f.kind,
                choices: (f.choices)(),
                range: crate::sliders::limits(&key),
                rebakes: BAKE_KEYS.contains(&key.as_str()),
                owners: SceneKind::ALL.iter().copied().filter(|&k| crate::customization::owns(k, &key)).collect(),
                internal: crate::keys::INTERNAL_KEYS.contains(&key.as_str()),
                has_parts,
                access: Access::Field(f),
                key,
            });
            if has_parts {
                for &color in PALETTE_COLORS {
                    list.push(Setting {
                        key: format!("palette.{color}"),
                        kind: Kind::Color,
                        choices: None,
                        range: None,
                        rebakes: false,
                        owners: SceneKind::ALL.iter().copied().filter(|&k| crate::customization::own_keys(k).2.contains(&color)).collect(),
                        internal: false,
                        has_parts: false,
                        access: Access::Palette(color),
                    });
                }
            }
        }
        let index = list.iter().enumerate().map(|(i, s)| (s.key.clone(), i)).collect();
        Table { list, index }
    })
}

/// Every setting: the config's fields in declaration order, the palette followed by its colors.
pub fn all() -> &'static [Setting] {
    &table().list
}

/// The setting saved as `key` (`palette.core` for a palette color).
pub fn find(key: &str) -> Option<&'static Setting> {
    let t = table();
    t.index.get(key).map(|&i| &t.list[i])
}

/// The setting at a key path split at its dots: one part, or `palette` and a color.
pub fn find_path(path: &[&str]) -> Option<&'static Setting> {
    match path {
        [key] => find(key),
        ["palette", color] => find(&format!("palette.{color}")),
        _ => None,
    }
}

/// The default config, made once.
pub fn defaults() -> &'static WallpaperConfig {
    static D: OnceLock<WallpaperConfig> = OnceLock::new();
    D.get_or_init(WallpaperConfig::default)
}

/// Whether `c` comes back from its saved JSON exactly: every number in it is finite. A config
/// built in memory can hold NaN or infinity, which JSON writes as null.
pub fn exact_in_json(c: &WallpaperConfig) -> bool {
    WallpaperConfig::FIELDS.iter().all(|f| (f.finite)(c))
}

/// Seeded configs for checking the table's ways against the JSON ones.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// A small seeded generator (SplitMix64).
    pub struct Seeded(pub u64);

    impl Seeded {
        pub fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        }
        pub fn below(&mut self, n: usize) -> usize {
            (self.next() % n.max(1) as u64) as usize
        }
        pub fn unit(&mut self) -> f64 {
            (self.next() >> 11) as f64 / (1u64 << 53) as f64
        }
        pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
            &items[self.below(items.len())]
        }
    }

    /// A config with a few settings changed, in or past their ranges, some scenes' tilts parked
    /// and image settings of their own.
    pub fn config(r: &mut Seeded) -> WallpaperConfig {
        let mut c = WallpaperConfig::default();
        for _ in 0..r.below(4) {
            c.set_scene(*r.pick(SceneKind::ALL));
            c.tilt = 1.0 + r.unit() * 30.0;
            if r.below(3) == 0 {
                c.set_has_own_image(true);
                c.bloom = r.unit() * 2.0;
            }
        }
        let plain: Vec<&Setting> = all().iter().filter(|s| !s.internal && s.kind != Kind::Json).collect();
        for _ in 0..r.below(6) {
            let s = *r.pick(&plain);
            let v = match s.get(&c) {
                Typed::Number(x) => Typed::Number(match r.below(3) {
                    0 => x,
                    1 => s.range.map_or(x * 2.0, |g| g.ui.0 + (g.ui.1 - g.ui.0) * r.unit()),
                    _ => (r.unit() - 0.3) * 200.0,
                }),
                Typed::Whole(_) => Typed::Whole(r.below(12) as i64 - 2),
                Typed::Bool(b) => Typed::Bool(!b),
                Typed::Choice(_) => Typed::Choice(*r.pick::<&str>(s.choices.as_ref().unwrap())),
                Typed::Color(_) => Typed::Color(Rgb { r: r.unit() as f32, g: r.unit() as f32, b: (r.below(1000) as f32) / 1000.0 }),
                Typed::Json(_) => continue,
            };
            s.set(&mut c, &v);
        }
        let mut c = if r.below(2) == 0 { c.sanitized() } else { c };
        // now and then a NaN or infinity, which only a config built in memory can hold and the
        // JSON ways read back as something else
        if r.below(6) == 0 {
            let odd = *r.pick(&[f64::NAN, f64::INFINITY, f64::NEG_INFINITY]);
            match r.below(5) {
                0 => {
                    let numbers: Vec<&&Setting> = plain.iter().filter(|s| s.kind == Kind::Number).collect();
                    r.pick(&numbers).set(&mut c, &Typed::Number(odd));
                }
                1 => {
                    let key = *r.pick(PALETTE_COLORS);
                    if let Some(p) = palette_color_mut(&mut c.palette, key) {
                        p.g = odd as f32;
                    }
                }
                2 => {
                    let mut img = c.image();
                    let n = r.below(9);
                    *image_floats(&mut img)[n] = odd;
                    c.scene_image.insert(r.pick(SceneKind::ALL).raw().to_string(), img);
                }
                3 => {
                    c.scene_tilt.insert(r.pick(SceneKind::ALL).raw().to_string(), odd);
                }
                _ => {
                    let mut f = PhoneFraming::default();
                    *framing_floats(&mut f)[r.below(2)] = odd;
                    c.phone_framing = Some(f);
                }
            }
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::{object, value_at};
    use serde_json::Map;

    /// Every setting on a config that holds something in each of its optional fields.
    fn full() -> WallpaperConfig {
        let mut c = WallpaperConfig::default();
        c.set_scene(SceneKind::Comet);
        c.tilt = 20.0;
        c.set_scene(SceneKind::BlackHole);
        c.set_has_own_image(true);
        c.phone_framing = Some(PhoneFraming { zoom: 1.2, shift: 0.1 });
        c
    }

    #[test]
    fn the_table_has_every_saved_key_once() {
        let c = full();
        let Value::Object(saved) = serde_json::to_value(&c).unwrap() else { panic!() };
        let fields: Vec<&str> = all().iter().filter(|s| !s.is_part()).map(|s| s.key.as_str()).collect();
        let mut sorted = fields.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), fields.len(), "a key twice");
        assert_eq!(sorted, saved.keys().map(String::as_str).collect::<Vec<_>>());
        let Value::Object(palette) = &saved["palette"] else { panic!() };
        let mut colors = PALETTE_COLORS.to_vec();
        colors.sort();
        assert_eq!(colors, palette.keys().map(String::as_str).collect::<Vec<_>>());
    }

    #[test]
    fn each_value_is_the_saved_one() {
        let c = full();
        let dict = object(&c);
        for s in all() {
            let path: Vec<&str> = s.key.split('.').collect();
            assert_eq!(s.saved(&c), value_at(&path, &dict).cloned(), "{}", s.key);
        }
        // left out where the saved JSON leaves it out
        let d = WallpaperConfig::default();
        assert_eq!(find("phoneFraming").unwrap().saved(&d), None);
        assert_eq!(find("sharedImage").unwrap().saved(&d), None);
        assert_eq!(find("nebulaOIII").unwrap().kind, Kind::Color);
    }

    #[test]
    fn get_set_and_read_round_trip() {
        let from = full();
        for s in all() {
            let mut c = WallpaperConfig::default();
            assert!(s.set(&mut c, &s.get(&from)), "{}", s.key);
            assert!(s.same(&c, &from), "{}", s.key);
            let mut c = WallpaperConfig::default();
            if let Some(v) = s.saved(&from) {
                assert!(s.read(&mut c, &v), "{}", s.key);
                assert!(s.same(&c, &from), "{}", s.key);
            }
            let mut c = WallpaperConfig::default();
            s.copy(&mut c, &from);
            assert!(s.same(&c, &from), "{}", s.key);
            // a value of another kind is refused
            let other = if s.kind == Kind::Bool { Typed::Number(1.0) } else { Typed::Bool(true) };
            assert!(!s.set(&mut c, &other), "{}", s.key);
        }
        let mut c = WallpaperConfig::default();
        assert!(!find("dither").unwrap().set(&mut c, &Typed::Choice("plaid")));
        assert!(find("bloom").unwrap().set(&mut c, &Typed::Number(0.7)) && c.bloom == 0.7);
        assert!(find("palette.core").unwrap().set(&mut c, &Typed::Color(Rgb { r: 1.0, g: 0.0, b: 0.0 })));
        assert_eq!(c.palette.core, Rgb { r: 1.0, g: 0.0, b: 0.0 });
    }

    /// The finiteness checks of the image settings and the phone framing reach every f64 they
    /// hold, and each one they reach doesn't survive JSON as a NaN, so a new field can't slip by.
    #[test]
    fn the_finite_checks_cover_every_float() {
        fn check<T: Serialize + serde::de::DeserializeOwned + Copy + PartialEq + std::fmt::Debug, const N: usize>(
            sample: T, floats: fn(&mut T) -> [&mut f64; N], finite: fn(&T) -> bool) {
            // every f64 the JSON holds, each given its own value, comes back through the accessor
            let Value::Object(mut m) = serde_json::to_value(sample).unwrap() else { panic!() };
            let mut want = Vec::new();
            for (i, v) in m.values_mut().filter(|v| v.is_f64()).enumerate() {
                *v = serde_json::json!(0.5 + i as f64);
                want.push(0.5 + i as f64);
            }
            let mut t: T = serde_json::from_value(Value::Object(m)).unwrap();
            let mut got: Vec<f64> = floats(&mut t).iter().map(|x| **x).collect();
            got.sort_by(f64::total_cmp);
            assert_eq!(got, want, "{sample:?}");
            // and each one, made a NaN, is caught and doesn't come back from JSON
            for i in 0..N {
                let mut t = sample;
                *floats(&mut t)[i] = f64::NAN;
                assert!(!finite(&t) && finite(&sample), "{i}");
                let back: Option<T> = serde_json::from_str(&serde_json::to_string(&t).unwrap()).ok();
                assert!(back.is_none_or(|b| format!("{b:?}") != format!("{t:?}")), "{i}");
            }
        }
        check(ImageSettings::default(), image_floats, image_finite);
        check(PhoneFraming { zoom: 1.2, shift: 0.1 }, framing_floats, framing_finite);
    }

    #[test]
    fn whole_numbers_read_as_swift_reads_an_int() {
        // the table reads with `whole`, so each field must be declared with it too
        for s in all().iter().filter(|s| s.kind == Kind::Whole) {
            let mut m = Map::new();
            m.insert(s.key.clone(), serde_json::json!(4.0));
            let c: WallpaperConfig = serde_json::from_value(Value::Object(m)).unwrap_or_else(|e| panic!("{}: {e}", s.key));
            assert_eq!(s.get(&c), Typed::Whole(4), "{}", s.key);
        }
    }

    #[test]
    fn ranges_owners_and_choices() {
        let bloom = find("bloom").unwrap();
        assert_eq!(bloom.range.unwrap().allowed, crate::config::BLOOM_RANGE);
        assert_eq!(find("galaxyArms").unwrap().range.unwrap().allowed, (1.0, 7.0));
        assert!(bloom.owners.is_empty() && !bloom.rebakes);
        assert_eq!(find("gasWind").unwrap().owners, [SceneKind::GasGiant]);
        assert!(find("photonRing").unwrap().owned_by(SceneKind::Wormhole));
        assert!(find("palette.ring").unwrap().owned_by(SceneKind::Wormhole));
        assert!(find("diskSize").unwrap().rebakes);
        assert!(find("sceneTilt").unwrap().internal);
        assert!(find("dither").unwrap().choices.as_ref().unwrap().contains(&"blueNoise"));
        assert!(find_path(&["palette", "core"]).is_some() && find_path(&["sceneTilt", "comet"]).is_none());
        assert!(exact_in_json(&full()));
        let mut c = full();
        c.palette.core.g = f32::NAN;
        assert!(!exact_in_json(&c));
    }

    /// `BAKE_KEYS` is what `bake_key` reads: changing a setting outside it never changes the bake
    /// key, in any scene, and each one in it does in some scene.
    #[test]
    fn bake_keys_are_what_the_bake_reads() {
        let changed = |s: &Setting, c: &WallpaperConfig| -> Option<WallpaperConfig> {
            let mut n = c.clone();
            let v = match s.get(c) {
                Typed::Number(x) => Typed::Number(x + 1.0),
                Typed::Whole(x) => Typed::Whole(x + 1),
                Typed::Bool(b) => Typed::Bool(!b),
                Typed::Choice(raw) => {
                    let all = s.choices.as_ref().unwrap();
                    Typed::Choice(all[(all.iter().position(|r| *r == raw).unwrap() + 1) % all.len()])
                }
                Typed::Color(x) => Typed::Color(Rgb { r: 1.0 - x.r, g: x.g, b: x.b }),
                Typed::Json(_) if s.key == "phoneFraming" => {
                    n.phone_framing = Some(PhoneFraming { zoom: 1.5, shift: 0.1 });
                    return Some(n);
                }
                Typed::Json(_) => return None,
            };
            assert!(s.set(&mut n, &v), "{}", s.key);
            Some(n)
        };
        let mut moved = std::collections::BTreeSet::new();
        for &scene in SceneKind::ALL {
            let mut c = WallpaperConfig::default();
            c.set_scene(scene);
            for s in all() {
                let Some(n) = changed(s, &c) else { continue };
                if n.bake_key() != c.bake_key() {
                    assert!(s.rebakes, "{} changes the bake in {scene:?}", s.key);
                    moved.insert(s.key.as_str());
                }
            }
        }
        for key in BAKE_KEYS {
            assert!(moved.contains(key), "{key} never changes the bake");
        }
    }
}
