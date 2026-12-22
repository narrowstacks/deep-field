//! The words and named choices the settings windows show, written once for both apps: option
//! titles, scene blurbs and notes, the black hole merger's detections, which controls a config
//! shows, the schedule's interval and length names, and (from their own modules) the eclipse air
//! presets, welcome tweaks, transition styles and sliders. Each app lays them out in its own
//! views; the Mac reads `json()` once through the C interface. The words themselves are in
//! `crates/core/locales/` (see `text`); this module says which one each choice shows.

use serde_json::{json, Map, Value};

use crate::config::*;
use crate::scenes::eclipse::EclipseAirPreset;
use crate::schedule::Mode;
use crate::sliders;
use crate::transition::TransitionStyle;
use crate::tweaks;
use crate::text::text;
use crate::tr;

/// A control's message id, `control-<key>` in `locales/en/controls.ftl`, from its saved key or
/// its Rust field path (`dark_matter`, `palette.receding.`): each part camelCased, joined by dashes.
fn control_id(field: &str) -> String {
    let parts: Vec<String> = field.split('.').filter(|p| !p.is_empty()).map(|p| saved_key(&camel_case(p))).collect();
    format!("control-{}", parts.join("-"))
}

/// The saved key a camelCased field name stands for: the same, but for the few keys whose case
/// differs from their field's (`nebula_oiii` is saved as `nebulaOIII`).
fn saved_key(camel: &str) -> String {
    static KEYS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    let keys = KEYS.get_or_init(|| {
        let saved = serde_json::to_value(WallpaperConfig::default()).unwrap_or_default();
        saved.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default()
    });
    keys.iter().find(|k| k.eq_ignore_ascii_case(camel)).cloned().unwrap_or_else(|| camel.to_string())
}

/// The label of the switch, menu or color that sets `field` (a saved key or Rust field path).
pub fn control_title(field: &str) -> &'static str {
    text(&control_id(field))
}

/// The control's attribute `attribute` (its `help`, or the label a scene gives it instead), if
/// it has one.
pub fn control_attr(field: &str, attribute: &str) -> Option<&'static str> {
    crate::text::optional(&format!("{}.{attribute}", control_id(field)))
}

/// Every control's words by saved key (`palette.<name>` for a palette color): its title and each
/// attribute, for the Mac.
fn controls_json() -> Value {
    let saved = serde_json::to_value(WallpaperConfig::default()).unwrap_or_default();
    let mut keys: Vec<String> = saved.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
    if let Some(palette) = saved["palette"].as_object() {
        keys.extend(palette.keys().map(|k| format!("palette.{k}")));
    }
    let mut out = Map::new();
    for key in keys {
        let id = control_id(&key);
        if !crate::text::has(&id) {
            continue;
        }
        let mut words = Map::new();
        words.insert("title".into(), json!(text(&id)));
        for a in crate::text::attributes(&id) {
            words.insert(a.clone(), json!(text(&format!("{id}.{a}"))));
        }
        out.insert(key, Value::Object(words));
    }
    Value::Object(out)
}

/// An option's title, `option-<setting>-<saved value>` in `locales/en/options.ftl`.
pub(crate) fn option_title(setting: &str, raw: &str) -> &'static str {
    text(&format!("option-{setting}-{raw}"))
}

impl StarType {
    pub fn title(self) -> &'static str {
        option_title("starType", self.raw())
    }
}

impl Frequency {
    pub fn title(self) -> &'static str {
        option_title("frequency", self.raw())
    }
}

impl GalaxyType {
    pub fn title(self) -> &'static str {
        option_title("galaxyType", self.raw())
    }
}

impl NebulaType {
    pub fn title(self) -> &'static str {
        option_title("nebulaType", self.raw())
    }
}

impl RingStyle {
    pub fn title(self) -> &'static str {
        option_title("ringStyle", self.raw())
    }
}

impl ProtoDiskLook {
    pub fn title(self) -> &'static str {
        option_title("protoDiskLook", self.raw())
    }
}

impl EclipseMotion {
    pub fn title(self) -> &'static str {
        option_title("eclipseMotion", self.raw())
    }
}

