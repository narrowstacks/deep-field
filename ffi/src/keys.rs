//! The command line's settings by key for the Mac (deepfield_core::keys). Configs cross as their
//! saved JSON, read as is (serde, not the migrating saved-config loader); a call that can fail
//! returns a JSON object with "error" holding the message to print.

use std::ffi::c_char;
use std::path::Path;

use deepfield_core::config::{SceneKind, WallpaperConfig};
use deepfield_core::keys;
use deepfield_core::presets::UserPreset;
use serde_json::{json, Value};

use crate::presets::{live_config, preset_value};
use crate::{arg, out};

fn value(json: *const c_char) -> Option<Value> {
    serde_json::from_str(unsafe { arg(json) }?).ok()
}

fn strings(json: *const c_char) -> Option<Vec<String>> {
    value(json)?.as_array()?.iter().map(|v| v.as_str().map(str::to_string)).collect()
}

fn error(message: String) -> Option<String> {
    Some(json!({ "error": message }).to_string())
}

/// `{"config": ..., "warnings": [...]}`, the config through text so its 32-bit colors stay short.
fn changed(r: Result<(WallpaperConfig, Vec<String>), String>) -> Option<String> {
    match r {
        Ok((c, warnings)) => {
            Some(format!("{{\"config\":{},\"warnings\":{}}}", serde_json::to_string(&c).ok()?, json!(warnings)))
        }
        Err(e) => error(e),
    }
}

/// Every setting, as a JSON object; `internal` adds the per-scene storage the scene switch manages.
///
/// # Safety
/// `config` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_keys_settings(config: *const c_char, internal: bool) -> *mut c_char {
    out(live_config(config).map(|c| Value::Object(keys::settings(&c, internal)).to_string()))
}

/// `{"values": [[key, value], ...]}` for `keys` (a JSON list of strings), in order, or the
/// error for the first unknown one.
///
/// # Safety
/// Both are NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_keys_get(config: *const c_char, keys_json: *const c_char) -> *mut c_char {
    let (Some(c), Some(list)) = (live_config(config), strings(keys_json)) else { return std::ptr::null_mut() };
    out(match keys::get(&c, &list) {
        Ok(values) => Some(json!({ "values": values.into_iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>() }).to_string()),
        Err(e) => error(e),
    })
}

/// The keys `deepfield keys` lists, as a JSON list: every one with `all`, otherwise the
/// config's scene's own and the image settings.
///
/// # Safety
/// `config` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_keys_names(config: *const c_char, all: bool) -> *mut c_char {
    out(live_config(config).map(|c| json!(keys::listed_keys(&c, all)).to_string()))
}

/// `[{"key", "value", "type"}, ...]` for the `keys` listing, leaving out keys the config lacks.
///
/// # Safety
/// Both are NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_keys_rows(config: *const c_char, keys_json: *const c_char) -> *mut c_char {
    let (Some(c), Some(list)) = (live_config(config), strings(keys_json)) else { return std::ptr::null_mut() };
    let rows: Vec<Value> = keys::rows(&c, &list).into_iter().map(|r| json!({ "key": r.key, "value": r.value, "type": r.kind })).collect();
    out(Some(Value::Array(rows).to_string()))
}

/// A JSON value as `get` prints one: colors as hex, scalars bare, the rest compact JSON.
///
/// # Safety
/// `value_json` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_keys_display(value_json: *const c_char) -> *mut c_char {
    out(value(value_json).map(|v| keys::display(&v)))
}

/// A JSON value printed the way the command line prints JSON.
///
/// # Safety
/// `value_json` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_keys_json(value_json: *const c_char, pretty: bool) -> *mut c_char {
    out(value(value_json).map(|v| keys::json(&v, pretty)))
}

/// A number for people: whole numbers without a decimal point.
#[no_mangle]
pub extern "C" fn df_keys_number(x: f64) -> *mut c_char {
    out(Some(keys::number(x)))
}

/// The config with `KEY=VALUE` arguments (a JSON list of strings) applied: `{"config",
/// "warnings"}` or `{"error"}`. `listed_only` limits `scene=` to the listed scenes.
///
/// # Safety
/// Both are NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_keys_apply(config: *const c_char, args_json: *const c_char, listed_only: bool) -> *mut c_char {
    let (Some(c), Some(args)) = (live_config(config), strings(args_json)) else { return std::ptr::null_mut() };
    out(changed(keys::assignments(&args).and_then(|list| keys::apply(&list, &c, listed_only))))
}

