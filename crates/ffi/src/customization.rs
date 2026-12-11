//! Which saved settings belong to which scene, for the Mac (deepfield_core::customization): the
//! per-scene Reset, the settings a look depends on, and those a scene's still can't show.
//! Configs come in as `df_config_new` handles and go out as JSON.

use std::ffi::c_char;

use deepfield_core::config::{SceneKind, WallpaperConfig};
use deepfield_core::customization::{is_customized, resetting_scene, scene_keys, unused_in_stills, visible_settings};
use serde_json::json;

use crate::guard::guard;
use crate::{arg, out};

unsafe fn kind(scene: *const c_char) -> Option<SceneKind> {
    arg(scene).and_then(SceneKind::from_raw)
}

/// `config` with `scene`'s own settings back at their defaults; NULL for a NULL handle or no
/// such scene.
///
/// # Safety
/// `config` is NULL or a live `df_config_new` handle; `scene` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_scene_reset(config: *const WallpaperConfig, scene: *const c_char) -> *mut c_char {
    guard("df_scene_reset", || {
        let (Some(c), Some(k)) = (crate::config(config), kind(scene)) else { return std::ptr::null_mut() };
        out(serde_json::to_string(&resetting_scene(c, k)).ok())
    })
}

/// Whether any of `scene`'s own settings differ from their defaults: 1 yes, 0 no, -1 for a NULL
/// handle or no such scene.
///
/// # Safety
/// `config` is NULL or a live `df_config_new` handle; `scene` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_scene_customized(config: *const WallpaperConfig, scene: *const c_char) -> i32 {
    guard("df_scene_customized", || {
        match (crate::config(config), kind(scene)) {
            (Some(c), Some(k)) => is_customized(c, k) as i32,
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
/// equal ones look the same. NULL for a NULL handle.
///
/// # Safety
/// `config` is NULL or a live `df_config_new` handle.
#[no_mangle]
pub unsafe extern "C" fn df_visible_settings(config: *const WallpaperConfig) -> *mut c_char {
    guard("df_visible_settings", || out(crate::config(config).and_then(|c| serde_json::to_string(&visible_settings(c)).ok())))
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

/// For each scene in `scenes` (a JSON array of raw names), the tilt and image settings `config`
/// has once switched to it (`set_scene`), as JSON {scene: {"tilt", "image"}}. The gallery's
/// stills ask for every scene at once, rather than sending the whole config over once per scene.
/// NULL for a NULL handle, a list that doesn't parse or an unknown scene.
///
/// # Safety
/// `config` is NULL or a live `df_config_new` handle; `scenes` is NULL or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_scene_switches(config: *const WallpaperConfig, scenes: *const c_char) -> *mut c_char {
    guard("df_scene_switches", || {
        let names = arg(scenes).and_then(|s| serde_json::from_str::<Vec<String>>(s).ok());
        let (Some(c), Some(names)) = (crate::config(config), names) else { return std::ptr::null_mut() };
        let mut looks = serde_json::Map::new();
        for name in names {
            let Some(k) = SceneKind::from_raw(&name) else { return std::ptr::null_mut() };
            let mut switched = c.clone();
            switched.set_scene(k);
            looks.insert(name, json!({ "tilt": switched.tilt, "image": switched.image() }));
        }
        out(serde_json::to_string(&looks).ok())
    })
}

#[cfg(test)]
mod tests {
    use std::ffi::{CStr, CString};

    use super::*;
    use crate::tests::Handle;

    fn take(s: *mut c_char) -> Option<serde_json::Value> {
        (!s.is_null()).then(|| {
            let text = unsafe { CStr::from_ptr(s) }.to_str().unwrap().to_owned();
            unsafe { crate::df_string_free(s) };
            serde_json::from_str(&text).unwrap()
        })
    }

    #[test]
    fn scene_switches_match_set_scene() {
        // a comet with its own image settings, and a tilt parked for the black hole
        let mut c = WallpaperConfig::default();
        c.set_scene(SceneKind::BlackHole);
        c.tilt = 33.0;
        c.set_scene(SceneKind::Comet);
        c.set_has_own_image(true);
        c.bloom = 2.0;
        let h = Handle::new(&c);
        let scenes = CString::new(r#"["comet", "blackHole", "galaxy"]"#).unwrap();
        let got = take(unsafe { df_scene_switches(h.ptr(), scenes.as_ptr()) }).unwrap();
        assert_eq!(got.as_object().unwrap().len(), 3);
        for k in [SceneKind::Comet, SceneKind::BlackHole, SceneKind::Galaxy] {
            let mut want = c.clone();
            want.set_scene(k);
            assert_eq!(got[k.raw()], json!({ "tilt": want.tilt, "image": want.image() }), "{}", k.raw());
        }
        assert_eq!(got["blackHole"]["tilt"], 33.0);
        assert_eq!(got["comet"]["image"]["bloom"], 2.0);
        assert_ne!(got["galaxy"]["image"]["bloom"], 2.0);

        let unknown = CString::new(r#"["comet", "noSuchScene"]"#).unwrap();
        let bad = CString::new("not json").unwrap();
        assert!(take(unsafe { df_scene_switches(h.ptr(), unknown.as_ptr()) }).is_none());
        assert!(take(unsafe { df_scene_switches(h.ptr(), bad.as_ptr()) }).is_none());
        assert!(take(unsafe { df_scene_switches(h.ptr(), std::ptr::null()) }).is_none());
        assert!(take(unsafe { df_scene_switches(std::ptr::null(), scenes.as_ptr()) }).is_none());
    }
}
