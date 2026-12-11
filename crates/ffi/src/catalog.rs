//! The settings windows' words and named choices for the Mac (deepfield_core::catalog): titles,
//! blurbs and notes, the black hole merger's detections, the eclipse air presets, the welcome
//! guide's tweaks and the schedule's transitions. Configs come in as `df_config_new` handles and
//! go out as JSON.

use std::ffi::c_char;

use deepfield_core::catalog::{self, Detection};
use deepfield_core::config::WallpaperConfig;
use deepfield_core::scenes::eclipse::EclipseAirPreset;
use deepfield_core::sliders::{self, SLIDERS};
use deepfield_core::motion::Motion;
use deepfield_core::transition::TransitionStyle;
use deepfield_core::tweaks;
use serde_json::json;

use crate::guard::guard;
use crate::{arg, out};

fn config_out(c: &WallpaperConfig) -> *mut c_char {
    out(serde_json::to_string(c).ok())
}

/// The message `id` in the app's language (`deepfield_core::text`), filled in from `args_json`, a
/// JSON object of strings and numbers (NULL for none); NULL if the arguments don't read. An id the
/// files don't have answers itself, as it does in Rust.
///
/// # Safety
/// `id` and `args_json` are NULL or NUL-terminated strings that live for the call.
#[no_mangle]
pub unsafe extern "C" fn df_text(id: *const c_char, args_json: *const c_char) -> *mut c_char {
    guard("df_text", || out(text(id, args_json)))
}

/// `df_text`'s answer, or None for a NULL id or arguments that don't read.
unsafe fn text(id: *const c_char, args_json: *const c_char) -> Option<String> {
    let id = arg(id)?;
    if args_json.is_null() {
        return Some(deepfield_core::text::text(id).to_string());
    }
    let args: serde_json::Map<String, serde_json::Value> = serde_json::from_str(arg(args_json)?).ok()?;
    let mut list: Vec<(&str, deepfield_core::text::Arg)> = Vec::new();
    for (name, value) in &args {
        let v = match value {
            serde_json::Value::String(s) => deepfield_core::text::Arg::from(s),
            serde_json::Value::Number(n) => match n.as_i64() {
                Some(i) => deepfield_core::text::Arg::from(i),
                None => deepfield_core::text::Arg::from(n.as_f64()?),
            },
            _ => return None,
        };
        list.push((name, v));
    }
    Some(deepfield_core::text::format(id, &list))
}

/// The whole catalog as JSON (`deepfield_core::catalog::json`).
#[no_mangle]
pub extern "C" fn df_ui_catalog() -> *mut c_char {
    guard("df_ui_catalog", || out(Some(catalog::json().to_string())))
}

/// The note under the scene's own controls for a config, as JSON {"note": text or null}; NULL for
/// a NULL handle.
///
/// # Safety
/// `config` is NULL or a live `df_config_new` handle.
#[no_mangle]
pub unsafe extern "C" fn df_scene_note(config: *const WallpaperConfig) -> *mut c_char {
    guard("df_scene_note", || out(crate::config(config).map(|c| json!({ "note": catalog::scene_note(c) }).to_string())))
}

/// The named choice the config shows in `list` ("detection" or "air"), as JSON {"name": name or
/// null}; NULL for a NULL handle or a list that doesn't parse.
///
/// # Safety
/// `list` is a NUL-terminated string; `config` is NULL or a live `df_config_new` handle.
#[no_mangle]
pub unsafe extern "C" fn df_named_choice(list: *const c_char, config: *const WallpaperConfig) -> *mut c_char {
    guard("df_named_choice", || {
        let Some(c) = crate::config(config) else { return std::ptr::null_mut() };
        let name = match arg(list) {
            Some("detection") => Detection::current(c).map(|d| d.name),
            Some("air") => EclipseAirPreset::current(c).map(|p| p.name()),
            _ => return std::ptr::null_mut(),
        };
        out(Some(json!({ "name": name }).to_string()))
    })
}

