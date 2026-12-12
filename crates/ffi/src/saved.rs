//! The Mac's saved settings, presets and schedule (the UserDefaults keys `config`, `userPresets`
//! and `schedule`) under the core's saved-document rule (deepfield_core::saved), as Windows' files
//! are. The app hands over the stored bytes; the core says what they hold and, for a save, what to write and whether
//! to keep the old bytes aside first; the app does the storing (`saved::Handed`). Each call starts
//! from the bytes handed over, which is all the state there is: one process keeps these keys.

use std::ffi::c_char;

use deepfield_core::config::WallpaperConfig;
use deepfield_core::config_store::ConfigJson;
use deepfield_core::presets::PresetStore;
use deepfield_core::saved::{Handed, OnInvalid, Saved, State};
use deepfield_core::schedule::{ScheduleStore, WallpaperSchedule};
use serde_json::{json, Value};

use crate::guard::guard;
use crate::presets::preset_value;
use crate::{arg, out};

/// How the core's notes name the settings, presets and schedule.
const SETTINGS: &str = "the saved settings";
const PRESETS: &str = "the saved preset list";
const SCHEDULE: &str = "the saved schedule";

/// The bytes at `data`, or None (nothing stored) for NULL.
///
/// # Safety
/// `data` is NULL or holds `len` bytes.
unsafe fn stored(data: *const u8, len: usize) -> Option<Vec<u8>> {
    (!data.is_null()).then(|| std::slice::from_raw_parts(data, len).to_vec())
}

fn state(s: &State) -> (&'static str, Option<&str>) {
    match s {
        State::Read => ("read", None),
        State::Missing => ("missing", None),
        State::Unreadable(u) => ("unreadable", Some(u.reason())),
    }
}

fn read(kind: &str, bytes: Option<Vec<u8>>) -> Option<Value> {
    match kind {
        "config" => {
            let doc: Saved<ConfigJson, Handed> = Saved::open(Handed::new(bytes, SETTINGS), OnInvalid::KeepCopy);
            let (name, reason) = state(doc.state());
            // the defaults are the app's to fill in for a config that's missing or doesn't read
            let value = match doc.state() {
                State::Read => Some(serde_json::to_string(doc.value()).ok()?),
                _ => None,
            };
            Some(json!({ "state": name, "reason": reason, "value": value }))
        }
        "presets" => {
            let store = PresetStore::keeping_copies(Handed::new(bytes, PRESETS));
            let (name, reason) = state(store.state());
            let value: Vec<String> = store.presets().iter().map(serde_json::to_string).collect::<Result<_, _>>().ok()?;
            Some(json!({ "state": name, "reason": reason, "value": value, "note": store.problem() }))
        }
        "schedule" => {
            // entries this build can't read (a newer version's scene, say) are left out of the
            // value and kept in the stored schedule by every save
            let store = ScheduleStore::open(Handed::new(bytes, SCHEDULE));
            let (name, reason) = state(store.state());
            let value = match store.state() {
                State::Read => Some(serde_json::to_string(store.schedule()).ok()?),
                _ => None,
            };
            Some(json!({ "state": name, "reason": reason, "value": value, "unread": store.unread() }))
        }
        _ => None,
    }
}

