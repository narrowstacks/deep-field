//! Copy Diagnostics in the menu bar and tray menus: the version, system, GPU, a short summary of
//! the settings and the recent log, as text for a bug report. Nothing in it says where someone
//! is: Live Earth's place is left out, and home folders show as `~` (`log::scrub`).

use std::path::Path;

use serde_json::Value;

use crate::config::WallpaperConfig;
use crate::log;

/// The config keys that hold a place, left out of every summary.
const PLACE: [&str; 2] = ["homeLatitude", "homeLongitude"];

/// How many log lines a report ends with.
pub const LOG_LINES: usize = 150;

pub struct Report<'a> {
    /// "Deep Field 0.5.0" and the like; the core's version is added
    pub app: String,
    pub system: String,
    pub gpu: String,
    /// the app's own state: on the desktop, paused, the schedule, verbose logging
    pub facts: Vec<(String, String)>,
    pub config: Option<&'a WallpaperConfig>,
    pub log_dir: Option<&'a Path>,
}

/// The report as text, scrubbed with `home`.
pub fn report(r: &Report, home: Option<&str>) -> String {
    let mut s = format!("Deep Field diagnostics\nVersion: {} (core {})\nSystem: {}\nGPU: {}\n", r.app, env!("CARGO_PKG_VERSION"),
                        r.system, r.gpu);
    for (k, v) in &r.facts {
        s += &format!("{k}: {v}\n");
    }
    if let Some(c) = r.config {
        s += &format!("Settings: {}\n", settings_summary(c));
    }
    match r.log_dir {
        Some(dir) => {
            let lines = log::recent(dir, LOG_LINES, true);
            s += &format!("\nRecent log ({} logging is on):\n", if log::verbose() { "verbose" } else { "simple" });
            for l in lines {
                s += &l;
                s.push('\n');
            }
        }
        None => s += "\nNo log folder.\n",
    }
    log::scrub(&s, home)
}

fn as_object(c: &WallpaperConfig) -> serde_json::Map<String, Value> {
    match serde_json::to_value(c) {
        Ok(Value::Object(m)) => m,
        _ => serde_json::Map::new(),
    }
}

/// The scene, frame rate and pixel size, and the names of the settings changed from their
/// defaults (not their values, and never the place).
pub fn settings_summary(c: &WallpaperConfig) -> String {
    let (mine, defaults) = (as_object(c), as_object(&WallpaperConfig::default()));
    let mut changed: Vec<&str> =
        mine.iter().filter(|(k, v)| !PLACE.contains(&k.as_str()) && defaults.get(*k) != Some(v)).map(|(k, _)| k.as_str()).collect();
    changed.sort();
    let mut s = format!("{}, {} fps, pixel size {}", c.scene.raw(), c.fps, c.pixel_size);
    if c.home_from_device {
        s += ", Live Earth follows this computer's location";
    }
    if changed.is_empty() {
        s += "; nothing else changed from the defaults";
    } else {
        const SHOWN: usize = 40;
        s += &format!("; changed from the defaults: {}", changed.iter().take(SHOWN).copied().collect::<Vec<_>>().join(", "));
        if changed.len() > SHOWN {
            s += &format!(" and {} more", changed.len() - SHOWN);
        }
    }
    s
}

/// Every setting as JSON, without Live Earth's place (`deepfield logs --with-settings`).
pub fn settings_json(c: &WallpaperConfig) -> String {
    let mut m = as_object(c);
    for k in PLACE {
        m.remove(k);
    }
    serde_json::to_string_pretty(&Value::Object(m)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SceneKind;

    fn placed() -> WallpaperConfig {
        let mut c = WallpaperConfig::default();
        c.set_scene(SceneKind::LiveEarth);
        c.home_latitude = 51.4769;
        c.home_longitude = -0.0005;
        c.bloom = 1.25;
        c
    }

    #[test]
    fn summaries_never_hold_the_place() {
        let c = placed();
        let summary = settings_summary(&c);
        assert!(summary.starts_with("liveEarth, "), "{summary}");
        assert!(summary.contains("bloom") && summary.contains("scene"), "{summary}");
        assert!(!summary.contains("51.47") && !summary.contains("homeLatitude"), "{summary}");
        let json = settings_json(&c);
        assert!(json.contains("\"bloom\": 1.25") && !json.contains("51.47") && !json.contains("homeLongitude"));
        assert!(settings_summary(&WallpaperConfig::default()).ends_with("nothing else changed from the defaults"));
    }

    #[test]
    fn a_report_has_the_facts_settings_and_log_scrubbed() {
        let dir = std::env::temp_dir().join(format!("deepfield-diag-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut l = log::Log::new(Some(dir.clone()), "app", false, None);
        l.write(log::Level::Warn, "a", "couldn't read /Users/alex/Desktop/x.deepfield", std::time::SystemTime::now(), 0.0).unwrap();
        let c = placed();
        let r = Report {
            app: "Deep Field 9.9".into(),
            system: "macOS 26.1".into(),
            gpu: "Apple M4".into(),
            facts: vec![("Show on Desktop".into(), "on".into())],
            config: Some(&c),
            log_dir: Some(&dir),
        };
        let text = report(&r, Some("/Users/alex"));
        assert!(text.starts_with("Deep Field diagnostics\nVersion: Deep Field 9.9 (core "), "{text}");
        assert!(text.contains("\nGPU: Apple M4\nShow on Desktop: on\nSettings: liveEarth"), "{text}");
        assert!(text.contains("Recent log (") && text.contains("couldn't read ~/Desktop/x.deepfield"), "{text}");
        assert!(!text.contains("/Users/alex") && !text.contains("51.47"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
