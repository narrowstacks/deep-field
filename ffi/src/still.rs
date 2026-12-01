//! Still plans for the Mac: the phone export's (deepfield_core::phone) and the lock screen
//! still's (deepfield_core::still). Configs and plans cross as JSON; rendering, encoding and
//! setting the pictures stay in Swift.

use std::ffi::c_char;

use deepfield_core::config::WallpaperConfig;
use deepfield_core::phone::{self, MobileOptions, PHONES};
use deepfield_core::still::{self, StillPlan};
use serde_json::json;

use crate::guard::{guard, guard_or};
use crate::{arg, out};

/// A config the app holds in memory, read as is (not through the migrating saved-config loader).
fn live_config(json: *const c_char) -> Option<WallpaperConfig> {
    serde_json::from_str(unsafe { arg(json) }?).ok()
}

/// The phone models, as JSON [{"key", "name", "width", "height"}].
#[no_mangle]
pub extern "C" fn df_phone_models() -> *mut c_char {
    guard("df_phone_models", || out(serde_json::to_string(&PHONES).ok()))
}

/// A phone side as the export takes it, in its range.
#[no_mangle]
pub extern "C" fn df_phone_clamped_side(v: i64) -> i64 {
    guard_or("df_phone_clamped_side", phone::SIZE_RANGE.0 as i64, || {
        v.clamp(phone::SIZE_RANGE.0 as i64, phone::SIZE_RANGE.1 as i64)
    })
}

/// The phone export's cell size when it's automatic, for a desktop cell size.
#[no_mangle]
pub extern "C" fn df_phone_auto_pixel_size(desktop: i64) -> i64 {
    guard_or("df_phone_auto_pixel_size", desktop, || MobileOptions::auto_pixel_size(desktop))
}

/// The phone export's plan for `config` and `options` (MobileOptions' JSON), as JSON {"config",
/// "width", "height", "factor", "nearest", "stillTime", "loop": {"duration", "fps", "fade",
/// "speed"}, "baseName"}; NULL if either doesn't parse.
///
/// # Safety
/// Both are NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_phone_plan(config: *const c_char, options: *const c_char) -> *mut c_char {
    guard("df_phone_plan", || {
        let Some(c) = live_config(config) else { return std::ptr::null_mut() };
        let Some(o) = arg(options).and_then(|j| serde_json::from_str::<MobileOptions>(j).ok()) else {
            return std::ptr::null_mut();
        };
        let p = phone::plan(&c, &o);
        out(serde_json::to_string(&json!({
            "config": p.config, "width": p.width, "height": p.height, "factor": p.factor, "nearest": p.nearest,
            "stillTime": p.still_time, "loop": p.loop_, "baseName": phone::base_name(&p),
        }))
        .ok())
    })
}

/// Moves the `len` bytes of 4-byte pixels at `a` (rows `width` wide, color in the first three
/// bytes) towards `b` by `weight`, in place: cell by cell when `cells`, else a cross-fade.
///
/// # Safety
/// `a` is writable and `b` readable for `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn df_phone_dissolve(a: *mut u8, b: *const u8, len: usize, width: u32, weight: f64, cells: bool) {
    guard("df_phone_dissolve", || {
        if a.is_null() || b.is_null() || width == 0 {
            return;
        }
        let (a, b) = (std::slice::from_raw_parts_mut(a, len), std::slice::from_raw_parts(b, len));
        phone::dissolve(a, b, width, weight, cells);
    })
}

/// What the lock screen still of `config` depends on, as a config's JSON; equal looks need no
/// new still. NULL if it doesn't parse.
///
/// # Safety
/// `config` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_lock_still_look(config: *const c_char) -> *mut c_char {
    guard("df_lock_still_look", || out(live_config(config).and_then(|c| serde_json::to_string(&still::look(&c)).ok())))
}

/// The moment the lock screen still shows (also a render's default time); NaN if the config
/// doesn't parse.
///
/// # Safety
/// `config` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_lock_still_time(config: *const c_char) -> f64 {
    guard("df_lock_still_time", || live_config(config).map_or(f64::NAN, |c| still::representative_time(&c)))
}

/// How to render the lock screen still for a `width` x `height` screen, as JSON {"config",
/// "time", "factor", "nearest"}; NULL if the config doesn't parse.
///
/// # Safety
/// `config` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_lock_still_plan(config: *const c_char, width: u32, height: u32) -> *mut c_char {
    guard("df_lock_still_plan", || {
        let Some(c) = live_config(config) else { return std::ptr::null_mut() };
        let p = StillPlan::new(&c, width, height);
        out(serde_json::to_string(&json!({ "config": p.config, "time": p.time, "factor": p.factor, "nearest": p.nearest }))
            .ok())
    })
}

