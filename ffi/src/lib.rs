//! The C interface the Mac app calls the core through; `include/deepfield_core.h` declares it.
//! Built as a static library (`scripts/build-core.sh`) that the Swift package links.

use std::ffi::{c_char, CStr, CString};

use deepfield_core::config::WallpaperConfig;

/// Borrows a C string as UTF-8; None for NULL or invalid text.
unsafe fn arg<'a>(s: *const c_char) -> Option<&'a str> {
    if s.is_null() {
        return None;
    }
    CStr::from_ptr(s).to_str().ok()
}

/// Hands a string to the caller, who frees it with `df_string_free`.
fn out(s: Option<String>) -> *mut c_char {
    s.and_then(|s| CString::new(s).ok()).map_or(std::ptr::null_mut(), CString::into_raw)
}

#[no_mangle]
pub extern "C" fn df_core_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast()
}

/// # Safety
/// `config_json` is NULL or a NUL-terminated string that lives for the call.
#[no_mangle]
pub unsafe extern "C" fn df_config_normalize(config_json: *const c_char) -> *mut c_char {
    out(arg(config_json).and_then(normalize))
}

/// # Safety
/// `s` is NULL or a string this library returned, freed once.
#[no_mangle]
pub unsafe extern "C" fn df_string_free(s: *mut c_char) {
    if !s.is_null() {
        drop(CString::from_raw(s));
    }
}

fn normalize(json: &str) -> Option<String> {
    serde_json::to_string(&WallpaperConfig::decode(json)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn bad_input_is_null() {
        let input = CString::new("not json").unwrap();
        assert!(unsafe { df_config_normalize(input.as_ptr()) }.is_null());
        assert!(unsafe { df_config_normalize(std::ptr::null()) }.is_null());
    }
}
