//! The schedule's logic for the Mac (deepfield_core::schedule): which entry is due and when the
//! next switch is, whether to switch to it now, and how an edit carries a running rotation on.
//! The Mac keeps the schedule as its own Codable type and passes it as JSON, and supplies its
//! local calendar (time zone and daylight saving, how a time reads) through callbacks. The
//! Schedule section's status line comes from here too.

use std::ffi::{c_char, c_void};

use deepfield_core::presets::UserPreset;
use deepfield_core::schedule::{evaluate, status, LastLook, LocalCalendar, ScheduleState, WallpaperSchedule};
use serde_json::{json, Value};

use crate::guard::{guard, guard_or};
use crate::live_config;
use crate::presets::preset_value;
use crate::{arg, out};

/// The caller's local calendar. Times are Swift reference seconds (from 2001); days count from
/// 1970-01-01 (df_days_from_civil).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DFCalendar {
    pub ctx: *mut c_void,
    /// The local calendar day `t` falls on.
    pub local_day: extern "C" fn(ctx: *mut c_void, t: f64) -> i64,
    /// When `minute` after midnight on local `day` is; false if that day has no such time.
    pub start: extern "C" fn(ctx: *mut c_void, day: i64, minute: i64, out: *mut f64) -> bool,
    /// `t` as the status line shows it, written as UTF-8 into `buf` (at most `len` bytes, no NUL);
    /// returns the bytes written.
    pub describe: extern "C" fn(ctx: *mut c_void, t: f64, now: f64, buf: *mut c_char, len: usize) -> usize,
}

impl LocalCalendar for DFCalendar {
    fn local_day(&self, t: f64) -> i64 {
        (self.local_day)(self.ctx, t)
    }
    fn start(&self, day: i64, minute: i64) -> Option<f64> {
        let mut t = 0.0;
        (self.start)(self.ctx, day, minute, &mut t).then_some(t)
    }
    fn describe(&self, t: f64, now: f64) -> String {
        let mut buf = [0u8; 256];
        let n = (self.describe)(self.ctx, t, now, buf.as_mut_ptr().cast(), buf.len()).min(buf.len());
        String::from_utf8_lossy(&buf[..n]).into_owned()
    }
}

/// A schedule the app holds in memory, read as is.
fn schedule(json: *const c_char) -> Option<WallpaperSchedule> {
    unsafe { arg(json) }.and_then(|j| serde_json::from_str(j).ok())
}

/// The Schedule section's line at `now`. `presets` is a JSON array of presets; `last_slot` the
/// key of the slot last switched to and `last_look` (a config) the look that switch left, either
/// NULL for none. A preset that doesn't parse is left out; NULL if anything else doesn't.
///
/// # Safety
/// The strings are NULL (`last_slot`, `last_look` only) or NUL-terminated; `cal`'s callbacks work
/// for the call.
#[no_mangle]
pub unsafe extern "C" fn df_schedule_status(schedule_json: *const c_char, config: *const c_char, presets: *const c_char,
                                            last_slot: *const c_char, last_look: *const c_char, focus_active: bool,
                                            now: f64, cal: DFCalendar) -> *mut c_char {
    guard("df_schedule_status", || {
        let (Some(s), Some(c)) = (schedule(schedule_json), live_config(config)) else { return std::ptr::null_mut() };
        let Some(Value::Array(list)) = arg(presets).and_then(|p| serde_json::from_str(p).ok()) else { return std::ptr::null_mut() };
        // a preset that doesn't read is left out (it shows as deleted) rather than losing the whole line
        let presets: Vec<UserPreset> = list.into_iter().filter_map(preset_value).collect();
        let last_slot = arg(last_slot).map(str::to_string);
        let last_look = if last_look.is_null() {
            None
        } else {
            let Some(look) = live_config(last_look) else { return std::ptr::null_mut() };
            // the Mac keeps only the look of the last slot
            last_slot.clone().map(|slot| LastLook { slot, config: look })
        };
        let state = ScheduleState { last_slot, last_look };
        out(Some(status(&s, &c, &presets, &state, focus_active, now, &cal)))
    })
}