impl EclipseWorld {
    pub fn title(self) -> &'static str {
        option_title("eclipseWorld", self.raw())
    }
}

impl EclipseSkyBody {
    pub fn title(self) -> &'static str {
        option_title("eclipseSkyBody", self.raw())
    }
}

impl BlackHoleMergerModel {
    pub fn title(self) -> &'static str {
        option_title("blackHoleMergerModel", self.raw())
    }
}

impl TdeDiskColors {
    pub fn title(self) -> &'static str {
        option_title("tdeDiskColors", self.raw())
    }
}

impl PulsarBeams {
    pub fn title(self) -> &'static str {
        option_title("pulsarBeams", self.raw())
    }
}

impl PulsarFieldStyle {
    pub fn title(self) -> &'static str {
        option_title("pulsarFieldStyle", self.raw())
    }
}

impl SceneKind {
    /// One line under the scene's name.
    pub fn blurb(self) -> &'static str {
        text(&format!("scene-{}.blurb", self.raw()))
    }

    /// The longer story behind a scene, shown as the tooltip on its name.
    pub fn details(self) -> Option<&'static str> {
        crate::text::optional(&format!("scene-{}.details", self.raw()))
    }
}

/// A binary black hole merger heard by LIGO, Virgo and KAGRA, as published (median values,
/// rounded). Applying one sets the black hole merger's mass ratio, remnant spin, precession,
/// viewing angle and size class.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Detection {
    pub name: &'static str,
    /// solar masses
    pub m1: f64,
    pub m2: f64,
    pub remnant: f64,
    /// the remnant's dimensionless spin
    pub spin: f64,
    /// 0 for spins along the orbit's axis, 1 for strongly tilted ones
    pub precession: f64,
    /// angle between the orbit's axis and our line of sight, degrees
    pub view: f64,
    pub model: BlackHoleMergerModel,
    pub eccentric: bool,
}

impl Detection {
    /// What made the detection notable.
    pub fn note(&self) -> &'static str {
        text(&format!("detection-{}", self.name))
    }

    pub const ALL: [Detection; 7] = {
        use BlackHoleMergerModel::*;
        [
            Detection { name: "GW150914", m1: 36.0, m2: 31.0, remnant: 63.0, spin: 0.69, precession: 0.15, view: 30.0, model: Stellar, eccentric: false },
            Detection { name: "GW170814", m1: 31.0, m2: 25.0, remnant: 53.0, spin: 0.72, precession: 0.2, view: 50.0, model: Stellar, eccentric: false },
            Detection { name: "GW190412", m1: 30.0, m2: 8.0, remnant: 37.0, spin: 0.67, precession: 0.3, view: 45.0, model: Stellar, eccentric: false },
            Detection { name: "GW190521", m1: 85.0, m2: 66.0, remnant: 142.0, spin: 0.72, precession: 0.7, view: 50.0, model: AgnDisk, eccentric: true },
            Detection { name: "GW190814", m1: 23.0, m2: 2.6, remnant: 26.0, spin: 0.28, precession: 0.05, view: 45.0, model: Stellar, eccentric: false },
            Detection { name: "GW231123", m1: 137.0, m2: 103.0, remnant: 225.0, spin: 0.85, precession: 0.8, view: 40.0, model: Intermediate, eccentric: false },
            Detection { name: "GW250114", m1: 34.0, m2: 32.0, remnant: 63.0, spin: 0.68, precession: 0.1, view: 30.0, model: Stellar, eccentric: false },
        ]
    };

    /// The detection the config shows, if it shows one.
    pub fn current(c: &WallpaperConfig) -> Option<&'static Detection> {
        Self::ALL.iter().find(|d| d.matches(c))
    }

    pub fn ratio(&self) -> f64 {
        ((self.m2 / self.m1) * 100.0).round() / 100.0
    }

    pub fn matches(&self, c: &WallpaperConfig) -> bool {
        c.bbh_mass_ratio == self.ratio() && c.bbh_spin == self.spin && c.bbh_precession == self.precession
            && c.bbh_view == self.view && c.bbh_model == self.model && c.bbh_eccentric == self.eccentric
    }

    pub fn apply(&self, c: &mut WallpaperConfig) {
        c.bbh_mass_ratio = self.ratio();
        c.bbh_spin = self.spin;
        c.bbh_precession = self.precession;
        c.bbh_view = self.view;
        c.bbh_model = self.model;
        c.bbh_eccentric = self.eccentric;
    }
}

