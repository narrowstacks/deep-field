//! The C interface the Mac app calls the core through; `include/deepfield_core.h` declares it.
//! Built as a static library (`scripts/build-core.sh`) that the Swift package links.

use std::ffi::{c_char, CStr, CString};

mod catalog;
mod cli;
mod clouds;
mod customization;
mod defaults;
mod events;
mod frame;
mod guard;
#[cfg(test)]
mod header_check;
mod keys;
mod log;
mod presets;
mod schedule;
mod still;

use deepfield_core::color_presets::color_presets;
use deepfield_core::config::{SceneKind, WallpaperConfig};
use serde_json::json;

use crate::guard::{guard, guard_or};

/// Borrows a C string as UTF-8; None for NULL or invalid text.
pub(crate) unsafe fn arg<'a>(s: *const c_char) -> Option<&'a str> {
    if s.is_null() {
        return None;
    }
    CStr::from_ptr(s).to_str().ok()
}

/// Hands a string to the caller, who frees it with `df_string_free`.
pub(crate) fn out(s: Option<String>) -> *mut c_char {
    s.and_then(|s| CString::new(s).ok()).map_or(std::ptr::null_mut(), CString::into_raw)
}

#[no_mangle]
pub extern "C" fn df_core_version() -> *const c_char {
    guard("df_core_version", || concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast())
}

/// # Safety
/// `config_json` is NULL or a NUL-terminated string that lives for the call.
#[no_mangle]
pub unsafe extern "C" fn df_config_normalize(config_json: *const c_char) -> *mut c_char {
    guard("df_config_normalize", || out(arg(config_json).and_then(normalize)))
}

/// Like `df_config_normalize` but for a config held in memory with some values changed: lenient
/// and clamped, without the old-color migration (`WallpaperConfig::decode_live`).
///
/// # Safety
/// `config_json` is NULL or a NUL-terminated string that lives for the call.
#[no_mangle]
pub unsafe extern "C" fn df_config_normalize_live(config_json: *const c_char) -> *mut c_char {
    guard("df_config_normalize_live", || {
        out(arg(config_json).and_then(WallpaperConfig::decode_live).and_then(|c| serde_json::to_string(&c).ok()))
    })
}

/// # Safety
/// Both are NULL or NUL-terminated strings that live for the call.
#[no_mangle]
pub unsafe extern "C" fn df_color_presets(scene: *const c_char, config_json: *const c_char) -> *mut c_char {
    guard("df_color_presets", || out(arg(scene).zip(arg(config_json)).and_then(|(s, c)| presets(s, c))))
}

/// # Safety
/// All three are NULL or NUL-terminated strings that live for the call.
#[no_mangle]
pub unsafe extern "C" fn df_color_preset_apply(scene: *const c_char, name: *const c_char,
                                               config_json: *const c_char) -> *mut c_char {
    guard("df_color_preset_apply", || {
        out(arg(scene).zip(arg(name)).zip(arg(config_json)).and_then(|((s, n), c)| apply_preset(s, n, c)))
    })
}

/// The sky at a place and moment (`unix_time`, seconds since 1970): the sun's height above the
/// horizon in degrees, and the fraction of the Moon that's lit. For Live Earth's note in the
/// Customize window.
///
/// # Safety
/// The out pointers are NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn df_sky_at(latitude: f64, longitude: f64, unix_time: f64, sun_elevation: *mut f64,
                                   moon_phase: *mut f64) {
    guard("df_sky_at", || {
        use deepfield_core::astronomy;
        let home = astronomy::point(latitude, longitude);
        let up = home.dot(astronomy::sun(unix_time)).clamp(-1.0, 1.0).asin().to_degrees();
        if !sun_elevation.is_null() {
            *sun_elevation = up;
        }
        if !moon_phase.is_null() {
            *moon_phase = astronomy::moon_phase(unix_time);
        }
    })
}

/// How a scene bends light (`scene` is a SceneKind raw value): 0 not at all, 1 a black hole's
/// shadow, 2 a wormhole; 0 for an unknown scene.
///
/// # Safety
/// `scene` is NULL or a NUL-terminated string that lives for the call.
#[no_mangle]
pub unsafe extern "C" fn df_scene_lensing(scene: *const c_char) -> f32 {
    guard_or("df_scene_lensing", 0.0, || arg(scene).and_then(SceneKind::from_raw).map_or(0.0, SceneKind::lensing))
}

