//! The schedule's calendar on a Unix desktop: the system's time zone, with its daylight saving
//! rules, and 12 or 24-hour times by the user's locale. (Windows has its own, in `crates/windows/`, on
//! Win32; the Mac's is Foundation's, behind ffi.) Behind the `system-calendar` feature, so the
//! Mac library doesn't carry a time zone database reader it never calls.

use std::ffi::OsString;

use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::Timestamp;

use crate::schedule::{civil_from_days, days_from_civil, LocalCalendar, REFERENCE_UNIX};
use crate::tr;

/// A time zone and a clock style. `system()` reads both from the environment each time it's
/// called (`TZ`, else `/etc/localtime`; `LC_ALL`, `LC_TIME`, `LANG`), so a change of zone while
/// the wallpaper runs is followed, as on Windows (jiff holds the zone for five minutes, so a
/// travelling laptop catches up within that).
pub struct ZonedCalendar {
    tz: TimeZone,
    twelve_hour: bool,
}

impl ZonedCalendar {
    pub fn new(tz: TimeZone, twelve_hour: bool) -> ZonedCalendar {
        ZonedCalendar { tz, twelve_hour }
    }

    pub fn system() -> ZonedCalendar {
        ZonedCalendar::new(TimeZone::system(), uses_12_hour(&locale(|k| std::env::var_os(k))))
    }

    /// `t` (Swift reference seconds) as local civil time.
    fn civil(&self, t: f64) -> Option<DateTime> {
        let ts = Timestamp::from_second((t + REFERENCE_UNIX).floor() as i64).ok()?;
        Some(self.tz.to_datetime(ts))
    }

    /// `minute` after midnight as a time of day, "9:05 AM" or "09:05".
    pub fn time_of_day(&self, minute: i64) -> String {
        let (h, m) = (minute.div_euclid(60), minute.rem_euclid(60));
        if self.twelve_hour {
            let h12 = if h % 12 == 0 { 12 } else { h % 12 };
            format!("{h12}:{m:02} {}", if h % 24 < 12 { "AM" } else { "PM" })
        } else {
            format!("{:02}:{m:02}", h % 24)
        }
    }

    /// A moment as a time of day, empty if it's out of range.
    pub fn local_time_string(&self, t: f64) -> String {
        self.civil(t).map(|c| self.time_of_day(c.hour() as i64 * 60 + c.minute() as i64)).unwrap_or_default()
    }
}

impl LocalCalendar for ZonedCalendar {
    fn local_day(&self, t: f64) -> i64 {
        match self.civil(t) {
            Some(c) => days_from_civil(c.year() as i64, c.month() as i64, c.day() as i64),
            None => ((t + REFERENCE_UNIX) / 86_400.0).floor() as i64,
        }
    }

    /// A time that doesn't exist (the hour skipped when the clocks go forward) is the moment the
    /// clock would have shown it had it kept running, an hour on; one that happens twice (clocks
    /// going back) is the first of them, so an entry runs once a day either way.
    fn start(&self, day: i64, minute: i64) -> Option<f64> {
        if !(0..1440).contains(&minute) {
            return None;
        }
        let (y, m, d) = civil_from_days(day);
        let date = Date::new(i16::try_from(y).ok()?, i8::try_from(m).ok()?, i8::try_from(d).ok()?).ok()?;
        let local = date.at((minute / 60) as i8, (minute % 60) as i8, 0, 0);
        let ts = self.tz.to_ambiguous_timestamp(local).compatible().ok()?;
        Some(ts.as_second() as f64 - REFERENCE_UNIX)
    }

    fn describe(&self, t: f64, now: f64) -> String {
        let Some(c) = self.civil(t) else { return String::new() };
        let time = self.time_of_day(c.hour() as i64 * 60 + c.minute() as i64);
        match self.local_day(t) - self.local_day(now) {
            0 => time,
            1 => tr!("schedule-tomorrow", time = &time),
            _ => tr!("schedule-date-time", date = &format!("{:04}-{:02}-{:02}", c.year(), c.month(), c.day()), time = &time),
        }
    }
}