impl EclipseAirPreset {
    /// The air preset the config shows, if it shows one.
    pub fn current(c: &WallpaperConfig) -> Option<&'static EclipseAirPreset> {
        Self::ALL.iter().find(|p| p.matches(c))
    }
}

/// A short note under the scene's own controls, where one helps.
pub fn scene_note(c: &WallpaperConfig) -> Option<String> {
    use SceneKind::*;
    let mass = |m: f64| if m < 10.0 { format!("{m:.1}") } else { format!("{m:.0}") };
    match c.scene {
        Binary | Trinary | StellarSurface | DysonSwarm => Some(text("scene-note-star-colors").into()),
        Pulsar => Some(text("scene-note-pulsar").into()),
        BlackHoleMerger => Some(match Detection::current(c) {
            Some(d) => tr!("scene-note-merger-detection", name = d.name, m1 = &mass(d.m1), m2 = &mass(d.m2),
                           remnant = &mass(d.remnant), note = d.note()),
            None => text("scene-note-merger-custom").into(),
        }),
        Galaxy => Some(text(if c.dark_matter { "scene-note-galaxy-dark-matter" } else { "scene-note-galaxy-no-dark-matter" }).into()),
        _ => None,
    }
}

// MARK: which controls show

/// Whether the Scene section shows the control for saved key `key` (or a palette color's
/// `palette.<name>`, or the eclipse's `eclipseAir` composition menu) with `c`: the choices that
/// only mean something while another is on. A slider's own rule is its `SliderSpec::shows`; any
/// other control always shows.
pub fn control_shows(c: &WallpaperConfig, key: &str) -> bool {
    match key {
        "pulsarBeamColor" => c.pulsar_beams != PulsarBeams::NoBeams,
        "pulsarFieldStyle" | "pulsarFieldColor" => c.pulsar_field_lines,
        "pulsarRingColor" => c.pulsar_ring,
        "pulsarNebulaColor" => c.pulsar_nebula,
        "earthPlanetLabels" => c.earth_planets,
        "earthFrozenTime" => c.earth_freeze_time,
        "galaxyArms" => matches!(c.galaxy_type, GalaxyType::Spiral | GalaxyType::Barred),
        "ringedSpokes" => !matches!(c.ringed_ring_style, RingStyle::NoRings | RingStyle::Narrow),
        "ringedRingColor" => c.ringed_ring_style != RingStyle::NoRings,
        "eclipseWorld" | "eclipseGroundColor" => c.eclipse_landscape,
        "eclipseAir" | "eclipseAirColor" => c.eclipse_atmosphere,
        "eclipsePlanetColor" => c.eclipse_sky_body != EclipseSkyBody::NoBody,
        "tdeJetColor" => c.tde_jets,
        // the disk's colors come from the palette in the tidal disruption only when picked so
        "palette.receding" | "palette.approaching" | "palette.core" => {
            c.scene != SceneKind::TidalDisruption || c.tde_disk_colors == TdeDiskColors::Palette
        }
        "protoJetColor" => c.proto_jets,
        "bbhHot" | "bbhCool" => c.bbh_model != BlackHoleMergerModel::Stellar,
        "planetaryHaloColor" => c.planetary_halo,
        _ => true,
    }
}

/// False when the scene has no colors of its own to show, so the Colors group can be left out.
pub fn has_colors(c: &WallpaperConfig) -> bool {
    use SceneKind::*;
    match c.scene {
        Binary | Trinary | StellarSurface | LiveEarth | EarthFromMoon | LiveMoon => false,
        Pulsar => ["pulsarBeamColor", "pulsarFieldColor", "pulsarRingColor", "pulsarNebulaColor"].iter().any(|k| control_shows(c, k)),
        _ => true,
    }
}