/// The config with `list`'s choice `name` applied; NULL for a NULL handle, a list or name that
/// doesn't parse, or no such choice.
///
/// # Safety
/// `list` and `name` are NUL-terminated strings; `config` is NULL or a live `df_config_new` handle.
#[no_mangle]
pub unsafe extern "C" fn df_named_choice_apply(list: *const c_char, name: *const c_char,
                                               config: *const WallpaperConfig) -> *mut c_char {
    guard("df_named_choice_apply", || {
        let (Some(c), Some(name)) = (crate::config(config), arg(name)) else { return std::ptr::null_mut() };
        let mut c = c.clone();
        match arg(list) {
            Some("detection") => match Detection::ALL.iter().find(|d| d.name == name) {
                Some(d) => d.apply(&mut c),
                None => return std::ptr::null_mut(),
            },
            Some("air") => match EclipseAirPreset::ALL.iter().find(|p| p.name() == name) {
                Some(p) => p.apply(&mut c),
                None => return std::ptr::null_mut(),
            },
            _ => return std::ptr::null_mut(),
        }
        config_out(&c)
    })
}

/// The welcome guide's tweaks for `config`'s scene, as JSON {"tweaks": [{"id", "on"}],
/// "canUndo"}: canUndo is whether Undo All, back to `base`, would change anything. NULL if either
/// handle is NULL.
///
/// # Safety
/// Both are NULL or live `df_config_new` handles.
#[no_mangle]
pub unsafe extern "C" fn df_tweaks(config: *const WallpaperConfig, base: *const WallpaperConfig) -> *mut c_char {
    guard("df_tweaks", || {
        let (Some(c), Some(b)) = (crate::config(config), crate::config(base)) else { return std::ptr::null_mut() };
        let list: Vec<_> = tweaks::offered(c.scene).iter().map(|t| json!({ "id": t.id, "on": (t.is_on)(c) })).collect();
        out(Some(json!({ "tweaks": list, "canUndo": tweaks::undoing_all(c, b) != *c }).to_string()))
    })
}

/// `config` with tweak `id` turned on, or off back to `base`'s settings if it was on; NULL for a
/// NULL handle, an id that doesn't parse, or no such tweak.
///
/// # Safety
/// `id` is a NUL-terminated string; `config` and `base` are NULL or live `df_config_new` handles.
#[no_mangle]
pub unsafe extern "C" fn df_tweak_toggle(id: *const c_char, config: *const WallpaperConfig,
                                         base: *const WallpaperConfig) -> *mut c_char {
    guard("df_tweak_toggle", || {
        let (Some(c), Some(b), Some(id)) = (crate::config(config), crate::config(base), arg(id)) else {
            return std::ptr::null_mut();
        };
        let Some(t) = tweaks::ALL.iter().find(|t| t.id == id) else { return std::ptr::null_mut() };
        let mut c = c.clone();
        t.toggle(&mut c, b);
        config_out(&c)
    })
}

/// `config` with tweak `id` on, whether or not it was; NULL for a NULL handle, an id that doesn't
/// parse, or no such tweak.
///
/// # Safety
/// `id` is a NUL-terminated string; `config` is NULL or a live `df_config_new` handle.
#[no_mangle]
pub unsafe extern "C" fn df_tweak_apply(id: *const c_char, config: *const WallpaperConfig) -> *mut c_char {
    guard("df_tweak_apply", || {
        let (Some(c), Some(id)) = (crate::config(config), arg(id)) else { return std::ptr::null_mut() };
        let Some(t) = tweaks::ALL.iter().find(|t| t.id == id) else { return std::ptr::null_mut() };
        let mut c = c.clone();
        (t.apply)(&mut c);
        config_out(&c)
    })
}

/// `config` with every tweak's settings back at `base`'s; NULL if either handle is NULL.
///
/// # Safety
/// Both are NULL or live `df_config_new` handles.
#[no_mangle]
pub unsafe extern "C" fn df_tweaks_undo_all(config: *const WallpaperConfig, base: *const WallpaperConfig) -> *mut c_char {
    guard("df_tweaks_undo_all", || {
        let (Some(c), Some(b)) = (crate::config(config), crate::config(base)) else { return std::ptr::null_mut() };
        config_out(&tweaks::undoing_all(c, b))
    })
}

/// How slider `id`'s value `value` reads beside it; NULL for no such slider.
///
/// # Safety
/// `id` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_slider_text(id: *const c_char, value: f64) -> *mut c_char {
    guard("df_slider_text", || out(arg(id).and_then(|id| SLIDERS.iter().find(|s| s.id == id)).map(|s| s.text(value))))
}

