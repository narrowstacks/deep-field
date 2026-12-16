//! Which saved settings belong to which scene, for both apps: the per-scene reset, the settings
//! a look depends on (for telling two looks apart), and those a scene's still can't show.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use serde_json::{Map, Value};

use crate::config::*;
use crate::settings;

/// Saved keys that belong to a scene's own settings: its Scene tab controls, colors and events.
/// A new scene's config keys go here, or under its prefix, for Reset to cover them. A prefix
/// matches keys that continue with a capital letter, so "pulsar" doesn't take the sky's
/// "pulsars". A few belong to two scenes (see `SceneKind::shared_note`) and reset for both; `tilt`
/// is each scene's own.
pub fn own_keys(kind: SceneKind) -> (Vec<&'static str>, Vec<&'static str>, Vec<&'static str>) {
    use SceneKind::*;
    let planets = ["planetCount", "planetSize", "planetOrbitMinutes", "planetSeed", "planetRings"];
    let disk = vec!["receding", "approaching", "core", "ring"];
    let with = |mut a: Vec<&'static str>, b: &[&'static str]| {
        a.extend_from_slice(b);
        a
    };
    match kind {
        BlackHole => (vec![], with(vec!["diskSize", "diskSpeed", "photonRing", "tilt"], &planets), disk),
        Wormhole => (vec![], with(vec!["throat", "photonRing", "wormholeEvents", "tilt"], &planets), vec!["ring", "farA", "farB"]),
        Binary => (vec![], with(vec!["binaryStars", "starSeparation", "starOrbitMinutes", "tilt"], &planets), vec![]),
        Trinary => (vec![], with(vec!["trinaryStars", "starSeparation", "starOrbitMinutes", "tilt"], &planets), vec![]),
        Galaxy => (
            vec![],
            vec!["galaxyType", "galaxyArms", "galaxyPitch", "galaxyView", "galaxyRotationMinutes", "darkMatter", "galaxySize"],
            vec!["galaxyCore", "galaxyArms", "galaxyNebula", "galaxyDust"],
        ),
        TidalDisruption => (vec!["tde"], vec!["diskSpeed"], disk),
        Pulsar => (vec!["pulsar"], vec!["tilt"], vec![]),
        Nebula => (vec!["nebula"], vec!["tilt"], vec![]),
        PlanetaryNebula => (vec!["planetary"], vec!["tilt"], vec![]),
        RingedPlanet => (vec!["ringed"], vec!["tilt"], vec![]),
        AuroraOrbit => (vec!["aurora"], vec!["tilt"], vec![]),
        LiveEarth => (vec!["earth"], vec![], vec![]),
        // Live Earth's settings for how Earth and the sky look, shared
        EarthFromMoon => (vec!["moonView"], EARTH_FROM_MOON_SHARED.to_vec(), vec![]),
        LiveMoon => (vec!["liveMoon"], LIVE_MOON_SHARED.to_vec(), vec![]),
        GasGiant => (vec!["gas"], vec!["tilt"], vec![]),
        ProtoplanetaryDisk => (vec!["proto"], vec!["tilt"], vec![]),
        NeutronMerger => (vec!["merger"], vec!["tilt"], vec![]),
        BlackHoleMerger => (vec!["bbh"], vec!["tilt"], vec![]),
        DysonSwarm => (vec!["dyson"], vec!["tilt"], vec![]),
        RoguePlanet => (vec!["rogue"], vec!["tilt"], vec![]),
        Eclipse => (vec!["eclipse"], vec!["tilt"], vec![]),
        Quasar => (vec!["quasar"], vec![], vec![]),
        Comet => (vec!["comet"], vec!["tilt"], vec![]),
        StellarSurface => (
            vec![],
            vec!["closeStar", "starSpots", "starFlares", "starRotation", "starZoom", "starCenterX", "starLimbY", "tilt"],
            vec![],
        ),
    }
}

/// The Live Earth settings Earth from the Moon shows too, so they reset for both.
const EARTH_FROM_MOON_SHARED: [&str; 16] = [
    "earthClouds", "earthCloudAmount", "earthAurora", "earthAuroraBrightness", "earthAuroraSpeed", "earthCityLights",
    "earthMoonlight", "earthAtmosphere", "earthStars", "earthMilkyWay", "earthPlanets", "earthPlanetSize",
    "earthPlanetLabels", "earthMarker", "earthFreezeTime", "earthFrozenTime",
];

