//! The schedule (`deepfield_core::schedule`), plus the system calendar it runs on here: the
//! system's time zone and the locale's 12 or 24-hour clock (`deepfield_core::system_calendar`).

pub use deepfield_core::schedule::*;

use deepfield_core::system_calendar::ZonedCalendar;

/// The system's own time zone, and the locale's time format.
pub struct SystemCalendar;

/// A moment (Swift reference seconds) as a time of day in the locale's format, "9:41 PM".
pub fn local_time_string(t: f64) -> String {
    ZonedCalendar::system().local_time_string(t)
}

impl LocalCalendar for SystemCalendar {
    fn local_day(&self, t: f64) -> i64 {
        ZonedCalendar::system().local_day(t)
    }

    fn start(&self, day: i64, minute: i64) -> Option<f64> {
        ZonedCalendar::system().start(day, minute)
    }

    fn describe(&self, t: f64, now: f64) -> String {
        ZonedCalendar::system().describe(t, now)
    }
}

/// `minute` after midnight in the locale's time format ("9:05 AM", "09:05").
pub fn time_of_day(minute: i64) -> String {
    ZonedCalendar::system().time_of_day(minute)
}
