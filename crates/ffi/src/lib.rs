//! The C interface the Mac app calls the core through; `include/deepfield_core.h` declares it.
//! Built as a static library (`scripts/build-core.sh`) that the Swift package links.

// the tests build a config from its defaults and override the one field they exercise
#![cfg_attr(test, allow(clippy::field_reassign_with_default))]

use std::ffi::{c_char, CStr, CString};

mod catalog;
mod cli;
mod clouds;
mod customization;
mod defaults;
mod events;
mod feeds;
mod frame;
mod guard;
#[cfg(test)]
mod header_check;
mod keys;
mod log;
mod presets;
mod saved;
mod schedule;
mod still;

use deepfield_core::color_presets::color_presets;
use deepfield_core::config::{SceneKind, WallpaperConfig};
use serde_json::json;

use crate::guard::guard;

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

/// A config the app holds in memory, as JSON, read as is: `WallpaperConfig::decode` is for saved
/// ones, and its migrations would rewrite a current color that happens to equal an old saved
/// value. None for NULL or JSON that doesn't parse.
///
/// # Safety
/// `json` is NULL or a NUL-terminated string that lives for the call.
pub(crate) unsafe fn live_config(json: *const c_char) -> Option<WallpaperConfig> {
    serde_json::from_str(arg(json)?).ok()
}