/// The scene's colors come from the shared palette, so the palette presets apply to it.
pub fn uses_palette(c: &WallpaperConfig) -> bool {
    match c.scene {
        SceneKind::BlackHole | SceneKind::Wormhole => true,
        SceneKind::TidalDisruption => c.tde_disk_colors == TdeDiskColors::Palette,
        _ => false,
    }
}

// MARK: the Schedule section

/// A rotation's interval as its menu names it: "Hour", "Day", "2 hours", "45 min".
pub fn interval_title(minutes: f64) -> String {
    match minutes {
        60.0 => text("interval-hour").into(),
        1440.0 => text("interval-day").into(),
        m if m >= 120.0 && m % 60.0 == 0.0 => tr!("interval-hours", count = m / 60.0),
        m => tr!("interval-minutes", count = m),
    }
}

/// How long a switch takes, as its menu names it: "Instant", "2 s".
pub fn length_title(seconds: f64) -> String {
    if seconds == 0.0 { text("length-instant").into() } else { tr!("length-seconds", count = seconds) }
}

/// Live Earth's Time footer: whether the moment is live or frozen, day or night at the place,
/// and the Moon's phase, for the moment it shows at `now` (Unix seconds; LiveEarthSections.swift's
/// `skyNote`). For Earth from the Moon: day or night on the mountain, and Earth's phase. For Live
/// Moon: how much of the Moon is lit, and whether that part grows or shrinks.
pub fn live_earth_sky_note(c: &WallpaperConfig, now: f64) -> String {
    use crate::astronomy;
    let date = crate::scenes::live_earth::date(c, 0.0, now, 0.0);
    let when = text(if c.earth_freeze_time { "sky-note-frozen" } else { "sky-note-live" });
    if c.scene == SceneKind::EarthFromMoon {
        use crate::scenes::earth_from_moon as m;
        let place = text(if m::sun_up(date) { "sky-note-moon-day" } else { "sky-note-moon-night" });
        let earth = (m::earth_lit(date) * 100.0).round() as i64;
        return tr!("sky-note-moon", when = when, place = place, earth = earth);
    }
    if c.scene == SceneKind::LiveMoon {
        let lit = (astronomy::moon_phase(date) * 100.0).round() as i64;
        let trend = text(if crate::scenes::live_moon::waxing(date) { "sky-note-waxing" } else { "sky-note-waning" });
        return tr!("sky-note-live-moon", when = when, lit = lit, trend = trend);
    }
    let home = astronomy::point(c.home_latitude, c.home_longitude);
    let up = home.dot(astronomy::sun(date)).clamp(-1.0, 1.0).asin().to_degrees();
    let place = if up > 0.0 {
        tr!("sky-note-sun-up", degrees = up.round() as i64)
    } else if up > -18.0 {
        text("sky-note-twilight").to_string()
    } else {
        text("sky-note-night").to_string()
    };
    let moon = (astronomy::moon_phase(date) * 100.0).round() as i64;
    tr!("sky-note", when = when, place = &place, moon = moon)
}

/// Each case's title by its saved raw value.
fn titles<T: Copy + 'static>(all: &[T], raw: fn(T) -> &'static str, title: fn(T) -> &'static str) -> Value {
    Value::Object(all.iter().map(|&t| (raw(t).to_string(), json!(title(t)))).collect())
}

