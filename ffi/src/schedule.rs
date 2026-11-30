//! The schedule's logic for the Mac (deepfield_core::schedule): which entry is due and when the
//! next switch is, and how an edit carries a running rotation on. The Mac keeps the schedule as
//! its own Codable type and passes it as JSON, and supplies its local calendar (time zone and
//! daylight saving) through two callbacks.

use std::ffi::{c_char, c_void};

use deepfield_core::schedule::{LocalCalendar, WallpaperSchedule};
use serde_json::json;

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
        deepfield_core::schedule::FixedOffset(0.0).describe(t, now)
    }
}

/// A schedule the app holds in memory, read as is.
fn schedule(json: *const c_char) -> Option<WallpaperSchedule> {
    unsafe { arg(json) }.and_then(|j| serde_json::from_str(j).ok())
}

/// The entry due at `date` (reference seconds), as JSON {"entry", "key", "next": seconds or
/// null}, or "null" when nothing is (no entries, or no timed start yet); NULL if the schedule
/// doesn't parse.
///
/// # Safety
/// `json` is a NUL-terminated string; `cal`'s callbacks work for the call.
#[no_mangle]
pub unsafe extern "C" fn df_schedule_slot(json: *const c_char, date: f64, cal: DFCalendar) -> *mut c_char {
    let Some(s) = schedule(json) else { return std::ptr::null_mut() };
    let slot = s.slot(date, &cal).map(|slot| json!({ "entry": slot.entry, "key": slot.key, "next": slot.next }));
    out(serde_json::to_string(&slot).ok())
}

/// `new` as it should run when it replaces `old` at `now`, as JSON; NULL if either doesn't parse.
///
/// # Safety
/// Both are NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_schedule_continued(new: *const c_char, old: *const c_char, now: f64) -> *mut c_char {
    let (Some(new), Some(old)) = (schedule(new), schedule(old)) else { return std::ptr::null_mut() };
    out(serde_json::to_string(&new.continued(&old, now)).ok())
}

/// Days from 1970-01-01 for a Gregorian date, as the calendar callbacks count them.
#[no_mangle]
pub extern "C" fn df_days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    deepfield_core::schedule::days_from_civil(year, month, day)
}

/// The Gregorian date of a day counted from 1970-01-01.
///
/// # Safety
/// The out pointers are writable.
#[no_mangle]
pub unsafe extern "C" fn df_civil_from_days(days: i64, year: *mut i64, month: *mut i64, day: *mut i64) {
    let (y, m, d) = deepfield_core::schedule::civil_from_days(days);
    *year = y;
    *month = m;
    *day = d;
}