/// Runs the schedule at `now` (schedule::evaluate): whether to switch, when to look again, and
/// the state after, as JSON {"switch": {"config", "seconds", "style"} or null, "next": seconds or
/// null, "state": {"lastSlot", "lastLook": {"slot", "config"}}}. `state` is that state as last
/// saved, missing keys for none; `fade` false cuts straight over. A preset that doesn't parse is
/// left out (an entry naming it leaves the wallpaper as it is); NULL if anything else doesn't.
///
/// # Safety
/// The strings are NUL-terminated; `cal`'s callbacks work for the call.
#[no_mangle]
pub unsafe extern "C" fn df_schedule_evaluate(schedule_json: *const c_char, config: *const c_char, presets: *const c_char,
                                              state: *const c_char, fade: bool, now: f64, cal: DFCalendar) -> *mut c_char {
    guard("df_schedule_evaluate", || {
        let (Some(s), Some(c)) = (schedule(schedule_json), live_config(config)) else { return std::ptr::null_mut() };
        let Some(Value::Array(list)) = arg(presets).and_then(|p| serde_json::from_str(p).ok()) else { return std::ptr::null_mut() };
        let presets: Vec<UserPreset> = list.into_iter().filter_map(preset_value).collect();
        let Some(mut state) = arg(state).and_then(ScheduleState::decode) else { return std::ptr::null_mut() };
        let e = evaluate(&s, now, &c, &presets, &mut state, fade, &cal);
        let switch = e.switch.map(|sw| json!({ "config": sw.config, "seconds": sw.seconds, "style": sw.style }));
        out(serde_json::to_string(&json!({ "switch": switch, "next": e.next, "state": state })).ok())
    })
}

/// The last switch's state after the schedule is edited from `old` to `new`
/// (ScheduleState::schedule_changed: turning it on forgets the slot), as JSON in `state`'s
/// format; NULL if anything doesn't parse.
///
/// # Safety
/// The strings are NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn df_schedule_changed(old: *const c_char, new: *const c_char, state: *const c_char) -> *mut c_char {
    guard("df_schedule_changed", || {
        let (Some(old), Some(new)) = (schedule(old), schedule(new)) else { return std::ptr::null_mut() };
        let Some(mut state) = arg(state).and_then(ScheduleState::decode) else { return std::ptr::null_mut() };
        state.schedule_changed(&old, &new);
        out(serde_json::to_string(&state).ok())
    })
}

/// The entry due at `date` (reference seconds), as JSON {"entry", "key", "next": seconds or
/// null}, or "null" when nothing is (no entries, or no timed start yet); NULL if the schedule
/// doesn't parse.
///
/// # Safety
/// `json` is a NUL-terminated string; `cal`'s callbacks work for the call.
#[no_mangle]
pub unsafe extern "C" fn df_schedule_slot(json: *const c_char, date: f64, cal: DFCalendar) -> *mut c_char {
    guard("df_schedule_slot", || {
        let Some(s) = schedule(json) else { return std::ptr::null_mut() };
        let slot = s.slot(date, &cal).map(|slot| json!({ "entry": slot.entry, "key": slot.key, "next": slot.next }));
        out(serde_json::to_string(&slot).ok())
    })
}

/// `new` as it should run when it replaces `old` at `now`, as JSON; NULL if either doesn't parse.
///
/// # Safety
/// Both are NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_schedule_continued(new: *const c_char, old: *const c_char, now: f64) -> *mut c_char {
    guard("df_schedule_continued", || {
        let (Some(new), Some(old)) = (schedule(new), schedule(old)) else { return std::ptr::null_mut() };
        out(serde_json::to_string(&new.continued(&old, now)).ok())
    })
}

/// Days from 1970-01-01 for a Gregorian date, as the calendar callbacks count them.
#[no_mangle]
pub extern "C" fn df_days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    guard_or("df_days_from_civil", 0, || deepfield_core::schedule::days_from_civil(year, month, day))
}

