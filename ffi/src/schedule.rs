//! The schedule's logic for the Mac (deepfield_core::schedule): which entry is due and when the
//! next switch is, and how an edit carries a running rotation on. The Mac keeps the schedule as
//! its own Codable type and passes it as JSON, and supplies its local calendar (time zone and
//! daylight saving, how a time reads) through callbacks. The Schedule section's status line comes
//! from here too.

use std::ffi::{c_char, c_void};

use deepfield_core::presets::UserPreset;
use deepfield_core::schedule::{status, LastLook, LocalCalendar, ScheduleState, WallpaperSchedule};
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

    #[test]
    fn status_line_through_the_c_interface() {
        let mut s = WallpaperSchedule { enabled: true, interval_minutes: 1.0, anchor: 0.0, ..Default::default() };
        s.entries = vec![
            ScheduleEntry::new(ScheduleTarget::Scene { kind: SceneKind::Comet }),
            ScheduleEntry::new(ScheduleTarget::Preset { id: "p".into() }),
        ];
        let schedule = serde_json::to_string(&s).unwrap();
        let config = serde_json::to_string(&WallpaperConfig::default()).unwrap();
        assert_eq!(line(&schedule, &config, "[]", None, None, false).as_deref(), Some("Now: Comet. Next switch 60."));
        assert_eq!(line(&schedule, &config, "[]", None, None, true).as_deref(),
                   Some("A Focus filter is choosing the wallpaper. The schedule resumes when it ends."));

        // a change by hand since the last switch, against the look it left
        let key = s.slot(30.0, &FixedOffset(0.0)).unwrap().key;
        let mut changed = WallpaperConfig::default();
        changed.set_scene(SceneKind::Galaxy);
        let changed = serde_json::to_string(&changed).unwrap();
        assert!(line(&schedule, &changed, "[]", Some(&key), Some(&config), false).unwrap().starts_with("Changed by hand"));
        assert!(line(&schedule, &changed, "[]", Some("another"), Some(&config), false).unwrap().starts_with("Now: Comet."));

        // a preset that doesn't read is left out, and the others still count
        let good = format!(r#"{{"id": "p", "name": "Dusk", "config": {config}}}"#);
        let presets = format!(r#"[{{"id": "bad", "name": "Broken", "config": {{"scene": "noSuchScene"}}}}, 7, {good}]"#);
        s.anchor = -60.0;
        let second = serde_json::to_string(&s).unwrap();
        assert_eq!(line(&second, &config, &presets, None, None, false).as_deref(), Some("Now: Dusk. Next switch 60."));

        // what the app itself passes wrong is refused
        assert_eq!(line("{", &config, "[]", None, None, false), None);
        assert_eq!(line(&schedule, &config, "{}", None, None, false), None);
        assert_eq!(line(&schedule, &config, "[]", Some(&key), Some("{"), false), None);
    }
}