fn write(kind: &str, bytes: Option<Vec<u8>>, value: &str, rejected: Option<&str>) -> Option<Value> {
    let saved: Result<Handed, String> = match kind {
        "config" => {
            // the config the app holds, read as is: the saved-config loader's migrations would
            // rewrite a color that happens to equal an old saved one
            let new: WallpaperConfig = match serde_json::from_str(value) {
                Ok(c) => c,
                Err(e) => return Some(json!({ "error": format!("the settings to save don't parse ({e})") })),
            };
            // one that doesn't read is kept aside first, then saved over, as Windows does: the
            // user's changes have nowhere else to go
            let mut doc: Saved<ConfigJson, Handed> = Saved::open(Handed::new(bytes, SETTINGS), OnInvalid::KeepCopy);
            if let Some(why) = rejected {
                doc.reject(why.to_string());
            }
            match doc.save(new) {
                Ok(_) => Ok(doc.into_storage()),
                Err(e) => Err(e.describe(SETTINGS)),
            }
        }
        "presets" => {
            let list: Vec<Value> = match serde_json::from_str(value) {
                Ok(l) => l,
                Err(e) => return Some(json!({ "error": format!("the presets to save don't parse ({e})") })),
            };
            let mut presets = Vec::with_capacity(list.len());
            for (i, v) in list.into_iter().enumerate() {
                match preset_value(v) {
                    Some(p) => presets.push(p),
                    None => return Some(json!({ "error": format!("preset {} of the list to save doesn't parse", i + 1) })),
                }
            }
            // entries the core can't read stay in the stored list, at their places; a list that
            // isn't one is kept aside and replaced, since a Mac user can't fix UserDefaults by
            // hand (Windows' presets.json is a file they can, so it blocks saves instead)
            let mut store = PresetStore::keeping_copies(Handed::new(bytes, PRESETS));
            store.replace(presets).map(|_| store.into_storage())
        }
        "schedule" => {
            // the schedule the app holds, read as is, so nothing in it is quietly dropped
            let new: WallpaperSchedule = match serde_json::from_str(value) {
                Ok(s) => s,
                Err(e) => return Some(json!({ "error": format!("the schedule to save doesn't parse ({e})") })),
            };
            // one that doesn't read is kept aside and replaced, as the settings are: a Mac user
            // can't fix UserDefaults by hand, and a blocked schedule would ignore every edit
            let mut store = ScheduleStore::open(Handed::new(bytes, SCHEDULE));
            if let Some(why) = rejected {
                store.reject(why.to_string());
            }
            store.replace(new).map(|_| store.into_storage())
        }
        _ => return None,
    };
    Some(match saved {
        Ok(h) => match h.written.map(String::from_utf8) {
            Some(Ok(text)) => json!({ "write": text, "keep": h.kept.is_some() }),
            _ => json!({ "error": "the core wrote nothing to save" }),
        },
        Err(e) => json!({ "error": e }),
    })
}

/// What the Mac's saved `kind` ("config", "presets" or "schedule") holds; see the header.
///
/// # Safety
/// `kind` is a NUL-terminated string; `stored_bytes` is NULL or holds `stored_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn df_saved_read(kind: *const c_char, stored_bytes: *const u8, stored_len: usize) -> *mut c_char {
    guard("df_saved_read", || out(arg(kind).and_then(|k| read(k, stored(stored_bytes, stored_len))).map(|v| v.to_string())))
}

