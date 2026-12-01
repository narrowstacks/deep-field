//! The event schedule's questions the Mac asks outside of frames: every kind by name, whether
//! Show Me's event could be seen now, and when each kind fires (`--list-events`). Rare calls, so
//! data crosses as JSON.

use std::ffi::c_char;

use deepfield_core::config::WallpaperConfig;
use deepfield_core::events::{EventSchedule, NAMED};
use deepfield_core::sky_cover::hidden_reason;
use serde_json::json;

use crate::guard::guard;
use crate::{arg, out};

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
/// if it could (or for kinds that are always drawn). `config_json` is a config held in memory.
///
/// # Safety
/// `config_json` is a NUL-terminated string; `aspects` holds `aspect_count` items or is NULL.
#[no_mangle]
pub unsafe extern "C" fn df_event_hidden_reason(id: u64, config_json: *const c_char, aspects: *const f64,
                                                aspect_count: usize, t: f64) -> *mut c_char {
    guard("df_event_hidden_reason", || {
        let Some(kind) = NAMED.iter().map(|n| n.1).find(|k| k.id == id) else { return std::ptr::null_mut() };
        let Some(c) = arg(config_json).and_then(|j| serde_json::from_str::<WallpaperConfig>(j).ok()) else {
            return std::ptr::null_mut();
        };
        let aspects = if aspects.is_null() { &[][..] } else { std::slice::from_raw_parts(aspects, aspect_count) };
        out(hidden_reason(kind, &c, aspects, t))
    })
}

/// When each event kind starts in the first `minutes` with schedule `seed`, as JSON
/// [[id, name, [start seconds]]]; NULL if the config doesn't parse.
///
/// # Safety
/// `config_json` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_events_list(seed: u64, minutes: f64, config_json: *const c_char) -> *mut c_char {
    guard("df_events_list", || {
        let Some(c) = arg(config_json).and_then(|j| serde_json::from_str::<WallpaperConfig>(j).ok()) else {
            return std::ptr::null_mut();
        };
        out(serde_json::to_string(&EventSchedule::new(seed).list(minutes, &c)).ok())
    })
}