/// The ids of the sliders the config hides, as a JSON array; NULL for a NULL handle.
///
/// # Safety
/// `config` is NULL or a live `df_config_new` handle.
#[no_mangle]
pub unsafe extern "C" fn df_sliders_hidden(config: *const WallpaperConfig) -> *mut c_char {
    guard("df_sliders_hidden", || out(crate::config(config).and_then(|c| serde_json::to_string(&sliders::hidden(c)).ok())))
}

/// The transition style a schedule switch draws for `style` (Random picks one of the others);
/// NULL for no such style.
///
/// # Safety
/// `style` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_transition_resolved(style: *const c_char) -> *mut c_char {
    guard("df_transition_resolved", || {
        out(arg(style).and_then(TransitionStyle::from_raw).map(|t| t.resolved().raw().to_string()))
    })
}

/// `df_transition_resolved`, calmed for reduced motion when `calm` (`Motion::transition_style`:
/// a style that moves the picture dissolves instead); NULL for no such style.
///
/// # Safety
/// `style` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_transition_for_motion(style: *const c_char, calm: bool) -> *mut c_char {
    guard("df_transition_for_motion", || {
        let motion = if calm { Motion { calm: true, ..Motion::FULL } } else { Motion::FULL };
        out(arg(style).and_then(TransitionStyle::from_raw).map(|t| motion.transition_style(t).raw().to_string()))
    })
}

#[cfg(test)]
mod tests {
    use std::ffi::{CStr, CString};

    use deepfield_core::config::SceneKind;
    use serde_json::Value;

    use super::*;
    use crate::tests::Handle;

    fn text(s: *mut c_char) -> Option<String> {
        (!s.is_null()).then(|| {
            let t = unsafe { CStr::from_ptr(s) }.to_str().unwrap().to_owned();
            unsafe { crate::df_string_free(s) };
            t
        })
    }

    fn cfg(c: &WallpaperConfig) -> Handle {
        Handle::new(c)
    }

    fn json_of(s: *mut c_char) -> Value {
        serde_json::from_str(&text(s).unwrap()).unwrap()
    }

