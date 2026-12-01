//! The event schedule's questions the Mac asks outside of frames: every kind by name, whether
//! Show Me's event could be seen now, and when each kind fires (`--list-events`). Rare calls, so
//! answers cross as JSON; the config comes in as a `df_config_new` handle.

use std::ffi::c_char;

use deepfield_core::config::WallpaperConfig;
use deepfield_core::events::{EventSchedule, NAMED};
use deepfield_core::sky_cover::hidden_reason;
use serde_json::json;

use crate::guard::guard;
use crate::out;

/// Every event kind by name, as JSON [{"name", "id", "scene": a SceneKind raw value or null for
/// the shared sky events}]. The caller frees it with df_string_free.
#[no_mangle]
pub extern "C" fn df_event_kinds() -> *mut c_char {
    guard("df_event_kinds", || {
        let list: Vec<_> = NAMED
            .iter()
            .map(|(name, k, scene)| json!({ "name": name, "id": k.id, "scene": scene.map(|s| s.raw()) }))
            .collect();
        out(serde_json::to_string(&list).ok())
    })
}

/// Why event kind `id`, started at `t`, couldn't be seen on a screen of any of `aspects`, or NULL
/// if it could (or for kinds that are always drawn). NULL is also the failure value (an unknown
/// `id`, a NULL config, `aspects` NULL with a count); `*ok`, if `ok` isn't NULL, tells them apart:
/// true when the question was answered.
///
/// # Safety
/// `config` is NULL or a live `df_config_new` handle; `aspects` holds `aspect_count` items or is
/// NULL; `ok` is NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn df_event_hidden_reason(id: u64, config: *const WallpaperConfig, aspects: *const f64,
                                                aspect_count: usize, t: f64, ok: *mut bool) -> *mut c_char {
    guard("df_event_hidden_reason", || {
        if !ok.is_null() {
            *ok = false;
        }
        let Some(kind) = NAMED.iter().map(|n| n.1).find(|k| k.id == id) else { return std::ptr::null_mut() };
        let Some(c) = crate::config(config) else { return std::ptr::null_mut() };
        let aspects = match (aspects.is_null(), aspect_count) {
            (_, 0) => &[][..],
            (true, _) => return std::ptr::null_mut(),
            (false, n) => std::slice::from_raw_parts(aspects, n),
        };
        // set only after the answer exists, so a panic in hidden_reason leaves ok false
        let reason = out(hidden_reason(kind, c, aspects, t));
        if !ok.is_null() {
            *ok = true;
        }
        reason
    })
}

/// When each event kind starts in the first `minutes` with schedule `seed`, as JSON
/// [[id, name, [start seconds]]]; NULL for a NULL handle.
///
/// # Safety
/// `config` is NULL or a live `df_config_new` handle.
#[no_mangle]
pub unsafe extern "C" fn df_events_list(seed: u64, minutes: f64, config: *const WallpaperConfig) -> *mut c_char {
    guard("df_events_list", || {
        let Some(c) = crate::config(config) else { return std::ptr::null_mut() };
        out(serde_json::to_string(&EventSchedule::new(seed).list(minutes, c)).ok())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Handle;

    #[test]
    fn hidden_reason_tells_failure_from_visible() {
        let id = NAMED[0].1.id;
        let cfg = Handle::of_json(r#"{"scene":"galaxy"}"#);
        let aspects = [1.5f64];
        unsafe {
            let mut ok = true;
            // no config
            assert!(df_event_hidden_reason(id, std::ptr::null(), aspects.as_ptr(), 1, 0.0, &mut ok).is_null());
            assert!(!ok);
            // an unknown kind
            assert!(df_event_hidden_reason(u64::MAX, cfg.ptr(), aspects.as_ptr(), 1, 0.0, &mut ok).is_null());
            assert!(!ok);
            // aspects missing but counted
            assert!(df_event_hidden_reason(id, cfg.ptr(), std::ptr::null(), 2, 0.0, &mut ok).is_null());
            assert!(!ok);
            // a valid question is answered, hidden or not
            let r = df_event_hidden_reason(id, cfg.ptr(), aspects.as_ptr(), 1, 0.0, &mut ok);
            assert!(ok);
            crate::df_string_free(r);
            // `ok` may be NULL
            crate::df_string_free(df_event_hidden_reason(id, cfg.ptr(), std::ptr::null(), 0, 0.0, std::ptr::null_mut()));
        }
    }

    #[test]
    fn events_list_needs_a_config() {
        let cfg = Handle::of_json(r#"{"scene":"galaxy"}"#);
        unsafe {
            assert!(df_events_list(1, 60.0, std::ptr::null()).is_null());
            let s = df_events_list(1, 60.0, cfg.ptr());
            assert!(!s.is_null());
            crate::df_string_free(s);
        }
    }
}