/// The Gregorian date of a day counted from 1970-01-01. An out pointer may be NULL.
///
/// # Safety
/// The out pointers are NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn df_civil_from_days(days: i64, year: *mut i64, month: *mut i64, day: *mut i64) {
    guard("df_civil_from_days", || {
        let (y, m, d) = deepfield_core::schedule::civil_from_days(days);
        for (p, v) in [(year, y), (month, m), (day, d)] {
            if !p.is_null() {
                *p = v;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::{CStr, CString};

    use deepfield_core::config::{SceneKind, WallpaperConfig};
    use deepfield_core::schedule::{FixedOffset, ScheduleEntry, ScheduleTarget};

    #[test]
    fn civil_from_days_skips_null_outputs() {
        let (mut y, mut m, mut d) = (0, 0, 0);
        unsafe {
            df_civil_from_days(0, &mut y, std::ptr::null_mut(), &mut d);
            assert_eq!((y, m, d), (1970, 0, 1));
            df_civil_from_days(0, std::ptr::null_mut(), &mut m, std::ptr::null_mut());
            assert_eq!(m, 1);
        }
    }

    // A UTC calendar whose times read as their seconds, to see the next switch in the line.
    extern "C" fn local_day(_: *mut c_void, t: f64) -> i64 {
        FixedOffset(0.0).local_day(t)
    }
    extern "C" fn start(_: *mut c_void, day: i64, minute: i64, out: *mut f64) -> bool {
        unsafe { *out = FixedOffset(0.0).start(day, minute).unwrap() };
        true
    }
    extern "C" fn describe(_: *mut c_void, t: f64, _: f64, buf: *mut c_char, len: usize) -> usize {
        let s = format!("{t}");
        let n = s.len().min(len);
        unsafe { std::ptr::copy_nonoverlapping(s.as_ptr(), buf.cast(), n) };
        n
    }
    const CAL: DFCalendar = DFCalendar { ctx: std::ptr::null_mut(), local_day, start, describe };

    fn line(schedule: &str, config: &str, presets: &str, last_slot: Option<&str>, last_look: Option<&str>,
            focus: bool) -> Option<String> {
        let c = |s: &str| CString::new(s).unwrap();
        let (s, cf, p) = (c(schedule), c(config), c(presets));
        let (slot, look) = (last_slot.map(c), last_look.map(c));
        let ptr = |o: &Option<CString>| o.as_ref().map_or(std::ptr::null(), |s| s.as_ptr());
        let out = unsafe { df_schedule_status(s.as_ptr(), cf.as_ptr(), p.as_ptr(), ptr(&slot), ptr(&look), focus, 30.0, CAL) };
        if out.is_null() {
            return None;
        }
        let text = unsafe { CStr::from_ptr(out) }.to_string_lossy().into_owned();
        unsafe { crate::df_string_free(out) };
        Some(text)
    }

    fn run(schedule: &str, config: &str, presets: &str, state: &str, fade: bool, now: f64) -> Option<Value> {
        let c = |s: &str| CString::new(s).unwrap();
        let (s, cf, p, st) = (c(schedule), c(config), c(presets), c(state));
        let out = unsafe { df_schedule_evaluate(s.as_ptr(), cf.as_ptr(), p.as_ptr(), st.as_ptr(), fade, now, CAL) };
        if out.is_null() {
            return None;
        }
        let text = unsafe { CStr::from_ptr(out) }.to_string_lossy().into_owned();
        unsafe { crate::df_string_free(out) };
        Some(serde_json::from_str(&text).unwrap())
    }

    #[test]
    fn evaluate_through_the_c_interface() {
        let mut s = WallpaperSchedule { enabled: true, interval_minutes: 1.0, anchor: 0.0, fade_seconds: 4.0, ..Default::default() };
        s.entries = vec![
            ScheduleEntry::new(ScheduleTarget::Scene { kind: SceneKind::Comet }),
            ScheduleEntry::new(ScheduleTarget::Preset { id: "p".into() }),
        ];
        let schedule = serde_json::to_string(&s).unwrap();
        let config = serde_json::to_string(&WallpaperConfig::default()).unwrap();

        // the first look: a switch with the schedule's fade, the next look just after the next
        // switch, and the state to keep
        let e = run(&schedule, &config, "[]", "{}", true, 30.0).unwrap();
        assert_eq!(e["switch"]["config"]["scene"], "comet");
        assert_eq!((e["switch"]["seconds"].as_f64(), e["switch"]["style"].as_str()), (Some(4.0), Some("dissolve")));
        assert_eq!(e["next"].as_f64(), Some(60.2));
        let key = s.slot(30.0, &FixedOffset(0.0)).unwrap().key;
        assert_eq!(e["state"]["lastSlot"], key.as_str());
        assert_eq!((e["state"]["lastLook"]["slot"].as_str(), e["state"]["lastLook"]["config"]["scene"].as_str()),
                   (Some(key.as_str()), Some("comet")));
        // at launch it cuts straight over
        assert_eq!(run(&schedule, &config, "[]", "{}", false, 30.0).unwrap()["switch"]["seconds"].as_f64(), Some(0.0));

        // the state it handed back holds that slot, so the same slot again doesn't switch
        let state = e["state"].to_string();
        let again = run(&schedule, &config, "[]", &state, true, 40.0).unwrap();
        assert!(again["switch"].is_null());
        assert_eq!(again["state"], e["state"]);

        // a preset that doesn't read is left out, so its entry leaves the wallpaper alone, and a
        // good one is still switched to
        let good = format!(r#"{{"id": "p", "name": "Dusk", "config": {config}}}"#);
        let bad = r#"[{"id": "p", "name": "Broken", "config": {"scene": "noSuchScene"}}]"#;
        let e = run(&schedule, &config, bad, &state, true, 90.0).unwrap();
        assert!(e["switch"].is_null());
        assert_ne!(e["state"]["lastSlot"], key.as_str(), "the slot is still recorded");
        let mut dusk = WallpaperConfig::default();
        dusk.set_scene(SceneKind::Comet);
        let e = run(&schedule, &serde_json::to_string(&dusk).unwrap(), &format!("[{good}]"), &state, true, 90.0).unwrap();
        assert_eq!(e["switch"]["config"]["scene"], "blackHole");

        // what the app itself passes wrong is refused
        assert_eq!(run("{", &config, "[]", "{}", true, 30.0), None);
        assert_eq!(run(&schedule, &config, "{}", "{}", true, 30.0), None);
        assert_eq!(run(&schedule, &config, "[]", "[]", true, 30.0), None);
    }

    fn changed(old: &str, new: &str, state: &str) -> Option<Value> {
        let c = |s: &str| CString::new(s).unwrap();
        let (o, n, st) = (c(old), c(new), c(state));
        let out = unsafe { df_schedule_changed(o.as_ptr(), n.as_ptr(), st.as_ptr()) };
        if out.is_null() {
            return None;
        }
        let text = unsafe { CStr::from_ptr(out) }.to_string_lossy().into_owned();
        unsafe { crate::df_string_free(out) };
        Some(serde_json::from_str(&text).unwrap())
    }

    #[test]
    fn schedule_changed_through_the_c_interface() {
        let on = WallpaperSchedule { enabled: true, ..Default::default() };
        let off = WallpaperSchedule { enabled: false, ..on.clone() };
        let (on, off) = (serde_json::to_string(&on).unwrap(), serde_json::to_string(&off).unwrap());
        let config = serde_json::to_string(&WallpaperConfig::default()).unwrap();
        let state = format!(r#"{{"lastSlot": "k", "lastLook": {{"slot": "k", "config": {config}}}}}"#);

        // turning it on forgets the slot and leaves the look; another edit changes nothing
        let after = changed(&off, &on, &state).unwrap();
        assert!(after["lastSlot"].is_null());
        assert_eq!(after["lastLook"]["slot"], "k");
        let kept = changed(&on, &off, &state).unwrap();
        assert_eq!(kept["lastSlot"], "k");
        assert_eq!(changed(&on, &on, "{}").unwrap()["lastSlot"], Value::Null);

        // what the app itself passes wrong is refused
        assert_eq!(changed("{", &on, &state), None);
        assert_eq!(changed(&off, &on, "[]"), None);
    }

    #[test]
    fn status_line_through_the_c_interface() {
        let mut s = WallpaperSchedule { enabled: true, interval_minutes: 1.0, anchor: 0.0, ..Default::default() };
        s.entries = vec![
            ScheduleEntry::new(ScheduleTarget::Scene { kind: SceneKind::Comet }),
            ScheduleEntry::new(ScheduleTarget::Preset { id: "p".into() }),
        ];
        let schedule = serde_json::to_string(&s).unwrap();
        let config = serde_json::to_string(&WallpaperConfig::default()).unwrap();
        assert_eq!(line(&schedule, &config, "[]", None, None, false).as_deref(), Some("Now: Comet. Next switch: 60."));
        assert_eq!(line(&schedule, &config, "[]", None, None, true).as_deref(),
                   Some("A Focus filter selects the wallpaper now. The schedule starts again when the Focus filter stops."));

        // a change by hand since the last switch, against the look it left
        let key = s.slot(30.0, &FixedOffset(0.0)).unwrap().key;
        let mut changed = WallpaperConfig::default();
        changed.set_scene(SceneKind::Galaxy);
        let changed = serde_json::to_string(&changed).unwrap();
        assert!(line(&schedule, &changed, "[]", Some(&key), Some(&config), false).unwrap().starts_with("You changed the look"));
        assert!(line(&schedule, &changed, "[]", Some("another"), Some(&config), false).unwrap().starts_with("Now: Comet."));

        // a preset that doesn't read is left out, and the others still count
        let good = format!(r#"{{"id": "p", "name": "Dusk", "config": {config}}}"#);
        let presets = format!(r#"[{{"id": "bad", "name": "Broken", "config": {{"scene": "noSuchScene"}}}}, 7, {good}]"#);
        s.anchor = -60.0;
        let second = serde_json::to_string(&s).unwrap();
        assert_eq!(line(&second, &config, &presets, None, None, false).as_deref(), Some("Now: Dusk. Next switch: 60."));

        // what the app itself passes wrong is refused
        assert_eq!(line("{", &config, "[]", None, None, false), None);
        assert_eq!(line(&schedule, &config, "{}", None, None, false), None);
        assert_eq!(line(&schedule, &config, "[]", Some(&key), Some("{"), false), None);
    }
}