    #[test]
    fn text_fills_in_arguments_and_refuses_bad_ones() {
        let plain = CString::new("customize-reset").unwrap();
        assert_eq!(text(unsafe { df_text(plain.as_ptr(), std::ptr::null()) }).unwrap(), "Reset");
        let id = CString::new("tray-pixels").unwrap();
        let args = CString::new(r#"{"size": 4}"#).unwrap();
        assert_eq!(text(unsafe { df_text(id.as_ptr(), args.as_ptr()) }).unwrap(), "4 px");
        let named = CString::new("customize-reset-scene").unwrap();
        let args = CString::new(r#"{"scene": "Pulsar"}"#).unwrap();
        assert_eq!(text(unsafe { df_text(named.as_ptr(), args.as_ptr()) }).unwrap(), "Reset Pulsar");
        let bad = CString::new("[1]").unwrap();
        assert!(text(unsafe { df_text(id.as_ptr(), bad.as_ptr()) }).is_none());
        assert!(text(unsafe { df_text(std::ptr::null(), std::ptr::null()) }).is_none());
    }

    #[test]
    fn named_choices_apply_and_match() {
        let d = cfg(&WallpaperConfig::default());
        let list = CString::new("detection").unwrap();
        assert_eq!(json_of(unsafe { df_named_choice(list.as_ptr(), d.ptr()) })["name"], "GW150914");
        let name = CString::new("GW231123").unwrap();
        let applied = Handle::of_json(&text(unsafe { df_named_choice_apply(list.as_ptr(), name.as_ptr(), d.ptr()) }).unwrap());
        assert_eq!(json_of(unsafe { df_named_choice(list.as_ptr(), applied.ptr()) })["name"], "GW231123");

        let air = CString::new("air").unwrap();
        let earth = CString::new("Earth-like").unwrap();
        let applied = Handle::of_json(&text(unsafe { df_named_choice_apply(air.as_ptr(), earth.as_ptr(), d.ptr()) }).unwrap());
        assert_eq!(json_of(unsafe { df_named_choice(air.as_ptr(), applied.ptr()) })["name"], "Earth-like");

        let nope = CString::new("nope").unwrap();
        assert!(unsafe { df_named_choice_apply(air.as_ptr(), nope.as_ptr(), d.ptr()) }.is_null());
        assert!(unsafe { df_named_choice(nope.as_ptr(), d.ptr()) }.is_null());
        assert!(unsafe { df_named_choice(air.as_ptr(), std::ptr::null()) }.is_null());
    }

    #[test]
    fn tweaks_toggle_and_undo() {
        let base = WallpaperConfig::default();
        let b = cfg(&base);
        let glow = CString::new("glow").unwrap();
        let on = Handle::of_json(&text(unsafe { df_tweak_toggle(glow.as_ptr(), b.ptr(), b.ptr()) }).unwrap());
        let state = json_of(unsafe { df_tweaks(on.ptr(), b.ptr()) });
        assert_eq!(state["canUndo"], true);
        assert!(state["tweaks"].as_array().unwrap().iter().any(|t| t["id"] == "glow" && t["on"] == true));
        let again = text(unsafe { df_tweak_apply(glow.as_ptr(), on.ptr()) }).unwrap();
        assert_eq!(serde_json::from_str::<WallpaperConfig>(&again).unwrap().bloom, 1.2, "applying keeps a tweak on");
        let undone: WallpaperConfig = serde_json::from_str(&text(unsafe { df_tweaks_undo_all(on.ptr(), b.ptr()) }).unwrap()).unwrap();
        assert!(undone == base);

        let mut earth = base.clone();
        earth.set_scene(SceneKind::LiveEarth);
        let e = cfg(&earth);
        let ids: Vec<Value> = json_of(unsafe { df_tweaks(e.ptr(), b.ptr()) })["tweaks"].as_array().unwrap().iter().map(|t| t["id"].clone()).collect();
        assert!(!ids.contains(&"busy".into()));
        assert!(unsafe { df_tweaks(e.ptr(), std::ptr::null()) }.is_null());
    }

    #[test]
    fn random_resolves_to_a_concrete_style() {
        let random = CString::new("random").unwrap();
        let t = text(unsafe { df_transition_resolved(random.as_ptr()) }).unwrap();
        assert!(t != "random" && TransitionStyle::from_raw(&t).is_some());
        let warp = CString::new("warp").unwrap();
        assert_eq!(text(unsafe { df_transition_resolved(warp.as_ptr()) }).unwrap(), "warp");
        // calmed for reduced motion, a warp dissolves and Random never picks a moving style
        assert_eq!(text(unsafe { df_transition_for_motion(warp.as_ptr(), false) }).unwrap(), "warp");
        assert_eq!(text(unsafe { df_transition_for_motion(warp.as_ptr(), true) }).unwrap(), "dissolve");
        let calm = text(unsafe { df_transition_for_motion(random.as_ptr(), true) }).unwrap();
        assert!(calm == "dissolve" || calm == "crossfade", "{calm}");
        let nope = CString::new("nope").unwrap();
        assert!(unsafe { df_transition_for_motion(nope.as_ptr(), true) }.is_null());
    }

    #[test]
    fn sliders_read_and_hide() {
        let id = CString::new("pulsarAxisTilt").unwrap();
        assert_eq!(text(unsafe { df_slider_text(id.as_ptr(), -12.4) }).unwrap(), "-12\u{b0}");
        let nope = CString::new("nope").unwrap();
        assert!(unsafe { df_slider_text(nope.as_ptr(), 1.0) }.is_null());
        let mut c = WallpaperConfig::default();
        c.twinkles = deepfield_core::config::Frequency::Off;
        let hidden = json_of(unsafe { df_sliders_hidden(cfg(&c).ptr()) });
        assert!(hidden.as_array().unwrap().contains(&"twinkleSpeed".into()));
    }

    #[test]
    fn the_catalog_and_notes_cross() {
        let v = json_of(df_ui_catalog());
        assert_eq!(v["options"]["starType"]["yellow"], "Yellow (Sun-like)");
        let mut c = WallpaperConfig::default();
        c.scene = SceneKind::Pulsar;
        let p = cfg(&c);
        assert!(json_of(unsafe { df_scene_note(p.ptr()) })["note"].as_str().unwrap().starts_with("Real pulsars turn"));
        c.scene = SceneKind::Comet;
        let p = cfg(&c);
        assert!(json_of(unsafe { df_scene_note(p.ptr()) })["note"].is_null());
        assert!(unsafe { df_scene_note(std::ptr::null()) }.is_null());
    }
}
