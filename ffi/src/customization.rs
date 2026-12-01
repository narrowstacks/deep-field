//! Which saved settings belong to which scene, for the Mac (deepfield_core::customization): the
//! per-scene Reset, the settings a look depends on, and those a scene's still can't show.
//! Configs cross as JSON, read as is (not through the migrating saved-config loader).

use std::ffi::c_char;

use deepfield_core::config::SceneKind;
use deepfield_core::customization::{is_customized, resetting_scene, scene_keys, unused_in_stills, visible_settings};
use serde_json::json;

use crate::guard::guard;
use crate::presets::live_config;
use crate::{arg, out};

unsafe fn kind(scene: *const c_char) -> Option<SceneKind> {
    arg(scene).and_then(SceneKind::from_raw)
}

/// `config` with `scene`'s own settings back at their defaults; NULL if either doesn't parse.
///
/// # Safety
/// Both are NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_scene_reset(config: *const c_char, scene: *const c_char) -> *mut c_char {
    guard("df_scene_reset", || {
        let (Some(c), Some(k)) = (live_config(config), kind(scene)) else { return std::ptr::null_mut() };
        out(serde_json::to_string(&resetting_scene(&c, k)).ok())
    })
}

/// Whether any of `scene`'s own settings differ from their defaults: 1 yes, 0 no, -1 if either
/// doesn't parse.
///
/// # Safety
/// Both are NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_scene_customized(config: *const c_char, scene: *const c_char) -> i32 {
    guard("df_scene_customized", || {
        match (live_config(config), kind(scene)) {
            (Some(c), Some(k)) => is_customized(&c, k) as i32,
            _ => -1,
        }
    })
}

/// `scene`'s own saved keys as a JSON array, its colors as "palette.<color>"; NULL for no such
/// scene.
///
/// # Safety
/// `scene` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_scene_keys(scene: *const c_char) -> *mut c_char {
    guard("df_scene_keys", || out(kind(scene).and_then(|k| serde_json::to_string(&scene_keys(k)).ok())))
}

/// The saved settings the active scene's look depends on, as a JSON object; two configs with
/// equal ones look the same. NULL if the config doesn't parse.
///
/// # Safety
/// `config` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_visible_settings(config: *const c_char) -> *mut c_char {
    guard("df_visible_settings", || {
        out(live_config(config).and_then(|c| serde_json::to_string(&visible_settings(&c)).ok()))
    })
}

/// The saved keys and palette colors a still of `scene` can't show, as JSON {"keys", "palette"};
/// NULL for no such scene.
///
/// # Safety
/// `scene` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_unused_in_stills(scene: *const c_char) -> *mut c_char {
    guard("df_unused_in_stills", || {
        out(kind(scene).and_then(|k| {
            let (keys, palette) = unused_in_stills(k);
            serde_json::to_string(&json!({ "keys": keys, "palette": palette })).ok()
        }))
    })
}
