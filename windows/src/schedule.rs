//! The schedule (`deepfield_core::schedule`), plus the system calendar it runs on here: Windows'
//! own time zone and the user's time and date formats (off Windows, the system zone and locale).

pub use deepfield_core::schedule::*;

/// The system's own time zone, and the user's own time and date formats.
pub struct SystemCalendar;

/// FILETIME counts 100 ns ticks from 1601.
#[cfg(any(windows, test))]
const TICKS_TO_UNIX: f64 = 11_644_473_600.0;

/// A moment (Swift reference seconds) as FILETIME ticks.
#[cfg(any(windows, test))]
fn ticks_from_reference(t: f64) -> u64 {
    ((t + REFERENCE_UNIX + TICKS_TO_UNIX) * 1e7) as u64
}

/// FILETIME ticks as a moment (Swift reference seconds).
#[cfg(any(windows, test))]
fn reference_from_ticks(ticks: u64) -> f64 {
    ticks as f64 / 1e7 - TICKS_TO_UNIX - REFERENCE_UNIX
}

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
        TIME_ZONE_INFORMATION,
    };

    use super::{civil_from_days, days_from_civil, reference_from_ticks, ticks_from_reference};

    /// The user's time zone.
    pub fn local(t: f64) -> Option<SYSTEMTIME> {
        local_in(None, t)
    }

    /// `t` on the clock of `zone` (None: the user's own, which tests can't set per call).
    pub fn local_in(zone: Option<&TIME_ZONE_INFORMATION>, t: f64) -> Option<SYSTEMTIME> {
        let ticks = ticks_from_reference(t);
        let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
        let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        unsafe {
            FileTimeToSystemTime(&ft, &mut utc).ok()?;
            SystemTimeToTzSpecificLocalTime(zone.map(|z| z as *const _), &utc, &mut local).ok()?;
        }
        Some(local)
    }

    /// The moment `local` reads on the clock of `zone`, by the "compatible" rule (the Mac, Linux's
    /// jiff, Temporal and RFC 5545 agree): a time in the repeated hour of autumn is the first
    /// occurrence, and one in the skipped hour of spring moves on by the gap's length, so 2:30
    /// becomes 3:30 daylight time. Windows reads a skipped time as daylight time, which lands an
    /// hour early (1:30 standard), so the gap is added back when the result reads differently.
    pub fn from_local_in(zone: Option<&TIME_ZONE_INFORMATION>, local: &SYSTEMTIME) -> Option<f64> {
        let (mut utc, mut ft) = (SYSTEMTIME::default(), FILETIME::default());
        unsafe {
            TzSpecificLocalTimeToSystemTime(zone.map(|z| z as *const _), local, &mut utc).ok()?;
            SystemTimeToFileTime(&utc, &mut ft).ok()?;
        }
        let ticks = ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64;
        let t = reference_from_ticks(ticks);
        let wall = |st: &SYSTEMTIME| {
            days_from_civil(st.wYear as i64, st.wMonth as i64, st.wDay as i64) * 1440 + st.wHour as i64 * 60 + st.wMinute as i64
        };
        match local_in(zone, t) {
            Some(back) => Some(t + (wall(local) - wall(&back)) as f64 * 60.0),
            None => Some(t),
        }
    }

    /// The local calendar day `t` falls on, or None when Windows can't convert it.
    pub fn local_day_in(zone: Option<&TIME_ZONE_INFORMATION>, t: f64) -> Option<i64> {
        let st = local_in(zone, t)?;
        Some(days_from_civil(st.wYear as i64, st.wMonth as i64, st.wDay as i64))
    }

    /// `minute` after midnight on local `day`, as the moment it is on the clock of `zone`.
    pub fn start_in(zone: Option<&TIME_ZONE_INFORMATION>, day: i64, minute: i64) -> Option<f64> {
        let (y, m, d) = civil_from_days(day);
        let st = SYSTEMTIME {
            wYear: y as u16, wMonth: m as u16, wDay: d as u16, wHour: (minute / 60) as u16,
            wMinute: (minute % 60) as u16, ..Default::default()
        };
        from_local_in(zone, &st)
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
        win::local_day_in(None, t).unwrap_or_else(|| FixedOffset(0.0).local_day(t))
    }

    fn start(&self, day: i64, minute: i64) -> Option<f64> {
        win::start_in(None, day, minute)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filetime_ticks_round_trip() {
        // the Swift reference date, 2001-01-01 UTC, is 978307200 s after 1970 and 12622780800 s after 1601
        assert_eq!(ticks_from_reference(0.0), 126_227_808_000_000_000);
        assert_eq!(reference_from_ticks(126_227_808_000_000_000), 0.0);
        for t in [-1.0e9, -86_400.5, 0.0, 1.5, 7.0e8, 8.0e8, 2.0e9] {
            let back = reference_from_ticks(ticks_from_reference(t));
            assert!((back - t).abs() < 2e-6, "{t} came back as {back}");
        }
    }

    /// The system calendar against a fixed zone, US Pacific with the rules since 2007. The
    /// `SystemTimeToTzSpecificLocalTime` and `TzSpecificLocalTimeToSystemTime` calls take the zone
    /// as an argument, so the tests don't touch the process-wide one.
    #[cfg(windows)]
    mod zone {
        use super::super::win;
        use super::super::{days_from_civil, REFERENCE_UNIX};
        use windows::Win32::Foundation::SYSTEMTIME;
        use windows::Win32::System::Time::TIME_ZONE_INFORMATION;

        fn pacific() -> TIME_ZONE_INFORMATION {
            let rule = |month, week, hour| SYSTEMTIME {
                wMonth: month, wDayOfWeek: 0, wDay: week, wHour: hour, ..Default::default()
            };
            TIME_ZONE_INFORMATION {
                Bias: 480,
                StandardDate: rule(11, 1, 2),
                StandardBias: 0,
                DaylightDate: rule(3, 2, 2),
                DaylightBias: -60,
                ..Default::default()
            }
        }

        /// A UTC moment, in Swift reference seconds.
        fn utc(y: i64, m: i64, d: i64, hour: f64) -> f64 {
            days_from_civil(y, m, d) as f64 * 86_400.0 + hour * 3600.0 - REFERENCE_UNIX
        }

        fn day(y: i64, m: i64, d: i64) -> i64 {
            days_from_civil(y, m, d)
        }

        const HOUR: f64 = 3600.0;

        #[test]
        fn an_ordinary_day_round_trips() {
            let z = pacific();
            for (y, m, d) in [(2024, 1, 15), (2024, 3, 9), (2024, 3, 11), (2024, 7, 4), (2024, 11, 2), (2024, 11, 4), (2025, 3, 8)] {
                for minute in [0, 1, 9 * 60 + 5, 12 * 60, 23 * 60 + 59] {
                    let t = win::start_in(Some(&z), day(y, m, d), minute).unwrap();
                    assert_eq!(win::local_day_in(Some(&z), t), Some(day(y, m, d)), "{y}-{m}-{d} {minute}");
                    let st = win::local_in(Some(&z), t).unwrap();
                    assert_eq!((st.wHour as i64) * 60 + st.wMinute as i64, minute, "{y}-{m}-{d} {minute}");
                }
            }
            // 9:00 is eight hours behind UTC in winter and seven in summer
            assert_eq!(win::start_in(Some(&z), day(2024, 1, 15), 540), Some(utc(2024, 1, 15, 17.0)));
            assert_eq!(win::start_in(Some(&z), day(2024, 7, 4), 540), Some(utc(2024, 7, 4, 16.0)));
        }

        #[test]
        fn the_local_day_follows_the_zone_not_utc() {
            let z = pacific();
            // 05:00 UTC is 21:00 (winter) or 22:00 (summer) the evening before
            assert_eq!(win::local_day_in(Some(&z), utc(2024, 1, 15, 5.0)), Some(day(2024, 1, 14)));
            assert_eq!(win::local_day_in(Some(&z), utc(2024, 7, 4, 5.0)), Some(day(2024, 7, 3)));
            // and the day turns over at 08:00 / 07:00 UTC
            assert_eq!(win::local_day_in(Some(&z), utc(2024, 1, 15, 7.99)), Some(day(2024, 1, 14)));
            assert_eq!(win::local_day_in(Some(&z), utc(2024, 1, 15, 8.0)), Some(day(2024, 1, 15)));
            assert_eq!(win::local_day_in(Some(&z), utc(2024, 7, 4, 6.99)), Some(day(2024, 7, 3)));
            assert_eq!(win::local_day_in(Some(&z), utc(2024, 7, 4, 7.0)), Some(day(2024, 7, 4)));
        }

        #[test]
        fn the_change_days_are_23_and_25_hours_long() {
            let z = pacific();
            let len = |y, m, d| {
                win::start_in(Some(&z), day(y, m, d) + 1, 0).unwrap() - win::start_in(Some(&z), day(y, m, d), 0).unwrap()
            };
            assert_eq!(len(2024, 3, 10), 23.0 * HOUR);
            assert_eq!(len(2024, 11, 3), 25.0 * HOUR);
            assert_eq!(len(2024, 3, 9), 24.0 * HOUR);
            assert_eq!(len(2024, 11, 4), 24.0 * HOUR);
            // 2025: the second Sunday in March is the 9th, the first in November the 2nd
            assert_eq!(len(2025, 3, 9), 23.0 * HOUR);
            assert_eq!(len(2025, 11, 2), 25.0 * HOUR);
        }

        /// 2:30 on 2024-03-10 never happens: the clocks go from 2:00 to 3:00. A timed entry set
        /// for such a time moves forward by the gap, to 3:30 daylight time (10:30 UTC), the same as
        /// the Mac, Linux and `jiff`'s default. Windows alone would read it as 1:30 standard.
        #[test]
        fn a_time_in_the_spring_gap_moves_forward_by_the_gap() {
            let z = pacific();
            let t = win::start_in(Some(&z), day(2024, 3, 10), 2 * 60 + 30).expect("the gap has no failure");
            assert_eq!(t, utc(2024, 3, 10, 10.5));
            let st = win::local_in(Some(&z), t).unwrap();
            assert_eq!((st.wDay, st.wHour, st.wMinute), (10, 3, 30));
            // the edges: 2:00 and 3:00 are both 3:00, and 1:59 is itself
            assert_eq!(win::start_in(Some(&z), day(2024, 3, 10), 2 * 60), Some(utc(2024, 3, 10, 10.0)));
            assert_eq!(win::start_in(Some(&z), day(2024, 3, 10), 3 * 60), Some(utc(2024, 3, 10, 10.0)));
            assert_eq!(win::start_in(Some(&z), day(2024, 3, 10), 60 + 59), Some(utc(2024, 3, 10, 9.0) + 59.0 * 60.0));
        }

        /// 1:30 on 2024-11-03 happens twice, 8:30 UTC (daylight) and 9:30 UTC (standard). Windows
        /// gives the first, the same as the Mac and `jiff`'s default for an ambiguous time.
        #[test]
        fn a_time_in_the_autumn_overlap_is_the_first_one() {
            let z = pacific();
            let t = win::start_in(Some(&z), day(2024, 11, 3), 60 + 30).unwrap();
            assert_eq!(t, utc(2024, 11, 3, 8.5));
            // both occurrences read back as 1:30
            for h in [8.5, 9.5] {
                let st = win::local_in(Some(&z), utc(2024, 11, 3, h)).unwrap();
                assert_eq!((st.wDay, st.wHour, st.wMinute), (3, 1, 30));
            }
        }

        #[test]
        fn a_zone_without_daylight_time_has_no_gap() {
            let z = TIME_ZONE_INFORMATION { Bias: -60, ..Default::default() };
            for (m, d) in [(3, 10), (3, 31), (10, 27), (11, 3)] {
                let t = win::start_in(Some(&z), day(2024, m, d), 2 * 60 + 30).unwrap();
                assert_eq!(t, utc(2024, m, d, 1.5));
            }
        }
    }
}
