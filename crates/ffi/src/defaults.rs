//! The defaults and fixed colors the Mac reads from the core rather than keeping its own copies:
//! the default config, the shared palette presets, the star type swatches, and each scene's traits
//! and render recipe. The tuned colors behind them are worked out from shader light in
//! `palette.rs`.

use std::ffi::c_char;

use deepfield_core::config::{SceneKind, StarType, WallpaperConfig};
use deepfield_core::palette::PaletteConfig;
use serde_json::{json, Map, Value};

use crate::guard::guard;
use crate::out;

/// The default config as saved JSON.
#[no_mangle]
pub extern "C" fn df_config_default() -> *mut c_char {
    guard("df_config_default", || out(serde_json::to_string(&WallpaperConfig::default()).ok()))
}

/// The shared palette presets, as picks: a JSON array of {"name", "palette"}.
#[no_mangle]
pub extern "C" fn df_palette_presets() -> *mut c_char {
    guard("df_palette_presets", || {
        let list: Vec<Value> = PaletteConfig::presets()
            .into_iter()
            .map(|(name, palette)| json!({ "name": name, "title": deepfield_core::color_presets::palette_title(name), "palette": palette }))
            .collect();
        out(serde_json::to_string(&list).ok())
    })
}

/// Each star type's swatch color, as a JSON object by StarType raw value.
#[no_mangle]
pub extern "C" fn df_star_colors() -> *mut c_char {
    guard("df_star_colors", || {
        let map: Map<String, Value> =
            StarType::ALL.iter().map(|t| (t.raw().to_owned(), json!(t.color()))).collect();
        out(serde_json::to_string(&map).ok())
    })
}

/// Each scene's traits, as a JSON object by SceneKind raw value: {"listed", "extraBloom",
/// "drawsRealSky", "showsLiveEarth", "hasTilt", "hasPlanets", "lensing"} (SceneKind's methods of
/// those names).
#[no_mangle]
pub extern "C" fn df_scene_traits() -> *mut c_char {
    guard("df_scene_traits", || {
        let map: Map<String, Value> = SceneKind::ALL
            .iter()
            .map(|&s| {
                let v = json!({
                    "listed": s.is_listed(), "extraBloom": s.extra_bloom(), "drawsRealSky": s.draws_real_sky(),
                    "showsLiveEarth": s.shows_live_earth(), "hasTilt": s.has_tilt(), "hasPlanets": s.has_planets(), "lensing": s.lensing(),
                });
                (s.raw().to_owned(), v)
            })
            .collect();
        out(serde_json::to_string(&map).ok())
    })
}

/// Each scene's render recipe (crates/core/src/render_recipe.rs), as a JSON object by SceneKind raw value:
/// {"fragment", "bake", "slots", "shellSlots"}, the slots' formats when the bake doesn't trace
/// the orbit shells and when it does.
#[no_mangle]
pub extern "C" fn df_render_recipes() -> *mut c_char {
    guard("df_render_recipes", || {
        let map: Map<String, Value> = SceneKind::ALL
            .iter()
            .map(|s| {
                let (plain, shells) = (s.render_recipe(false), s.render_recipe(true));
                let v = json!({ "fragment": plain.fragment, "bake": plain.bake, "slots": plain.slots, "shellSlots": shells.slots });
                (s.raw().to_owned(), v)
            })
            .collect();
        out(serde_json::to_string(&map).ok())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::df_string_free;
    use std::ffi::CStr;

    fn take(s: *mut c_char) -> Value {
        assert!(!s.is_null());
        let v = serde_json::from_str(unsafe { CStr::from_ptr(s) }.to_str().unwrap()).unwrap();
        unsafe { df_string_free(s) };
        v
    }

    #[test]
    fn default_config_reads_back_as_the_default() {
        let v = take(df_config_default());
        let back: WallpaperConfig = serde_json::from_value(v).unwrap();
        assert_eq!(back, WallpaperConfig::default());
    }

    #[test]
    fn default_config_has_no_image_settings_of_its_own() {
        // keeps the Mac's one-time decode of the default from decoding any scene image settings
        let d = WallpaperConfig::default();
        assert!(d.scene_image.is_empty());
        assert!(d.shared_image.is_none());
        let v = take(df_config_default());
        assert_eq!(v["sceneImage"], json!({}));
        assert!(v.get("sharedImage").is_none_or(Value::is_null));
    }

    #[test]
    fn palette_presets_start_with_the_default() {
        let v = take(df_palette_presets());
        let list = v.as_array().unwrap();
        assert_eq!(list.len(), 6);
        assert_eq!(list[0]["name"], "Gargantua");
        let first: PaletteConfig = serde_json::from_value(list[0]["palette"].clone()).unwrap();
        assert_eq!(first, WallpaperConfig::default().palette);
    }

    #[test]
    fn a_recipe_for_every_scene() {
        let v = take(df_render_recipes());
        assert_eq!(v.as_object().unwrap().len(), SceneKind::ALL.len());
        assert_eq!(v["nebula"]["bake"], "bakeNebula");
        assert_eq!(v["wormhole"]["fragment"], "lensedFragment");
        assert_eq!(v["blackHole"]["slots"][3], Value::Null);
        assert_eq!(v["blackHole"]["shellSlots"][3], "rgba16Unorm");
        assert_eq!(v["galaxy"]["slots"].as_array().unwrap().len(), 10);
    }

    #[test]
    fn traits_for_every_scene() {
        let v = take(df_scene_traits());
        assert_eq!(v.as_object().unwrap().len(), SceneKind::ALL.len());
        assert_eq!(v["nebula"]["listed"], false);
        assert_eq!((v["eclipse"]["extraBloom"].clone(), v["auroraOrbit"]["extraBloom"].clone()), (json!(-0.22), json!(0.4)));
        assert_eq!((v["liveEarth"]["drawsRealSky"].clone(), v["liveEarth"]["hasTilt"].clone()), (json!(true), json!(false)));
        assert_eq!((v["quasar"]["hasTilt"].clone(), v["comet"]["hasTilt"].clone()), (json!(false), json!(true)));
        assert_eq!((v["binary"]["hasPlanets"].clone(), v["comet"]["hasPlanets"].clone()), (json!(true), json!(false)));
        assert_eq!((v["wormhole"]["lensing"].clone(), v["galaxy"]["lensing"].clone()), (json!(2.0), json!(0.0)));
    }

    #[test]
    fn a_color_for_every_star_type() {
        let v = take(df_star_colors());
        assert_eq!(v.as_object().unwrap().len(), StarType::ALL.len());
        assert_eq!(v["redDwarf"]["r"], 1.0);
    }
}