/// What to store to save `value_json` over the Mac's saved `kind`; see the header.
///
/// # Safety
/// `kind` and `value_json` are NUL-terminated strings, `rejected` NULL or one; `stored_bytes` is NULL
/// or holds `stored_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn df_saved_write(kind: *const c_char, stored_bytes: *const u8, stored_len: usize,
                                        value_json: *const c_char, rejected: *const c_char) -> *mut c_char {
    guard("df_saved_write", || {
        let found = arg(kind).zip(arg(value_json)).and_then(|(k, v)| write(k, stored(stored_bytes, stored_len), v, arg(rejected)));
        out(found.map(|v| v.to_string()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::df_string_free;
    use std::ffi::{CStr, CString};

    fn call_read(kind: &str, bytes: Option<&[u8]>) -> Value {
        let k = CString::new(kind).unwrap();
        let (p, n) = bytes.map_or((std::ptr::null(), 0), |b| (b.as_ptr(), b.len()));
        take(unsafe { df_saved_read(k.as_ptr(), p, n) })
    }

    fn call_write(kind: &str, bytes: Option<&[u8]>, value: &str, rejected: Option<&str>) -> Value {
        let (k, v) = (CString::new(kind).unwrap(), CString::new(value).unwrap());
        let r = rejected.map(|r| CString::new(r).unwrap());
        let (p, n) = bytes.map_or((std::ptr::null(), 0), |b| (b.as_ptr(), b.len()));
        take(unsafe { df_saved_write(k.as_ptr(), p, n, v.as_ptr(), r.as_ref().map_or(std::ptr::null(), |r| r.as_ptr())) })
    }

    fn take(s: *mut c_char) -> Value {
        assert!(!s.is_null());
        let v = serde_json::from_str(unsafe { CStr::from_ptr(s) }.to_str().unwrap()).unwrap();
        unsafe { df_string_free(s) };
        v
    }

    fn config_json(c: &WallpaperConfig) -> String {
        serde_json::to_string(c).unwrap()
    }

    #[test]
    fn a_config_reads_as_read_missing_or_unreadable() {
        let mut c = WallpaperConfig::default();
        c.bloom = 2.0;
        let r = call_read("config", Some(config_json(&c).as_bytes()));
        assert_eq!(r["state"], "read");
        let back: WallpaperConfig = serde_json::from_str(r["value"].as_str().unwrap()).unwrap();
        assert_eq!(back.bloom, 2.0);
        assert_eq!(call_read("config", None)["state"], "missing");
        for bad in [&b"{ \"scene\": "[..], &[0xff, 0xfe, b'{'][..], &b"[1, 2]"[..]] {
            let r = call_read("config", Some(bad));
            assert_eq!((r["state"].as_str(), r["value"].is_null()), (Some("unreadable"), true), "{bad:?}");
            assert!(r["reason"].is_string());
        }
    }

    #[test]
    fn an_unreadable_config_is_kept_before_it_is_saved_over() {
        let new = config_json(&WallpaperConfig::default());
        let w = call_write("config", Some(b"{ \"scene\": "), &new, None);
        assert_eq!(w["keep"], true);
        assert_eq!(call_read("config", Some(w["write"].as_str().unwrap().as_bytes()))["state"], "read");
        // one that reads, or nothing at all, has nothing to keep
        assert_eq!(call_write("config", Some(new.as_bytes()), &new, None)["keep"], false);
        assert_eq!(call_write("config", None, &new, None)["keep"], false);
    }

    #[test]
    fn a_config_the_app_rejected_is_kept_too() {
        let new = config_json(&WallpaperConfig::default());
        let w = call_write("config", Some(new.as_bytes()), &new, Some("the app couldn't decode it"));
        assert_eq!(w["keep"], true);
    }

    #[test]
    fn nothing_is_written_for_a_value_that_does_not_parse() {
        let w = call_write("config", None, "{\"bloom\": \"lots\"}", None);
        assert!(w["error"].is_string() && w.get("write").is_none());
        let w = call_write("presets", None, "[{\"name\": 1}]", None);
        assert!(w["error"].is_string() && w.get("write").is_none());
        let k = CString::new("nope").unwrap();
        assert!(unsafe { df_saved_read(k.as_ptr(), std::ptr::null(), 0) }.is_null());
    }

    #[test]
    fn a_preset_that_does_not_read_is_kept_through_every_save() {
        let good = json!({ "id": "A", "name": "Good", "config": {} });
        let stored = json!([good, { "id": "B", "name": "Newer", "config": 7 }]).to_string();
        let r = call_read("presets", Some(stored.as_bytes()));
        assert_eq!((r["state"].as_str(), r["value"].as_array().unwrap().len()), (Some("read"), 1));
        assert!(r["note"].as_str().unwrap().contains("cannot read 1 preset in the saved preset list"));
        // every readable one deleted: the unread one stays
        let w = call_write("presets", Some(stored.as_bytes()), "[]", None);
        let written: Value = serde_json::from_str(w["write"].as_str().unwrap()).unwrap();
        assert_eq!(written, json!([{ "id": "B", "name": "Newer", "config": 7 }]));
        assert_eq!(w["keep"], false);
    }

    /// A schedule as the app hands one over: two scene entries, running.
    fn schedule_json() -> Value {
        use deepfield_core::config::SceneKind;
        use deepfield_core::schedule::{ScheduleEntry, ScheduleTarget};
        let entries = SceneKind::listed().into_iter().take(2).map(|kind| ScheduleEntry::new(ScheduleTarget::Scene { kind })).collect();
        serde_json::to_value(WallpaperSchedule { enabled: true, entries, anchor: 0.0, ..Default::default() }).unwrap()
    }

    #[test]
    fn a_schedule_entry_this_build_cannot_read_is_kept_through_every_save() {
        let mut stored = schedule_json();
        let first = stored["entries"][0]["id"].clone();
        let stranger = json!({ "id": "N", "target": { "scene": { "_0": "dysonSwarmV2" } }, "minute": 60, "weekdays": [2] });
        stored["entries"].as_array_mut().unwrap().insert(1, stranger.clone());
        let bytes = stored.to_string();
        let r = call_read("schedule", Some(bytes.as_bytes()));
        assert_eq!((r["state"].as_str(), r["unread"].as_u64()), (Some("read"), Some(1)));
        let mut value: Value = serde_json::from_str(r["value"].as_str().unwrap()).unwrap();
        assert_eq!(value["entries"].as_array().unwrap().len(), 2, "the readable entries all read");
        // an edit: off, and the second readable entry removed
        value["enabled"] = json!(false);
        value["entries"].as_array_mut().unwrap().truncate(1);
        let w = call_write("schedule", Some(bytes.as_bytes()), &value.to_string(), None);
        assert_eq!(w["keep"], false);
        let written: Value = serde_json::from_str(w["write"].as_str().unwrap()).unwrap();
        assert_eq!(written["enabled"], false);
        // still after the entry it followed
        assert_eq!(written["entries"].as_array().unwrap().iter().map(|e| e["id"].clone()).collect::<Vec<_>>(), vec![first, json!("N")]);
        assert_eq!(written["entries"][1], stranger);
        // and every entry gone: it stays
        value["entries"] = json!([]);
        let w = call_write("schedule", Some(written.to_string().as_bytes()), &value.to_string(), None);
        let written: Value = serde_json::from_str(w["write"].as_str().unwrap()).unwrap();
        assert_eq!(written["entries"], json!([stranger]));
    }

    #[test]
    fn a_schedule_that_does_not_read_is_kept_before_it_is_saved_over() {
        let new = schedule_json().to_string();
        for bad in [&b"{ \"entries\": "[..], &b"[1, 2]"[..], &br#"{"entries": {"a": 1}}"#[..]] {
            let r = call_read("schedule", Some(bad));
            assert_eq!((r["state"].as_str(), r["value"].is_null()), (Some("unreadable"), true), "{bad:?}");
            let w = call_write("schedule", Some(bad), &new, None);
            assert_eq!(w["keep"], true, "{bad:?}");
            let again = call_read("schedule", Some(w["write"].as_str().unwrap().as_bytes()));
            assert_eq!((again["state"].as_str(), again["unread"].as_u64()), (Some("read"), Some(0)));
        }
        // nothing stored, or one that reads, has nothing to keep
        assert_eq!(call_read("schedule", None)["state"], "missing");
        assert_eq!(call_write("schedule", None, &new, None)["keep"], false);
        assert_eq!(call_write("schedule", Some(new.as_bytes()), &new, None)["keep"], false);
        // one the app turned down is kept too
        assert_eq!(call_write("schedule", Some(new.as_bytes()), &new, Some("the app couldn't decode it"))["keep"], true);
    }

    #[test]
    fn a_schedule_to_save_that_does_not_parse_writes_nothing() {
        let mut bad = schedule_json();
        bad["entries"][0]["target"] = json!({ "scene": { "_0": "dysonSwarmV2" } });
        let w = call_write("schedule", None, &bad.to_string(), None);
        assert!(w["error"].is_string() && w.get("write").is_none());
    }

    #[test]
    fn a_preset_list_that_does_not_read_is_kept_before_it_is_saved_over() {
        let r = call_read("presets", Some(b"{\"not\": \"a list\"}"));
        assert_eq!((r["state"].as_str(), r["value"].as_array().unwrap().len()), (Some("unreadable"), 0));
        assert!(r["note"].is_string());
        let w = call_write("presets", Some(b"{\"not\": \"a list\"}"), "[]", None);
        assert_eq!((w["write"].as_str(), w["keep"].as_bool()), (Some("[]"), Some(true)));
        assert_eq!(call_read("presets", None)["state"], "missing");
    }
}