#[cfg(test)]
mod tests {
    use std::ffi::{CStr, CString};

    use super::*;

    fn take(s: *mut c_char) -> Option<serde_json::Value> {
        (!s.is_null()).then(|| {
            let text = unsafe { CStr::from_ptr(s) }.to_str().unwrap().to_owned();
            unsafe { crate::df_string_free(s) };
            serde_json::from_str(&text).unwrap()
        })
    }

    fn config(scene: &str) -> CString {
        let mut c = WallpaperConfig::default();
        c.set_scene(deepfield_core::config::SceneKind::from_raw(scene).unwrap());
        CString::new(serde_json::to_string(&c).unwrap()).unwrap()
    }

    #[test]
    fn plans_carry_the_keys_swift_decodes() {
        let models = take(df_phone_models()).unwrap();
        assert_eq!(models.as_array().unwrap().len(), PHONES.len());
        assert_eq!(models[0], json!({ "key": "17-pro-max", "name": PHONES[0].name, "width": 1320, "height": 2868 }));

        let c = config("pulsar");
        let o = CString::new(r#"{"width": 1179, "height": 2556, "smooth": false, "pixelSize": 0,
                                "framing": {"zoom": 1.2, "shift": 0.1}, "motionSpeed": 2}"#).unwrap();
        let p = take(unsafe { df_phone_plan(c.as_ptr(), o.as_ptr()) }).unwrap();
        for key in ["config", "width", "height", "factor", "nearest", "stillTime", "loop", "baseName"] {
            assert!(p.get(key).is_some(), "plan has no {key}");
        }
        for key in ["duration", "fps", "fade", "speed"] {
            assert!(p["loop"].get(key).is_some(), "loop has no {key}");
        }
        assert_eq!(p["baseName"], "Deep Field Pulsar 1179x2556");
        assert_eq!(p["config"]["phoneFraming"]["zoom"], 1.2);
        assert_eq!(p["nearest"], true);

        let l = take(unsafe { df_lock_still_plan(c.as_ptr(), 1720, 720) }).unwrap();
        for key in ["config", "time", "factor", "nearest"] {
            assert!(l.get(key).is_some(), "lock plan has no {key}");
        }
        assert!(take(unsafe { df_lock_still_look(c.as_ptr()) }).unwrap().get("scene").is_some());
        assert_eq!(unsafe { df_lock_still_time(c.as_ptr()) }, 20.0 * WallpaperConfig::default().pulsar_period);
    }

    #[test]
    fn bad_input_is_null_or_nan() {
        let bad = CString::new("not json").unwrap();
        let c = config("galaxy");
        assert!(take(unsafe { df_phone_plan(c.as_ptr(), bad.as_ptr()) }).is_none());
        assert!(take(unsafe { df_phone_plan(bad.as_ptr(), c.as_ptr()) }).is_none());
        assert!(take(unsafe { df_lock_still_look(std::ptr::null()) }).is_none());
        assert!(take(unsafe { df_lock_still_plan(bad.as_ptr(), 10, 10) }).is_none());
        assert!(unsafe { df_lock_still_time(bad.as_ptr()) }.is_nan());
    }

    #[test]
    fn dissolve_guards_and_works_in_place() {
        let mut a = vec![0u8; 8 * 8 * 4];
        let b = vec![200u8; 8 * 8 * 4];
        unsafe {
            df_phone_dissolve(std::ptr::null_mut(), b.as_ptr(), b.len(), 8, 1.0, true);
            df_phone_dissolve(a.as_mut_ptr(), std::ptr::null(), a.len(), 8, 1.0, true);
            df_phone_dissolve(a.as_mut_ptr(), b.as_ptr(), a.len(), 0, 1.0, true);
        }
        assert!(a.iter().all(|&v| v == 0), "a guarded call changed the pixels");
        unsafe { df_phone_dissolve(a.as_mut_ptr(), b.as_ptr(), a.len(), 8, 0.5, false) };
        assert!(a.iter().all(|&v| v == 100), "a half cross-fade");
    }

    #[test]
    fn sides_and_cells() {
        assert_eq!(df_phone_clamped_side(-5), 320);
        assert_eq!(df_phone_clamped_side(1179), 1179);
        assert_eq!(df_phone_clamped_side(9000), 4096);
        assert_eq!(df_phone_auto_pixel_size(3), 4);
        assert_eq!(df_phone_auto_pixel_size(0), 2);
    }
}