/// The locale that decides time formats: the first of `LC_ALL`, `LC_TIME` and `LANG` that is set
/// and not empty (the order libc uses).
fn locale(get: impl Fn(&str) -> Option<OsString>) -> String {
    ["LC_ALL", "LC_TIME", "LANG"]
        .iter()
        .filter_map(|k| get(k))
        .map(|v| v.to_string_lossy().into_owned())
        .find(|v| !v.is_empty())
        .unwrap_or_default()
}

/// Whether a locale name ("en_US.UTF-8", "de_DE@euro") writes times on a 12-hour clock. This
/// is a short list of the locales that do, from glibc's time formats, not a full locale
/// database: most of the world, and the C locale, use 24 hours.
pub fn uses_12_hour(locale: &str) -> bool {
    let name = locale.split(['.', '@']).next().unwrap_or("");
    let (lang, territory) = name.split_once('_').unwrap_or((name, ""));
    match lang {
        "en" => matches!(territory, "" | "US" | "CA" | "AU" | "NZ" | "PH" | "IN" | "HK" | "SG"),
        "es" => matches!(territory, "US" | "MX" | "CO" | "VE" | "PR"),
        "zh" => matches!(territory, "TW" | "HK"),
        "fr" => territory == "CA",
        "ko" | "hi" | "ar" => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cal(zone: &str, twelve: bool) -> ZonedCalendar {
        ZonedCalendar::new(TimeZone::get(zone).expect("system tz database"), twelve)
    }

    /// Swift reference seconds for a UTC date and time.
    fn utc(y: i64, mo: i64, d: i64, h: i64, mi: i64) -> f64 {
        (days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60) as f64 - REFERENCE_UNIX
    }

    #[test]
    fn local_day_and_time_follow_the_zone() {
        let ny = cal("America/New_York", false);
        // 03:30 UTC on 1 Mar is 22:30 on 28 Feb in New York (EST); 23:30 UTC on 9 Mar is 19:30
        // EDT, since the clocks went forward on the 8th
        let t = utc(2026, 3, 1, 3, 30);
        assert_eq!(ny.local_day(t), days_from_civil(2026, 2, 28));
        assert_eq!(ny.local_time_string(t), "22:30");
        let t = utc(2026, 3, 9, 23, 30);
        assert_eq!(ny.local_time_string(t), "19:30");
        assert_eq!(cal("Asia/Kolkata", false).local_time_string(utc(2026, 1, 1, 0, 0)), "05:30");
    }

    #[test]
    fn spring_forward_day_is_23_hours_and_a_skipped_time_moves_on() {
        let ny = cal("America/New_York", false);
        let day = days_from_civil(2026, 3, 8);
        let at = |h: i64, m: i64|ny.start(day, h * 60 + m).unwrap();
        // 1:00 EST is 06:00 UTC; 3:00 EDT is 07:00 UTC, an hour later
        assert_eq!(at(1, 0), utc(2026, 3, 8, 6, 0));
        assert_eq!(at(3, 0), utc(2026, 3, 8, 7, 0));
        // 2:30 doesn't exist: it falls at 3:30 EDT
        assert_eq!(at(2, 30), utc(2026, 3, 8, 7, 30));
        // midnight to midnight is 23 hours that day
        assert_eq!(ny.start(day + 1, 0).unwrap() - at(0, 0), 23.0 * 3600.0);
        // and every start lands on the day it was asked for
        assert_eq!(ny.local_day(at(2, 30)), day);
    }

    #[test]
    fn fall_back_day_is_25_hours_and_a_repeated_time_is_the_first() {
        let ny = cal("America/New_York", false);
        let day = days_from_civil(2026, 11, 1);
        // 1:30 happens at 05:30 UTC (EDT) and again at 06:30 UTC (EST); the first one
        assert_eq!(ny.start(day, 90).unwrap(), utc(2026, 11, 1, 5, 30));
        assert_eq!(ny.start(day + 1, 0).unwrap() - ny.start(day, 0).unwrap(), 25.0 * 3600.0);
        // both of the repeated 1:30s are the same local day and time of day
        assert_eq!(ny.local_day(utc(2026, 11, 1, 6, 30)), day);
        assert_eq!(ny.local_time_string(utc(2026, 11, 1, 6, 30)), "01:30");
        // a minute out of a day's range has no start
        assert_eq!(ny.start(day, 1440), None);
        assert_eq!(ny.start(day, -1), None);
    }

    #[test]
    fn southern_hemisphere_and_half_hour_zones() {
        // Sydney is on daylight time in January (UTC+11) and standard in July (UTC+10)
        let syd = cal("Australia/Sydney", false);
        assert_eq!(syd.start(days_from_civil(2026, 1, 15), 0).unwrap(), utc(2026, 1, 14, 13, 0));
        assert_eq!(syd.start(days_from_civil(2026, 7, 15), 0).unwrap(), utc(2026, 7, 14, 14, 0));
    }

    #[test]
    fn describe_says_today_tomorrow_or_the_date_in_local_time() {
        let la = cal("America/Los_Angeles", true);
        // 2026-06-10 17:00 PDT is 00:00 UTC on the 11th
        let now = utc(2026, 6, 11, 0, 0);
        assert_eq!(la.describe(utc(2026, 6, 11, 3, 5), now), "8:05 PM");
        assert_eq!(la.describe(utc(2026, 6, 11, 17, 0), now), "Tomorrow, 10:00 AM");
        assert_eq!(la.describe(utc(2026, 6, 14, 7, 0), now), "2026-06-14, 12:00 AM");
    }

    #[test]
    fn twelve_and_twenty_four_hour_times() {
        let (a, b) = (cal("UTC", true), cal("UTC", false));
        for (minute, twelve, twenty_four) in
            [(0, "12:00 AM", "00:00"), (5, "12:05 AM", "00:05"), (9 * 60 + 5, "9:05 AM", "09:05"), (12 * 60, "12:00 PM", "12:00"), (21 * 60 + 41, "9:41 PM", "21:41")]
        {
            assert_eq!((a.time_of_day(minute), b.time_of_day(minute)), (twelve.to_string(), twenty_four.to_string()));
        }
    }

    #[test]
    fn locales_pick_the_clock() {
        for l in ["en_US.UTF-8", "en_CA", "en_AU.UTF-8", "en", "ko_KR.UTF-8", "es_MX.UTF-8", "ar_EG", "fr_CA.UTF-8"] {
            assert!(uses_12_hour(l), "{l}");
        }
        for l in ["", "C", "POSIX", "C.UTF-8", "en_GB.UTF-8", "en_IE", "de_DE@euro", "fr_FR.UTF-8", "ja_JP.UTF-8", "zh_CN.UTF-8", "ru_RU"] {
            assert!(!uses_12_hour(l), "{l}");
        }
    }

    #[test]
    fn the_first_set_locale_variable_wins() {
        let env = |pairs: Vec<(&'static str, &'static str)>| {
            move |name: &str| pairs.iter().find(|(k, _)| *k == name).map(|(_, v)| OsString::from(*v))
        };
        assert_eq!(locale(env(vec![("LANG", "en_US.UTF-8"), ("LC_TIME", "de_DE.UTF-8"), ("LC_ALL", "fr_FR")])), "fr_FR");
        assert_eq!(locale(env(vec![("LANG", "en_US.UTF-8"), ("LC_TIME", "de_DE.UTF-8")])), "de_DE.UTF-8");
        // an empty LC_ALL counts as unset
        assert_eq!(locale(env(vec![("LANG", "en_US.UTF-8"), ("LC_ALL", "")])), "en_US.UTF-8");
        assert_eq!(locale(env(vec![])), "");
    }

    /// The real `TZ` variable, in this one test (nothing else here reads the environment).
    #[test]
    fn the_system_zone_follows_tz() {
        let before = std::env::var_os("TZ");
        // 23:00 UTC on the 15th is still the 15th in New York and already the 16th in Tokyo
        let t = utc(2026, 1, 15, 23, 0);
        std::env::set_var("TZ", "America/New_York");
        jiff::tz::reset_system_time_zone_cache();
        let ny = ZonedCalendar::system().local_day(t);
        std::env::set_var("TZ", "Asia/Tokyo");
        jiff::tz::reset_system_time_zone_cache();
        let tokyo = ZonedCalendar::system().local_day(t);
        match before {
            Some(v) => std::env::set_var("TZ", v),
            None => std::env::remove_var("TZ"),
        }
        jiff::tz::reset_system_time_zone_cache();
        assert_eq!((ny, tokyo), (days_from_civil(2026, 1, 15), days_from_civil(2026, 1, 16)));
    }
}