/// # Safety
/// `s` is NULL or a string this library returned, freed once.
#[no_mangle]
pub unsafe extern "C" fn df_string_free(s: *mut c_char) {
    guard("df_string_free", || {
        if !s.is_null() {
            drop(CString::from_raw(s));
        }
    })
}

fn normalize(json: &str) -> Option<String> {
    serde_json::to_string(&WallpaperConfig::decode(json)?).ok()
}

/// A config the app holds in memory, read as is: `WallpaperConfig::decode` is for saved ones, and
/// its migrations would rewrite a current color that happens to equal an old saved value.
fn live(json: &str) -> Option<WallpaperConfig> {
    serde_json::from_str(json).ok()
}

fn presets(scene: &str, json: &str) -> Option<String> {
    let scene = SceneKind::from_raw(scene)?;
    let config = live(json)?;
    let list: Vec<_> = color_presets(scene)
        .iter()
        .map(|p| json!({ "name": p.name, "swatches": p.swatches(), "matches": p.matches(&config) }))
        .collect();
    serde_json::to_string(&list).ok()
}

fn apply_preset(scene: &str, name: &str, json: &str) -> Option<String> {
    let scene = SceneKind::from_raw(scene)?;
    let mut config = live(json)?;
    color_presets(scene).iter().find(|p| p.name == name)?.apply(&mut config);
    serde_json::to_string(&config).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lensing_by_scene_name() {
        let lens = |s: &str| unsafe { df_scene_lensing(CString::new(s).unwrap().as_ptr()) };
        assert_eq!(lens("blackHole"), 1.0);
        assert_eq!(lens("tidalDisruption"), 1.0);
        assert_eq!(lens("wormhole"), 2.0);
        assert_eq!(lens("galaxy"), 0.0);
        assert_eq!(lens("noSuchScene"), 0.0);
        assert_eq!(unsafe { df_scene_lensing(std::ptr::null()) }, 0.0);
    }

    #[test]
    fn round_trip_through_c_strings() {
        let input = CString::new(r#"{"scene":"pulsar"}"#).unwrap();
        let s = unsafe { df_config_normalize(input.as_ptr()) };
        assert!(!s.is_null());
        let text = unsafe { CStr::from_ptr(s) }.to_str().unwrap().to_owned();
        unsafe { df_string_free(s) };
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["scene"], "pulsar");
        assert!(v.as_object().unwrap().len() > 50, "defaults filled in");
    }

    fn call(f: impl FnOnce() -> *mut c_char) -> Option<String> {
        let s = f();
        (!s.is_null()).then(|| {
            let text = unsafe { CStr::from_ptr(s) }.to_str().unwrap().to_owned();
            unsafe { df_string_free(s) };
            text
        })
    }

    #[test]
    fn applying_a_preset_makes_it_the_one_that_matches() {
        let scene = CString::new("comet").unwrap();
        let config = CString::new(serde_json::to_string(&WallpaperConfig::default()).unwrap()).unwrap();
        let list = call(|| unsafe { df_color_presets(scene.as_ptr(), config.as_ptr()) }).unwrap();
        let list: serde_json::Value = serde_json::from_str(&list).unwrap();
        assert_eq!(list[0]["matches"], true, "a fresh config wears the default look");
        assert_eq!(list[1]["matches"], false);
        let name = CString::new(list[1]["name"].as_str().unwrap()).unwrap();
        let applied = call(|| unsafe { df_color_preset_apply(scene.as_ptr(), name.as_ptr(), config.as_ptr()) }).unwrap();
        let applied = CString::new(applied).unwrap();
        let list = call(|| unsafe { df_color_presets(scene.as_ptr(), applied.as_ptr()) }).unwrap();
        let list: serde_json::Value = serde_json::from_str(&list).unwrap();
        assert_eq!((list[0]["matches"].clone(), list[1]["matches"].clone()), (false.into(), true.into()));

        let unknown = CString::new("No such look").unwrap();
        assert!(call(|| unsafe { df_color_preset_apply(scene.as_ptr(), unknown.as_ptr(), config.as_ptr()) }).is_none());
    }

    #[test]
    fn bad_input_is_null() {
        let input = CString::new("not json").unwrap();
        assert!(unsafe { df_config_normalize(input.as_ptr()) }.is_null());
        assert!(unsafe { df_config_normalize(std::ptr::null()) }.is_null());
    }
}