/// The config with saved-format values (a JSON object of key to value) applied, as
/// `df_keys_apply` does.
///
/// # Safety
/// Both are NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_keys_apply_values(config: *const c_char, values_json: *const c_char,
                                              listed_only: bool) -> *mut c_char {
    let (Some(c), Some(values)) = (live_config(config), value(values_json).and_then(|v| v.as_object().cloned())) else {
        return std::ptr::null_mut();
    };
    out(changed(keys::apply_values(&values, &c, listed_only)))
}

/// The config with `keys` (a JSON list of strings) put back to their defaults: `{"config",
/// "warnings"}` or `{"error"}`.
///
/// # Safety
/// Both are NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_keys_reset(config: *const c_char, keys_json: *const c_char) -> *mut c_char {
    let (Some(c), Some(list)) = (live_config(config), strings(keys_json)) else { return std::ptr::null_mut() };
    out(changed(keys::reset(&list, &c).map(|c| (c, vec![]))))
}

/// `{"scene": raw}` for a scene name ("ringed planet", "random", ...) or `{"error"}`. `current`
/// is NULL or the scene `random` avoids.
///
/// # Safety
/// `name` is a NUL-terminated string; `current` is NULL or one.
#[no_mangle]
pub unsafe extern "C" fn df_keys_scene_named(name: *const c_char, listed_only: bool, current: *const c_char) -> *mut c_char {
    let Some(name) = arg(name) else { return std::ptr::null_mut() };
    let current = arg(current).and_then(SceneKind::from_raw);
    out(match keys::scene_named(name, listed_only, current) {
        Ok(k) => Some(json!({ "scene": k.raw() }).to_string()),
        Err(e) => error(e),
    })
}

/// The config with the preset called `name` applied: a `.deepfield` file at `path` (`name`
/// resolved against the working folder), one of `saved` (the user's presets, a JSON list), a
/// palette preset or one of the scene's color presets. `{"config", "warnings"}` or `{"error"}`.
///
/// # Safety
/// All four are NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_keys_apply_preset(config: *const c_char, name: *const c_char, path: *const c_char,
                                              saved_json: *const c_char) -> *mut c_char {
    let (Some(mut c), Some(name), Some(path), Some(saved)) =
        (live_config(config), arg(name), arg(path), value(saved_json).and_then(|v| v.as_array().cloned())) else { return std::ptr::null_mut() };
    let saved: Vec<UserPreset> = saved.into_iter().filter_map(preset_value).collect();
    out(changed(keys::apply_preset(name, Path::new(path), &saved, &mut c).map(|_| (c, vec![]))))
}

#[cfg(test)]
mod tests {
    use std::ffi::{CStr, CString};

    use super::*;

    fn call(f: impl FnOnce() -> *mut c_char) -> Option<Value> {
        let s = f();
        (!s.is_null()).then(|| {
            let text = unsafe { CStr::from_ptr(s) }.to_str().unwrap().to_owned();
            unsafe { crate::df_string_free(s) };
            serde_json::from_str(&text).unwrap()
        })
    }

    #[test]
    fn failures_come_back_as_an_error_and_bad_input_as_null() {
        let config = CString::new(serde_json::to_string(&WallpaperConfig::default()).unwrap()).unwrap();
        let text = |a: &str| CString::new(a).unwrap();
        let (bloom, bloomz, nosuch, comet) = (text(r#"["bloom=0.5"]"#), text(r#"["bloomz=1"]"#), text("nosuch"), text("Comet"));

        let ok = call(|| unsafe { df_keys_apply(config.as_ptr(), bloom.as_ptr(), true) }).unwrap();
        assert_eq!(ok["config"]["bloom"], 0.5);
        assert_eq!(ok["warnings"], json!([]));

        let bad = call(|| unsafe { df_keys_apply(config.as_ptr(), bloomz.as_ptr(), true) }).unwrap();
        assert!(bad["error"].as_str().unwrap().contains("did you mean bloom"));
        assert!(bad.get("config").is_none());

        let scene = call(|| unsafe { df_keys_scene_named(nosuch.as_ptr(), true, std::ptr::null()) }).unwrap();
        assert!(scene["error"].as_str().unwrap().starts_with("no scene called"));
        let found = call(|| unsafe { df_keys_scene_named(comet.as_ptr(), true, std::ptr::null()) }).unwrap();
        assert_eq!(found["scene"], "comet");

        // input that isn't the expected JSON is NULL, not an error to print
        let (junk, empty, object) = (text("not json"), text("[]"), text(r#"{"a":1}"#));
        assert!(call(|| unsafe { df_keys_apply(junk.as_ptr(), empty.as_ptr(), true) }).is_none());
        assert!(call(|| unsafe { df_keys_get(config.as_ptr(), object.as_ptr()) }).is_none());
    }
}