/// The whole catalog, for the Mac. Option titles are keyed by enum and raw value; the lists keep
/// their order, which is the order the menus show.
pub fn json() -> Value {
    let mut options = Map::new();
    options.insert("sceneKind".into(), titles(SceneKind::ALL, SceneKind::raw, SceneKind::title));
    options.insert("starType".into(), titles(StarType::ALL, StarType::raw, StarType::title));
    options.insert("frequency".into(), titles(Frequency::ALL, Frequency::raw, Frequency::title));
    options.insert("galaxyType".into(), titles(GalaxyType::ALL, GalaxyType::raw, GalaxyType::title));
    options.insert("nebulaType".into(), titles(NebulaType::ALL, NebulaType::raw, NebulaType::title));
    options.insert("ringStyle".into(), titles(RingStyle::ALL, RingStyle::raw, RingStyle::title));
    options.insert("ditherPattern".into(), titles(DitherPattern::ALL, DitherPattern::raw, DitherPattern::title));
    options.insert("protoDiskLook".into(), titles(ProtoDiskLook::ALL, ProtoDiskLook::raw, ProtoDiskLook::title));
    options.insert("eclipseMotion".into(), titles(EclipseMotion::ALL, EclipseMotion::raw, EclipseMotion::title));
    options.insert("eclipseWorld".into(), titles(EclipseWorld::ALL, EclipseWorld::raw, EclipseWorld::title));
    options.insert("eclipseSkyBody".into(), titles(EclipseSkyBody::ALL, EclipseSkyBody::raw, EclipseSkyBody::title));
    options.insert("blackHoleMergerModel".into(),
                   titles(BlackHoleMergerModel::ALL, BlackHoleMergerModel::raw, BlackHoleMergerModel::title));
    options.insert("tdeDiskColors".into(), titles(TdeDiskColors::ALL, TdeDiskColors::raw, TdeDiskColors::title));
    options.insert("pulsarBeams".into(), titles(PulsarBeams::ALL, PulsarBeams::raw, PulsarBeams::title));
    options.insert("pulsarFieldStyle".into(), titles(PulsarFieldStyle::ALL, PulsarFieldStyle::raw, PulsarFieldStyle::title));
    options.insert("reduceMotion".into(), titles(ReduceMotion::ALL, ReduceMotion::raw, ReduceMotion::title));
    options.insert("scheduleMode".into(), json!({ "rotate": Mode::Rotate.title(), "timed": Mode::Timed.title() }));
    options.insert("transitionStyle".into(), titles(&TransitionStyle::ALL, TransitionStyle::raw, TransitionStyle::title));

    let scenes: Map<String, Value> = SceneKind::ALL
        .iter()
        .map(|&s| (s.raw().to_string(), json!({ "blurb": s.blurb(), "details": s.details(), "sharedNote": s.shared_note() })))
        .collect();
    let detections: Vec<Value> = Detection::ALL
        .iter()
        .map(|d| json!({ "name": d.name }))
        .collect();
    let air: Vec<Value> = EclipseAirPreset::ALL.iter().map(|p| json!({ "name": p.name() })).collect();
    let tweaks: Vec<Value> = tweaks::ALL
        .iter()
        .map(|t| json!({ "id": t.id, "title": t.title(), "detail": t.detail(), "skyOnly": t.sky_only }))
        .collect();
    let transitions: Vec<Value> = TransitionStyle::ALL
        .iter()
        .map(|t| json!({ "id": t.raw(), "help": t.help(), "shaderIndex": t.shader_index() }))
        .collect();
    json!({
        "options": options,
        "scenes": scenes,
        "detections": detections,
        "airPresets": air,
        "tweaks": tweaks,
        "transitions": transitions,
        "sliders": sliders::json(),
        "controls": controls_json(),
        "steppers": sliders::steppers_json(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_case_has_a_title() {
        let v = json();
        for (name, titles) in v["options"].as_object().unwrap() {
            for (raw, title) in titles.as_object().unwrap() {
                assert!(!title.as_str().unwrap().is_empty(), "{name}.{raw} has no title");
            }
        }
        assert_eq!(v["options"]["sceneKind"].as_object().unwrap().len(), SceneKind::ALL.len());
        assert_eq!(v["transitions"].as_array().unwrap().len(), TransitionStyle::ALL.len());
    }

    /// The names ScheduleTab.swift gives (Dev/ScheduleCheck.swift checks the same ones).
    #[test]
    fn schedule_names_match_the_macs() {
        assert_eq!([0.5, 45.0, 90.0, 2880.0].map(interval_title), ["0.5 min", "45 min", "90 min", "48 hours"]);
        assert_eq!(crate::schedule::INTERVALS.map(interval_title),
                   ["1 min", "5 min", "15 min", "30 min", "Hour", "2 hours", "4 hours", "8 hours", "Day"]);
        assert_eq!([0.0, 2.0, 2.5, 60.0].map(length_title), ["Instant", "2 s", "2.5 s", "60 s"]);
    }

    /// Every conditional control names a saved key (or a palette color), and the Colors group
    /// goes when a pulsar has none of its colors to show.
    #[test]
    fn conditional_controls_name_real_keys() {
        let saved = serde_json::to_value(WallpaperConfig::default()).unwrap();
        for key in ["pulsarBeamColor", "pulsarFieldStyle", "pulsarFieldColor", "pulsarRingColor", "pulsarNebulaColor",
                    "earthPlanetLabels", "earthFrozenTime", "galaxyArms", "ringedSpokes", "ringedRingColor", "eclipseWorld",
                    "eclipseGroundColor", "eclipseAirColor", "eclipsePlanetColor", "tdeJetColor", "protoJetColor", "bbhHot",
                    "bbhCool", "planetaryHaloColor"] {
            assert!(saved.get(key).is_some(), "{key} isn't a saved key");
        }
        for color in ["receding", "approaching", "core"] {
            assert!(saved["palette"].get(color).is_some(), "palette.{color}");
        }
        let mut c = WallpaperConfig::default();
        c.scene = SceneKind::Pulsar;
        assert!(has_colors(&c));
        (c.pulsar_beams, c.pulsar_field_lines, c.pulsar_ring, c.pulsar_nebula) = (PulsarBeams::NoBeams, false, false, false);
        assert!(!has_colors(&c));
        c.scene = SceneKind::TidalDisruption;
        c.tde_disk_colors = TdeDiskColors::ALL.iter().copied().find(|&d| d != TdeDiskColors::Palette).unwrap();
        assert!(!uses_palette(&c) && !control_shows(&c, "palette.core"));
        c.scene = SceneKind::BlackHole;
        assert!(uses_palette(&c) && control_shows(&c, "palette.core"));
    }

    #[test]
    fn the_sky_note_follows_the_frozen_moment() {
        let mut c = WallpaperConfig::default();
        (c.home_latitude, c.home_longitude, c.earth_freeze_time) = (0.0, 0.0, true);
        // 2024-03-20 12:00 UTC, the equinox's noon on the prime meridian, a day before full moon
        c.earth_frozen_time = 1_710_936_000.0;
        let noon = live_earth_sky_note(&c, 1_710_936_000.0);
        assert!(noon.starts_with("Frozen. The sun is 8") && noon.contains("% lit"), "{noon}");
        c.earth_frozen_time += 12.0 * 3600.0;
        assert!(live_earth_sky_note(&c, 1_710_936_000.0).starts_with("Frozen. Night at the place"));
        c.earth_freeze_time = false;
        assert!(live_earth_sky_note(&c, 1_710_936_000.0).starts_with("Live. "));
    }

    /// Every English message is one the core asks for, so a message whose control has gone
    /// doesn't linger for translators. Asks for all of them first: the whole catalog, each scene's
    /// note both ways, each detection, the schedule's names and each kind of slider value.
    #[test]
    fn every_message_is_used() {
        json();
        for &scene in SceneKind::ALL {
            let mut c = WallpaperConfig::default();
            c.set_scene(scene);
            for dark_matter in [false, true] {
                c.dark_matter = dark_matter;
                scene_note(&c);
            }
        }
        let mut c = WallpaperConfig::default();
        c.scene = SceneKind::BlackHoleMerger;
        c.bbh_spin = 0.5;
        scene_note(&c);
        for d in Detection::ALL {
            d.note();
        }
        for m in [1.0, 60.0, 120.0, 1440.0] {
            interval_title(m);
        }
        for s in [0.0, 2.0] {
            length_title(s);
        }
        let mut c = WallpaperConfig::default();
        (c.home_latitude, c.home_longitude) = (0.0, 0.0);
        c.earth_freeze_time = true;
        // noon, twilight and midnight on the equinox at 0, 0, frozen and live
        for (t, freeze) in [(1_710_936_000.0, true), (1_710_959_400.0, true), (1_710_979_200.0, false)] {
            c.earth_frozen_time = t;
            c.earth_freeze_time = freeze;
            live_earth_sky_note(&c, t);
        }
        // from the Moon: every three days for a year, so the sun is both up and down at the summit
        let mut moon = c.clone();
        moon.scene = SceneKind::EarthFromMoon;
        for step in 0..122 {
            moon.earth_frozen_time = 1_710_936_000.0 + step as f64 * 3.0 * 86_400.0;
            live_earth_sky_note(&moon, moon.earth_frozen_time);
        }
        // the Moon itself: before and after a full Moon, so it both grows and shrinks
        moon.scene = SceneKind::LiveMoon;
        for t in [1_764_630_840.0, 1_765_149_240.0] {
            moon.earth_frozen_time = t;
            live_earth_sky_note(&moon, t);
        }
        for &scene in SceneKind::ALL {
            for p in crate::color_presets::color_presets(scene) {
                p.title();
            }
        }
        for (name, _, _) in crate::color_presets::palette_presets(&crate::palette::PaletteConfig::default()) {
            crate::color_presets::palette_title(name);
        }
        for s in sliders::SLIDERS {
            for v in [s.lo, s.hi, 0.0, 1.0, 1.5, 3.0, -1.0, 5.0] {
                s.text(v);
            }
        }
        let used = crate::text::used();
        let elsewhere: Vec<String> =
            crate::text::ASKED_IN_SOURCE.iter().flat_map(|(file, _)| crate::text::ids_in("en", Some(file))).collect();
        let unused: Vec<String> =
            crate::text::ids("en").into_iter().filter(|id| !used.contains(id) && !elsewhere.contains(id)).collect();
        assert!(unused.is_empty(), "English messages nothing asks for: {unused:?}");
    }

    /// Each switch, menu and color the Windows Customize window labels through its `toggle!`,
    /// `pick!`, `freq!` and `color!` macros has its words in controls.ftl, with any attribute
    /// it names.
    #[test]
    fn the_customize_window_names_real_controls() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let text = std::fs::read_to_string(root.join("crates/customize/src/tabs.rs")).unwrap();
        let mut checked = 0;
        for marker in ["toggle!(", "pick!(", "freq!(", "color!("] {
            for (i, _) in text.match_indices(marker) {
                let args: Vec<&str> = text[i + marker.len()..].split(')').next().unwrap().split(',').map(str::trim).collect();
                if args[0].starts_with('$') {
                    continue;
                }
                let skip = if marker == "color!(" { 3 } else { 2 };
                let (attr, field) = match args[skip] {
                    a if a.starts_with('"') => (Some(a.trim_matches('"')), args[skip + 1]),
                    f => (args.get(skip + 1).and_then(|a| a.strip_prefix("help: \"")).map(|a| a.trim_end_matches('"')), f),
                };
                assert!(crate::text::has(&control_id(field)), "tabs.rs: {marker}...{field}) has no {} in controls.ftl", control_id(field));
                if let Some(a) = attr {
                    assert!(control_attr(field, a).is_some(), "tabs.rs: {field} has no .{a} in controls.ftl");
                }
                checked += 1;
            }
        }
        assert!(checked > 100, "found only {checked} controls in tabs.rs");
    }

    #[test]
    fn the_default_merger_is_gw150914() {
        let mut c = WallpaperConfig::default();
        assert_eq!(Detection::current(&c).map(|d| d.name), Some("GW150914"));
        Detection::ALL[4].apply(&mut c);
        assert_eq!(Detection::current(&c).map(|d| d.name), Some("GW190814"));
        c.scene = SceneKind::BlackHoleMerger;
        assert_eq!(scene_note(&c).unwrap(), "GW190814: black holes of 23 and 2.6 solar masses merged into one of 26. A pair with a mass ratio of 9 to 1. The lighter object is the lightest known black hole or the heaviest known neutron star.");
        c.bbh_spin = 0.5;
        assert!(Detection::current(&c).is_none());
    }
}