/// The Live Earth settings Live Moon shows too: the sky behind the Moon and the time. Its
/// planets are always at their true size.
const LIVE_MOON_SHARED: [&str; 6] =
    ["earthStars", "earthMilkyWay", "earthPlanets", "earthPlanetLabels", "earthFreezeTime", "earthFrozenTime"];

pub fn owns(kind: SceneKind, key: &str) -> bool {
    let (prefixes, keys, _) = own_keys(kind);
    keys.contains(&key)
        || prefixes.iter().any(|p| key.strip_prefix(p).and_then(|rest| rest.chars().next()).is_some_and(|c| c.is_uppercase()))
}

/// The config's saved JSON as a map. Through text first, so 32-bit colors read as the Mac writes
/// them (0.334, not the 0.33399999141693115 a direct Value would hold).
fn json(c: &WallpaperConfig) -> Map<String, Value> {
    match serde_json::to_string(c).ok().and_then(|t| serde_json::from_str(&t).ok()) {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

/// The config as a map without the text step, for reading back into a config, where a widened
/// 32-bit color narrows to the same value.
fn value(c: &WallpaperConfig) -> Map<String, Value> {
    match serde_json::to_value(c) {
        Ok(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

/// `c` with `kind`'s own settings put back to their defaults; the sky, image, system settings
/// and the other scenes stay as they are.
pub fn resetting_scene(c: &WallpaperConfig, kind: SceneKind) -> WallpaperConfig {
    // a NaN or infinity reads back from JSON as something else, or not at all, so that config
    // takes the JSON way, which is what this always did
    if !settings::exact_in_json(c) {
        return resetting_scene_json(c, kind);
    }
    let defaults = settings::defaults();
    let mut out = c.clone();
    for s in settings::all() {
        // `tilt` is the active scene's; another scene's is parked
        if s.owned_by(kind) && (s.key != "tilt" || kind == c.scene) {
            s.copy(&mut out, defaults);
        }
    }
    parked_tilt_reset(out, kind, c.scene)
}

fn parked_tilt_reset(mut out: WallpaperConfig, kind: SceneKind, active: SceneKind) -> WallpaperConfig {
    if kind.has_tilt() && kind != active {
        out.scene_tilt.insert(kind.raw().to_string(), DEFAULT_TILT);
        out.normalize_tilts();
    }
    out
}

/// `resetting_scene` through the saved JSON, as a map of values.
fn resetting_scene_json(c: &WallpaperConfig, kind: SceneKind) -> WallpaperConfig {
    static DEFAULTS: OnceLock<Map<String, Value>> = OnceLock::new();
    let defaults = DEFAULTS.get_or_init(|| value(&WallpaperConfig::default()));
    let mut dict = value(c);
    for (k, v) in defaults {
        // `tilt` is the active scene's; another scene's is parked
        if owns(kind, k) && (k != "tilt" || kind == c.scene) {
            dict.insert(k.clone(), v.clone());
        }
    }
    let (_, _, palette_keys) = own_keys(kind);
    if !palette_keys.is_empty() {
        if let (Some(Value::Object(p)), Some(Value::Object(dp))) = (dict.get("palette").cloned(), defaults.get("palette")) {
            let mut p = p;
            for k in palette_keys {
                if let Some(v) = dp.get(k) {
                    p.insert(k.to_string(), v.clone());
                }
            }
            dict.insert("palette".into(), Value::Object(p));
        }
    }
    let Ok(out) = serde_json::from_value::<WallpaperConfig>(Value::Object(dict)) else { return c.clone() };
    parked_tilt_reset(out, kind, c.scene)
}

pub fn is_customized(c: &WallpaperConfig, kind: SceneKind) -> bool {
    resetting_scene(c, kind) != *c
}

/// The Sky section's settings, which a scene that draws the real sky doesn't show.
const SKY_KEYS: [&str; 11] = ["starDensity", "nebula", "galaxies", "milkyWay", "skySeed", "twinkles", "twinkleBrightness",
                              "twinkleSpeed", "pulsars", "supernovae", "comets"];
const SKY_PALETTE: [&str; 5] = ["nebulaA", "nebulaB", "galaxy", "starWarm", "starCool"];

/// Saved keys a scene draws with that its reset leaves alone.
fn also_draws(kind: SceneKind) -> &'static [&'static str] {
    match kind {
        SceneKind::TidalDisruption => &["photonRing"],
        SceneKind::LiveEarth | SceneKind::EarthFromMoon => &["homeLatitude", "homeLongitude"],
        _ => &[],
    }
}

/// The saved settings the active scene's look depends on, for comparing two looks. It leaves out
/// what can differ without the look being changed: the computer's own settings, Live Earth's
/// place (which can follow the device) and other scenes' settings. Going through the saved format
/// first gives a live config and a saved one the same clamping and color migration.
pub fn visible_settings(c: &WallpaperConfig) -> Value {
    let saved = serde_json::to_string(c).ok().and_then(|t| WallpaperConfig::decode(&t)).unwrap_or_else(|| c.clone());
    let scene = saved.scene;
    let mut dict = json(&saved);
    for key in ["fps", "lockScreenStill", "lockScreenSmooth", "reduceMotion", "homeLatitude", "homeLongitude", "homeFromDevice",
                "sceneImage", "sharedImage", "sceneTilt", "sharedTilt", "phoneFraming"] {
        dict.remove(key);
    }
    let others: Vec<SceneKind> = SceneKind::ALL.iter().copied().filter(|&k| k != scene).collect();
    let draws = also_draws(scene);
    let keys: Vec<String> = dict.keys().cloned().collect();
    for key in keys {
        if !owns(scene, &key) && !draws.contains(&key.as_str()) && others.iter().any(|&k| owns(k, &key)) {
            dict.remove(&key);
        }
    }
    if scene.draws_real_sky() {
        for key in SKY_KEYS {
            dict.remove(key);
        }
    }
    if let Some(Value::Object(palette)) = dict.get_mut("palette") {
        let own = own_keys(scene).2;
        for key in others.iter().flat_map(|&k| own_keys(k).2) {
            if !own.contains(&key) {
                palette.remove(key);
            }
        }
        if scene.draws_real_sky() {
            for key in SKY_PALETTE {
                palette.remove(key);
            }
        }
    }
    Value::Object(dict)
}

/// Every saved key the default config writes (the optional ones it leaves out are no scene's).
fn top_level_keys() -> impl Iterator<Item = String> {
    let d = settings::defaults();
    settings::all().iter().filter(|s| !s.is_part() && s.saved(d).is_some()).map(|s| s.key.clone())
}

/// `kind`'s own saved keys, sorted, then its palette colors as `palette.<color>`, for the
/// command line.
pub fn scene_keys(kind: SceneKind) -> Vec<String> {
    let mut keys: Vec<String> = top_level_keys().filter(|k| owns(kind, k)).collect();
    keys.sort();
    keys.extend(own_keys(kind).2.iter().map(|c| format!("palette.{c}")));
    keys
}

/// Saved keys and palette colors that can't change a still of `kind`. Anything not known to be
/// unused counts, so a key no scene claims costs extra renders, never a stale still.
pub fn unused_in_stills(kind: SceneKind) -> (BTreeSet<String>, BTreeSet<String>) {
    let all: Vec<String> = top_level_keys().collect();
    let reads = |k: SceneKind| -> BTreeSet<String> {
        all.iter().filter(|key| owns(k, key)).cloned().chain(also_draws(k).iter().map(|s| s.to_string())).collect()
    };
    let claimed: BTreeSet<String> = SceneKind::ALL.iter().flat_map(|&k| reads(k)).collect();
    let claimed_palette: BTreeSet<&str> = SceneKind::ALL.iter().flat_map(|&k| own_keys(k).2).collect();
    // Stills have no sky or wormhole events, and the image settings are compared separately, as
    // the scene's own or the shared ones.
    let never = ["scene", "fps", "lockScreenStill", "lockScreenSmooth", "reduceMotion", "homeFromDevice", "supernovae", "comets",
                 "wormholeEvents", "tdeCycleMinutes", "sceneImage", "sharedImage", "sceneTilt", "sharedTilt"];
    let image = match serde_json::to_value(ImageSettings::default()) {
        Ok(Value::Object(m)) => m.into_iter().map(|(k, _)| k).collect(),
        _ => vec![],
    };
    let sky = kind.draws_real_sky();
    let mut keys: BTreeSet<String> = claimed.difference(&reads(kind)).cloned().collect();
    keys.extend(never.iter().map(|s| s.to_string()).chain(image));
    if sky {
        keys.extend(SKY_KEYS.iter().map(|s| s.to_string()));
    }
    let own = own_keys(kind).2;
    let mut palette: BTreeSet<String> = claimed_palette.iter().filter(|c| !own.contains(c)).map(|s| s.to_string()).collect();
    if sky {
        palette.extend(SKY_PALETTE.iter().map(|s| s.to_string()));
    }
    (keys, palette)
}

/// What a small still of each of `kinds` depends on in `c`, in the saved format: two equal keys
/// make the same still, so a change re-renders only the stills it shows in. The saved settings
/// without those `unused_in_stills` names, then each scene's own tilt and image settings (the
/// pixel size left out, since the stills fix it). One encoding serves every scene, as it's the
/// slow part. Scenes that draw the real sky also show the time, which the caller adds.
pub fn still_keys(c: &WallpaperConfig, kinds: &[SceneKind]) -> Vec<Value> {
    static UNUSED: OnceLock<Vec<(BTreeSet<String>, BTreeSet<String>)>> = OnceLock::new();
    let unused = UNUSED.get_or_init(|| SceneKind::ALL.iter().map(|&k| unused_in_stills(k)).collect());
    let dict = json(c);
    let palette = match dict.get("palette") {
        Some(Value::Object(p)) => p.clone(),
        _ => Map::new(),
    };
    kinds
        .iter()
        .map(|&kind| {
            let i = SceneKind::ALL.iter().position(|&k| k == kind).expect("every scene is in SceneKind::ALL");
            let (keys, colors) = &unused[i];
            let mut saved: Map<String, Value> = dict.iter().filter(|(k, _)| !keys.contains(*k)).map(|(k, v)| (k.clone(), v.clone())).collect();
            let own: Map<String, Value> = palette.iter().filter(|(k, _)| !colors.contains(*k)).map(|(k, v)| (k.clone(), v.clone())).collect();
            saved.insert("palette".into(), Value::Object(own));
            let mut s = c.clone();
            s.set_scene(kind);
            s.pixel_size = 1;
            if kind.has_tilt() {
                saved.insert("tilt".into(), serde_json::json!(s.tilt));
            }
            saved.insert("image".into(), serde_json::to_value(s.image()).unwrap_or_default());
            Value::Object(saved)
        })
        .collect()
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_covers_scene_keys_only() {
        let mut c = WallpaperConfig::default();
        c.gas_wind = 3.0;
        c.star_density = 2.0;
        c.pulsars = false;
        assert!(is_customized(&c, SceneKind::GasGiant));
        assert!(!is_customized(&c, SceneKind::Pulsar));
        let r = resetting_scene(&c, SceneKind::GasGiant);
        assert_eq!(r.gas_wind, 1.0);
        assert_eq!(r.star_density, 2.0);
    }

    #[test]
    fn a_still_depends_on_its_scenes_own_keys() {
        for &k in SceneKind::ALL {
            let (unused, palette) = unused_in_stills(k);
            for key in scene_keys(k) {
                match key.strip_prefix("palette.") {
                    Some(color) => assert!(!palette.contains(color), "{k:?}: {color}"),
                    // events don't show in a still
                    None => assert!(!unused.contains(&key) || ["wormholeEvents", "tdeCycleMinutes"].contains(&key.as_str()),
                                    "{k:?}: {key}"),
                }
            }
        }
        assert!(scene_keys(SceneKind::GasGiant).contains(&"gasWind".to_string()));
    }

    /// A change to one scene's setting re-renders only its still; a shared one, every still that
    /// shows it.
    #[test]
    fn still_keys_change_only_where_a_still_shows_the_change() {
        let changed = |f: fn(&mut WallpaperConfig)| -> Vec<SceneKind> {
            let a = WallpaperConfig::default();
            let mut b = a.clone();
            f(&mut b);
            let (ka, kb) = (still_keys(&a, SceneKind::ALL), still_keys(&b, SceneKind::ALL));
            SceneKind::ALL.iter().zip(ka.iter().zip(&kb)).filter(|(_, (x, y))| x != y).map(|(k, _)| *k).collect()
        };
        assert_eq!(changed(|c| c.gas_wind += 0.1), [SceneKind::GasGiant]);
        assert_eq!(changed(|c| c.earth_clouds = !c.earth_clouds), [SceneKind::LiveEarth, SceneKind::EarthFromMoon]);
        assert_eq!(changed(|c| c.moon_view_zoom = 2.0), [SceneKind::EarthFromMoon]);
        assert_eq!(changed(|c| c.live_moon_southern = true), [SceneKind::LiveMoon]);
        assert_eq!(changed(|c| c.earth_stars = 0.5), [SceneKind::LiveEarth, SceneKind::EarthFromMoon, SceneKind::LiveMoon]);
        assert_eq!(changed(|c| c.earth_distance = 6.0), [SceneKind::LiveEarth]);
        assert_eq!(changed(|c| c.pixel_size = 6), []);
        assert_eq!(changed(|c| c.comets = if c.comets == Frequency::ALL[0] { Frequency::ALL[1] } else { Frequency::ALL[0] }), []);
        // the active scene's tilt is its own
        assert_eq!(changed(|c| c.tilt += 5.0), [c_scene()]);
        // the sky shows in every still but the real sky's
        let sky = changed(|c| c.star_density += 0.5);
        assert!(sky.contains(&SceneKind::BlackHole) && !sky.contains(&SceneKind::LiveEarth), "{sky:?}");
        // the shared image settings show in every still without its own
        assert_eq!(changed(|c| c.saturation += 0.2).len(), SceneKind::ALL.len());
        let mut own = WallpaperConfig::default();
        own.set_scene(SceneKind::Comet);
        own.set_has_own_image(true);
        own.saturation += 0.3;
        let (a, b) = (still_keys(&WallpaperConfig::default(), &[SceneKind::Comet, SceneKind::Nebula]),
                      still_keys(&own, &[SceneKind::Comet, SceneKind::Nebula]));
        assert_ne!(a[0], b[0]);
        assert_eq!(a[1]["image"], b[1]["image"]);
    }

    fn c_scene() -> SceneKind {
        WallpaperConfig::default().scene
    }

    #[test]
    fn reset_puts_back_each_scenes_own_tilt() {
        // the slider and the reset agree about which scenes have a tilt
        for &k in SceneKind::ALL {
            assert_eq!(k.has_tilt(), owns(k, "tilt"), "{k:?}");
        }
        let mut c = WallpaperConfig::default();
        c.set_scene(SceneKind::Comet);
        c.tilt = 20.0;
        c.set_scene(SceneKind::BlackHole);
        c.tilt = 12.0;
        // another scene's parked tilt counts as its customization, and resets alone
        assert!(is_customized(&c, SceneKind::Comet));
        let r = resetting_scene(&c, SceneKind::Comet);
        assert_eq!((r.tilt, r.scene_tilt.get("comet")), (12.0, None));
        // the active scene's
        let r = resetting_scene(&c, SceneKind::BlackHole);
        assert_eq!((r.tilt, r.scene_tilt.get("comet")), (DEFAULT_TILT, Some(&20.0)));
    }

    /// The settings table's reset gives what the JSON one does, for every scene of many configs.
    #[test]
    fn reset_by_field_matches_the_json_way() {
        let mut r = crate::settings::testing::Seeded(7);
        let (mut cases, mut customized) = (0, 0);
        for _ in 0..400 {
            let c = crate::settings::testing::config(&mut r);
            for &k in SceneKind::ALL {
                let want = resetting_scene_json(&c, k);
                // then as text, where a NaN kept by both equals itself
                let got = resetting_scene(&c, k);
                if got != want {
                    assert_eq!(format!("{got:?}"), format!("{want:?}"), "{k:?} in {c:?}");
                }
                cases += 1;
                customized += usize::from(want != c);
            }
        }
        // both answers come up often
        assert!(customized > cases / 20 && customized < cases / 2, "{customized} of {cases}");
        // a NaN takes the JSON way, which can't read the config back and leaves it as it was
        let mut c = WallpaperConfig::default();
        c.gas_wind = f64::NAN;
        c.comet_activity = 2.0;
        assert_eq!(resetting_scene(&c, SceneKind::Comet).comet_activity, 2.0);
    }

    #[test]
    fn reset_keeps_other_32_bit_colors_exactly() {
        let mut v = serde_json::to_value(WallpaperConfig::default()).unwrap();
        v["palette"]["galaxyCore"] = serde_json::json!({ "r": 0.334, "g": 0.1, "b": 0.7000001 });
        v["palette"]["receding"] = serde_json::json!({ "r": 0.123456789, "g": 0.9, "b": 0.3 });
        let c: WallpaperConfig = serde_json::from_value(v).unwrap();
        let r = resetting_scene(&c, SceneKind::BlackHole);
        assert_eq!(json(&r)["palette"]["galaxyCore"], json(&c)["palette"]["galaxyCore"]);
        assert_eq!(r.palette.galaxy_core, c.palette.galaxy_core);
        assert_eq!(r.palette.receding, WallpaperConfig::default().palette.receding);
        assert!(!is_customized(&r, SceneKind::BlackHole) && is_customized(&r, SceneKind::Galaxy));
    }
}
