//! The schedule (`deepfield_core::schedule`), plus the system calendar it runs on here: Windows'
//! own time zone and the user's time and date formats (off Windows, the system zone and locale).

pub use deepfield_core::schedule::*;

/// The system's own time zone, and the user's own time and date formats.
pub struct SystemCalendar;

/// A moment (Swift reference seconds) as a time of day in the user's own format, "9:41 PM".
#[cfg(windows)]
pub fn local_time_string(t: f64) -> String {
    win::local(t).map(|st| win::time(&st)).unwrap_or_default()
}

#[cfg(windows)]
mod win {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::Globalization::{GetDateFormatEx, GetTimeFormatEx, DATE_SHORTDATE, TIME_NOSECONDS};
    use windows::Win32::System::Time::{
        FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime, TzSpecificLocalTimeToSystemTime,
    };

    use super::REFERENCE_UNIX;

    /// FILETIME counts 100 ns ticks from 1601.
    const TICKS_TO_UNIX: f64 = 11_644_473_600.0;

    pub fn local(t: f64) -> Option<SYSTEMTIME> {
        let ticks = ((t + REFERENCE_UNIX + TICKS_TO_UNIX) * 1e7) as u64;
        let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
        let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        unsafe {
            FileTimeToSystemTime(&ft, &mut utc).ok()?;
            SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).ok()?;
        }
        Some(local)
    }

    pub fn from_local(local: &SYSTEMTIME) -> Option<f64> {
        let (mut utc, mut ft) = (SYSTEMTIME::default(), FILETIME::default());
        unsafe {
            TzSpecificLocalTimeToSystemTime(None, local, &mut utc).ok()?;
            SystemTimeToFileTime(&utc, &mut ft).ok()?;
        }
        let ticks = ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64;
        Some(ticks as f64 / 1e7 - TICKS_TO_UNIX - REFERENCE_UNIX)
    }

    fn text(buf: &[u16], n: i32) -> String {
        String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
    }

    pub fn time(st: &SYSTEMTIME) -> String {
        let mut buf = [0u16; 64];
        let n = unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(st), PCWSTR::null(), Some(&mut buf)) };
        text(&buf, n)
    }

    pub fn date(st: &SYSTEMTIME) -> String {
        let mut buf = [0u16; 64];
        let n = unsafe { GetDateFormatEx(PCWSTR::null(), DATE_SHORTDATE, Some(st), PCWSTR::null(), Some(&mut buf), PCWSTR::null()) };
        text(&buf, n)
    }
}

#[cfg(windows)]
impl LocalCalendar for SystemCalendar {
    fn local_day(&self, t: f64) -> i64 {
        match win::local(t) {
            Some(st) => days_from_civil(st.wYear as i64, st.wMonth as i64, st.wDay as i64),
            None => FixedOffset(0.0).local_day(t),
        }
    }

    fn start(&self, day: i64, minute: i64) -> Option<f64> {
        let (y, m, d) = civil_from_days(day);
        let st = windows::Win32::Foundation::SYSTEMTIME {
            wYear: y as u16, wMonth: m as u16, wDay: d as u16, wHour: (minute / 60) as u16,
            wMinute: (minute % 60) as u16, ..Default::default()
        };
        win::from_local(&st)
    }

    fn describe(&self, t: f64, now: f64) -> String {
        let Some(st) = win::local(t) else { return FixedOffset(0.0).describe(t, now) };
        let time = win::time(&st);
        match self.local_day(t) - self.local_day(now) {
            0 => time,
            1 => format!("Tomorrow, {time}"),
            _ => format!("{}, {time}", win::date(&st)),
        }
    }
}


/// `minute` after midnight in the user's own time format ("9:05 AM", "09:05").
#[cfg(windows)]
pub fn time_of_day(minute: i64) -> String {
    let st = windows::Win32::Foundation::SYSTEMTIME {
        wYear: 2001, wMonth: 1, wDay: 1, wHour: (minute / 60) as u16, wMinute: (minute % 60) as u16, ..Default::default()
    };
    let t = win::time(&st);
    if t.is_empty() { format!("{}:{:02}", minute / 60, minute % 60) } else { t }
}

// Off Windows the calendar is the system's time zone and the locale's 12 or 24-hour clock
// (deepfield_core::system_calendar), the one a Linux shell uses too.

#[cfg(not(windows))]
use deepfield_core::system_calendar::ZonedCalendar;

#[cfg(not(windows))]
pub fn local_time_string(t: f64) -> String {
    ZonedCalendar::system().local_time_string(t)
}

#[cfg(not(windows))]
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

#[cfg(not(windows))]
pub fn time_of_day(minute: i64) -> String {
    ZonedCalendar::system().time_of_day(minute)
}
