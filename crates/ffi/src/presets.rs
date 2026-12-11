//! User presets for the Mac (deepfield_core::presets): applying one over the current settings,
//! whether the current settings are one, and the `.deepfield` file format both apps read and
//! write. The Mac keeps its list (UserDefaults, panels) and passes presets as JSON, the current
//! settings as a `df_config_new` handle.

use std::ffi::c_char;

use deepfield_core::config::WallpaperConfig;
use deepfield_core::presets::UserPreset;
use serde_json::{Map, Value};

use crate::guard::guard;
use crate::{arg, config, out};

/// A preset the app holds in memory, read as is: its config through serde, not the saved-config
/// loader, whose migrations would rewrite a color that happens to equal an old saved value. Read
/// straight into the struct, about five times as fast as through a `Value`: the menus compare
/// every preset on each settings change.
fn live_preset(json: *const c_char) -> Option<UserPreset> {
    serde_json::from_str(unsafe { arg(json) }?).ok()
}

pub(crate) fn preset_value(v: Value) -> Option<UserPreset> {
    let Value::Object(d) = v else { return None };
    Some(UserPreset {
        id: d.get("id")?.as_str()?.to_string(),
        name: d.get("name")?.as_str()?.to_string(),
        config: serde_json::from_value(d.get("config")?.clone()).ok()?,
        includes_place: d.get("includesPlace").and_then(Value::as_bool).unwrap_or(false),
    })
}

/// The config `preset` makes over `current`: its look, with the machine's own settings (frame
/// rate, lock screen) and, unless it includes it, Live Earth's place kept. NULL if the preset
/// doesn't parse or `current` is NULL.
///
/// # Safety
/// `preset` is a NUL-terminated string; `current` is NULL or a live `df_config_new` handle.
#[no_mangle]
pub unsafe extern "C" fn df_preset_apply(preset: *const c_char, current: *const WallpaperConfig) -> *mut c_char {
    guard("df_preset_apply", || {
        let (Some(p), Some(c)) = (live_preset(preset), config(current)) else { return std::ptr::null_mut() };
        out(serde_json::to_string(&p.applied(c)).ok())
    })
}

/// Whether `current` is `preset`'s look: 1 yes, 0 no, -1 if the preset doesn't parse or `current`
/// is NULL.
///
/// # Safety
/// `preset` is a NUL-terminated string; `current` is NULL or a live `df_config_new` handle.
#[no_mangle]
pub unsafe extern "C" fn df_preset_matches(preset: *const c_char, current: *const WallpaperConfig) -> i32 {
    guard("df_preset_matches", || {
        match (live_preset(preset), config(current)) {
            (Some(p), Some(c)) => p.matches(c) as i32,
            _ => -1,
        }
    })
}

/// A `.deepfield` file for `preset`. Without `include_place` it holds the default place.
///
/// # Safety
/// `preset` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_preset_file(preset: *const c_char, include_place: bool) -> *mut c_char {
    guard("df_preset_file", || out(live_preset(preset).map(|p| p.file_data(include_place))))
}

/// A preset read from a saved list entry or a `.deepfield` file's JSON object, through the
/// lenient saved-config loader, as JSON {"id", "name", "config", "includesPlace"}; NULL if it
/// isn't one.
///
/// # Safety
/// `json` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_preset_read(json: *const c_char) -> *mut c_char {
    guard("df_preset_read", || {
        let dict: Option<Map<String, Value>> = arg(json).and_then(|j| serde_json::from_str(j).ok());
        out(dict.and_then(|d| UserPreset::from_json(&d)).and_then(|p| serde_json::to_string(&p).ok()))
    })
}
