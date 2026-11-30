//! Still plans for the Mac: the phone export's (deepfield_core::phone) and the lock screen
//! still's (deepfield_core::still). Configs and plans cross as JSON; rendering, encoding and
//! setting the pictures stay in Swift.

use std::ffi::c_char;

use deepfield_core::config::WallpaperConfig;
use deepfield_core::phone::{self, MobileOptions, PHONES};
use deepfield_core::still::{self, StillPlan};
use serde_json::json;

use crate::{arg, out};

/// A config the app holds in memory, read as is (not through the migrating saved-config loader).
fn live_config(json: *const c_char) -> Option<WallpaperConfig> {
    serde_json::from_str(unsafe { arg(json) }?).ok()
}

/// The phone models, as JSON [{"key", "name", "width", "height"}].
#[no_mangle]
pub extern "C" fn df_phone_models() -> *mut c_char {
    out(serde_json::to_string(&PHONES).ok())
}

/// A phone side as the export takes it, in its range.
#[no_mangle]
pub extern "C" fn df_phone_clamped_side(v: i64) -> i64 {
    v.clamp(phone::SIZE_RANGE.0 as i64, phone::SIZE_RANGE.1 as i64)
}

/// The phone export's cell size when it's automatic, for a desktop cell size.
#[no_mangle]
pub extern "C" fn df_phone_auto_pixel_size(desktop: i64) -> i64 {
    MobileOptions::auto_pixel_size(desktop)
}

/// The phone export's plan for `config` and `options` (MobileOptions' JSON), as JSON {"config",
/// "width", "height", "factor", "nearest", "stillTime", "loop": {"duration", "fps", "fade",
/// "speed"}, "baseName"}; NULL if either doesn't parse.
///
/// # Safety
/// Both are NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_phone_plan(config: *const c_char, options: *const c_char) -> *mut c_char {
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
}

/// Moves the `len` bytes of 4-byte pixels at `a` (rows `width` wide, color in the first three
/// bytes) towards `b` by `weight`, in place: cell by cell when `cells`, else a cross-fade.
///
/// # Safety
/// `a` is writable and `b` readable for `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn df_phone_dissolve(a: *mut u8, b: *const u8, len: usize, width: u32, weight: f64, cells: bool) {
    if a.is_null() || b.is_null() || width == 0 {
        return;
    }
    let (a, b) = (std::slice::from_raw_parts_mut(a, len), std::slice::from_raw_parts(b, len));
    phone::dissolve(a, b, width, weight, cells);
}

/// What the lock screen still of `config` depends on, as a config's JSON; equal looks need no
/// new still. NULL if it doesn't parse.
///
/// # Safety
/// `config` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_lock_still_look(config: *const c_char) -> *mut c_char {
    out(live_config(config).and_then(|c| serde_json::to_string(&still::look(&c)).ok()))
}

/// The moment the lock screen still shows (also a render's default time); NaN if the config
/// doesn't parse.
///
/// # Safety
/// `config` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_lock_still_time(config: *const c_char) -> f64 {
    live_config(config).map_or(f64::NAN, |c| still::representative_time(&c))
}

/// How to render the lock screen still for a `width` x `height` screen, as JSON {"config",
/// "time", "factor", "nearest"}; NULL if the config doesn't parse.
///
/// # Safety
/// `config` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_lock_still_plan(config: *const c_char, width: u32, height: u32) -> *mut c_char {
    let Some(c) = live_config(config) else { return std::ptr::null_mut() };
    let p = StillPlan::new(&c, width, height);
    out(serde_json::to_string(&json!({ "config": p.config, "time": p.time, "factor": p.factor, "nearest": p.nearest }))
        .ok())
}