/// The config behind a `df_config_new` handle, or None for NULL. Queries take handles so the app
/// encodes a config, and the core parses it, once per change rather than once per question.
///
/// # Safety
/// `c` is NULL or came from `df_config_new` and is live for the call.
pub(crate) unsafe fn config<'a>(c: *const WallpaperConfig) -> Option<&'a WallpaperConfig> {
    c.as_ref()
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
/// `scene` is NULL or a NUL-terminated string that lives for the call; `config` is NULL or a live
/// `df_config_new` handle.
#[no_mangle]
pub unsafe extern "C" fn df_color_presets(scene: *const c_char, config: *const WallpaperConfig) -> *mut c_char {
    guard("df_color_presets", || out(arg(scene).zip(crate::config(config)).and_then(|(s, c)| presets(s, c))))
}

/// # Safety
/// `scene` and `name` are NULL or NUL-terminated strings that live for the call; `config` is NULL
/// or a live `df_config_new` handle.
#[no_mangle]
pub unsafe extern "C" fn df_color_preset_apply(scene: *const c_char, name: *const c_char,
                                               config: *const WallpaperConfig) -> *mut c_char {
    guard("df_color_preset_apply", || {
        out(arg(scene).zip(arg(name)).zip(crate::config(config)).and_then(|((s, n), c)| apply_preset(s, n, c)))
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

/// `config` (JSON, read as is) switched from scene `leaving` to `scene` (WallpaperConfig::set_scene),
/// as JSON. Its own `scene` key is ignored: the Mac's `scene` didSet asks after the field has
/// changed. NULL if the config doesn't parse or either scene is unknown.
///
/// # Safety
/// The strings are NULL or NUL-terminated and live for the call.
#[no_mangle]
pub unsafe extern "C" fn df_config_set_scene(config: *const c_char, leaving: *const c_char, scene: *const c_char) -> *mut c_char {
    guard("df_config_set_scene", || {
        let kind = |s| arg(s).and_then(SceneKind::from_raw);
        let (Some(mut c), Some(leaving), Some(scene)) = (live_config(config), kind(leaving), kind(scene)) else {
            return std::ptr::null_mut();
        };
        c.scene = leaving;
        c.set_scene(scene);
        out(serde_json::to_string(&c).ok())
    })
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

fn presets(scene: &str, config: &WallpaperConfig) -> Option<String> {
    let scene = SceneKind::from_raw(scene)?;
    let list: Vec<_> = color_presets(scene)
        .iter()
        .map(|p| json!({ "name": p.name, "title": p.title(), "swatches": p.swatches(), "matches": p.matches(config) }))
        .collect();
    serde_json::to_string(&list).ok()
}

fn apply_preset(scene: &str, name: &str, config: &WallpaperConfig) -> Option<String> {
    let scene = SceneKind::from_raw(scene)?;
    let mut config = config.clone();
    color_presets(scene).iter().find(|p| p.name == name)?.apply(&mut config);
    serde_json::to_string(&config).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_scenes_goes_through_set_scene() {
        // the Mac hands over its config with the new scene already in it, and names the old one
        let mut was = WallpaperConfig::default();
        was.set_scene(SceneKind::Comet);
        was.tilt = 20.0;
        was.set_has_own_image(true);
        was.bloom = 2.0;
        let mut want = was.clone();
        want.set_scene(SceneKind::Galaxy);
        assert_eq!((want.scene_tilt.get("comet"), want.scene_image["comet"].bloom), (Some(&20.0), 2.0));
        let mut asked = was.clone();
        asked.scene = SceneKind::Galaxy;
        let json = CString::new(serde_json::to_string(&asked).unwrap()).unwrap();
        let (comet, galaxy) = (CString::new("comet").unwrap(), CString::new("galaxy").unwrap());
        let got = call(|| unsafe { df_config_set_scene(json.as_ptr(), comet.as_ptr(), galaxy.as_ptr()) }).unwrap();
        assert_eq!(serde_json::from_str::<WallpaperConfig>(&got).unwrap(), want);

        let unknown = CString::new("noSuchScene").unwrap();
        assert!(call(|| unsafe { df_config_set_scene(json.as_ptr(), unknown.as_ptr(), galaxy.as_ptr()) }).is_none());
        assert!(call(|| unsafe { df_config_set_scene(json.as_ptr(), comet.as_ptr(), std::ptr::null()) }).is_none());
        assert!(call(|| unsafe { df_config_set_scene(std::ptr::null(), comet.as_ptr(), galaxy.as_ptr()) }).is_none());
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

    /// A `df_config_new` handle for a test, freed when dropped.
    pub(crate) struct Handle(*mut WallpaperConfig);

    impl Handle {
        pub(crate) fn new(c: &WallpaperConfig) -> Self {
            Handle::of_json(&serde_json::to_string(c).unwrap())
        }

        pub(crate) fn of_json(json: &str) -> Self {
            let j = CString::new(json).unwrap();
            let h = unsafe { crate::frame::df_config_new(j.as_ptr()) };
            assert!(!h.is_null(), "the test config doesn't parse");
            Handle(h)
        }

        pub(crate) fn ptr(&self) -> *const WallpaperConfig {
            self.0
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe { crate::frame::df_config_free(self.0) }
        }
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
        let config = Handle::new(&WallpaperConfig::default());
        let list = call(|| unsafe { df_color_presets(scene.as_ptr(), config.ptr()) }).unwrap();
        let list: serde_json::Value = serde_json::from_str(&list).unwrap();
        assert_eq!(list[0]["matches"], true, "a fresh config wears the default look");
        assert_eq!(list[1]["matches"], false);
        let name = CString::new(list[1]["name"].as_str().unwrap()).unwrap();
        let applied = call(|| unsafe { df_color_preset_apply(scene.as_ptr(), name.as_ptr(), config.ptr()) }).unwrap();
        let applied = Handle::of_json(&applied);
        let list = call(|| unsafe { df_color_presets(scene.as_ptr(), applied.ptr()) }).unwrap();
        let list: serde_json::Value = serde_json::from_str(&list).unwrap();
        assert_eq!((list[0]["matches"].clone(), list[1]["matches"].clone()), (false.into(), true.into()));

        let unknown = CString::new("No such look").unwrap();
        assert!(call(|| unsafe { df_color_preset_apply(scene.as_ptr(), unknown.as_ptr(), config.ptr()) }).is_none());
        assert!(call(|| unsafe { df_color_presets(scene.as_ptr(), std::ptr::null()) }).is_none());
    }

    #[test]
    fn bad_input_is_null() {
        let input = CString::new("not json").unwrap();
        assert!(unsafe { df_config_normalize(input.as_ptr()) }.is_null());
        assert!(unsafe { df_config_normalize(std::ptr::null()) }.is_null());
    }
}
