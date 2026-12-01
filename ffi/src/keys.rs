//! The command line's settings by key for the Mac (deepfield_core::keys), for what the Mac still
//! does itself: listing keys, applying `KEY=VALUE` in its dev checks, and printing JSON and
//! numbers. The verbs themselves are the core's (ffi/src/cli.rs). Configs cross as their saved
//! JSON, read as is (serde, not the migrating saved-config loader); a call that can fail returns a
//! JSON object with "error" holding the message to print.

use std::ffi::c_char;

use deepfield_core::config::WallpaperConfig;
use deepfield_core::keys;
use serde_json::{json, Value};

use crate::guard::guard;
use crate::presets::live_config;
use crate::{arg, out};

fn value(json: *const c_char) -> Option<Value> {
    serde_json::from_str(unsafe { arg(json) }?).ok()
}

fn strings(json: *const c_char) -> Option<Vec<String>> {
    value(json)?.as_array()?.iter().map(|v| v.as_str().map(str::to_string)).collect()
}

/// `{"config": ..., "warnings": [...]}`, the config through text so its 32-bit colors stay short.
fn changed(r: Result<(WallpaperConfig, Vec<String>), String>) -> Option<String> {
    match r {
        Ok((c, warnings)) => {
            Some(format!("{{\"config\":{},\"warnings\":{}}}", serde_json::to_string(&c).ok()?, json!(warnings)))
        }
        Err(e) => Some(json!({ "error": e }).to_string()),
    }
}

/// The keys `deepfield keys` lists, as a JSON list: every one with `all`, otherwise the
/// config's scene's own and the image settings.
///
/// # Safety
/// `config` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_keys_names(config: *const c_char, all: bool) -> *mut c_char {
    guard("df_keys_names", || out(live_config(config).map(|c| json!(keys::listed_keys(&c, all)).to_string())))
}

/// A JSON value printed the way the command line prints JSON.
///
/// # Safety
/// `value_json` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_keys_json(value_json: *const c_char, pretty: bool) -> *mut c_char {
    guard("df_keys_json", || out(value(value_json).map(|v| keys::json(&v, pretty))))
}

/// A number for people: whole numbers without a decimal point.
#[no_mangle]
pub extern "C" fn df_keys_number(x: f64) -> *mut c_char {
    guard("df_keys_number", || out(Some(keys::number(x))))
}

/// The config with `KEY=VALUE` arguments (a JSON list of strings) applied: `{"config",
/// "warnings"}` or `{"error"}`. `listed_only` limits `scene=` to the listed scenes.
///
/// # Safety
/// Both are NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_keys_apply(config: *const c_char, args_json: *const c_char, listed_only: bool) -> *mut c_char {
    guard("df_keys_apply", || {
        let (Some(c), Some(args)) = (live_config(config), strings(args_json)) else { return std::ptr::null_mut() };
        out(changed(keys::assignments(&args).and_then(|list| keys::apply(&list, &c, listed_only))))
    })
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
        let (bloom, bloomz) = (text(r#"["bloom=0.5"]"#), text(r#"["bloomz=1"]"#));

        let ok = call(|| unsafe { df_keys_apply(config.as_ptr(), bloom.as_ptr(), true) }).unwrap();
        assert_eq!(ok["config"]["bloom"], 0.5);
        assert_eq!(ok["warnings"], json!([]));

        let bad = call(|| unsafe { df_keys_apply(config.as_ptr(), bloomz.as_ptr(), true) }).unwrap();
        assert!(bad["error"].as_str().unwrap().contains("did you mean bloom"));
        assert!(bad.get("config").is_none());

        // input that isn't the expected JSON is NULL, not an error to print
        let (junk, empty) = (text("not json"), text("[]"));
        assert!(call(|| unsafe { df_keys_apply(junk.as_ptr(), empty.as_ptr(), true) }).is_none());
        assert!(call(|| unsafe { df_keys_names(junk.as_ptr(), true) }).is_none());
    }
}
