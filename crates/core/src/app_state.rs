//! What the Mac keeps in UserDefaults beside the config: whether the scene is on the desktop
//! (`wallpaperEnabled`, the menu's Show on Desktop) and whether the welcome guide has been seen.
//! Kept in app-state.json in `config_store::dir()` (%APPDATA%\DeepField on Windows), which the wallpaper and the Customize window both
//! read: the guide's Set as Wallpaper turns the desktop on from the other process.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppState {
    /// Off until the first launch's guide finishes with Set as Wallpaper, so nothing changes under
    /// someone who only opened the app to look.
    pub wallpaper_enabled: bool,
    /// Set when the guide finishes through one of its buttons, not as it opens: one that never
    /// opened (Customize failed to start) or was closed with the X comes back.
    pub welcome_shown: bool,
    /// Troubleshooting's Detailed Logs: the log keeps detail too (`crate::log`).
    pub verbose_logging: bool,
    /// Troubleshooting's Draw When Windows Cover the Desktop (Windows): every screen keeps drawing under
    /// other windows, for a see-through overlay that would otherwise count as covering it.
    pub ignore_occlusion: bool,
    /// Linux's Check for Updates Automatically: the daily look for a newer version (the Mac's
    /// SUEnableAutomaticChecks, on by default there too; Windows keeps WinSparkle's own).
    pub check_for_updates: bool,
    /// When that check last ran, in Unix seconds, so once a day holds across restarts.
    pub last_update_check: Option<u64>,
    /// The newest version a check found, so a version is announced once and the tray offers it
    /// again after a restart, also offline.
    pub latest_version: Option<String>,
}

impl Default for AppState {
    fn default() -> AppState {
        AppState {
            wallpaper_enabled: true,
            welcome_shown: false,
            verbose_logging: false,
            ignore_occlusion: false,
            check_for_updates: true,
            last_update_check: None,
            latest_version: None,
        }
    }
}

pub fn path() -> PathBuf {
    crate::config_store::dir().join("app-state.json")
}

fn parse(text: std::io::Result<String>) -> Result<AppState, String> {
    serde_json::from_str(&text.map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

impl AppState {
    /// What a first launch saves before the guide opens: the desktop as it was, the guide unseen.
    pub fn first_launch() -> AppState {
        AppState { wallpaper_enabled: false, welcome_shown: false, ..Default::default() }
    }

    /// Whether the wallpaper opens the guide as it starts: while it hasn't been finished and
    /// nothing is on the desktop. Once the desktop is on (from Customize or the tray) the guide
    /// has nothing left to do, so it doesn't come back at every sign-in.
    pub fn guide_due(&self) -> bool {
        !self.welcome_shown && !self.wallpaper_enabled
    }

    /// Show on Desktop, from any control (Customize, the tray, the command line). Turning it on
    /// does the guide's job, so the guide counts as seen and stays away if it's turned off later.
    pub fn set_on_desktop(&mut self, on: bool) {
        self.wallpaper_enabled = on;
        if on {
            self.welcome_shown = true;
        }
    }

    pub fn load() -> AppState {
        parse(std::fs::read_to_string(path())).unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::store::write_atomic(&path(), &text)
    }

    /// Changes one field and saves, reading the file first so the other process's change to the
    /// other field isn't written over.
    pub fn update(f: impl FnOnce(&mut AppState)) -> AppState {
        let mut s = AppState::load();
        f(&mut s);
        if let Err(e) = s.save() {
            crate::log_warn!("couldn't save {}: {e}", path().display());
        }
        s
    }
}

/// True on a first launch: no saved settings, presets or schedule, and the guide not yet seen.
/// Worked out once at startup, before anything saves (the config store writes its defaults).
pub fn is_first_launch() -> bool {
    let dir = crate::config_store::dir();
    !["app-state.json", "config.json", "presets.json", "schedule.json"].iter().any(|f| dir.join(f).exists())
}

/// Notices the file changing underneath.
pub struct Watcher(crate::store::Watcher);

impl Default for Watcher {
    fn default() -> Watcher {
        Watcher::new()
    }
}

impl Watcher {
    pub fn new() -> Watcher {
        let mut w = crate::store::Watcher::new(path());
        w.mark_seen();
        Watcher(w)
    }

    /// The state, when the file changed since the last look and reads.
    pub fn poll(&mut self) -> Option<AppState> {
        self.0.read(parse).ok().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guide_comes_back_until_it_finishes_or_the_desktop_is_on() {
        let mut s = AppState::first_launch();
        // a first launch opens the guide, and closing it with the X changes nothing, so it opens
        // again at the next start
        assert!(s.guide_due());
        // Not Now
        s.welcome_shown = true;
        assert!(!s.guide_due());
        // closed with the X, then the desktop turned on from Customize or the tray, and off again
        let mut on = AppState::first_launch();
        on.set_on_desktop(true);
        assert!(!on.guide_due());
        on.set_on_desktop(false);
        assert!(!on.guide_due(), "turned off later, the guide stays away");
        assert!(!on.wallpaper_enabled);
        // turning it off never marks the guide seen
        let mut off = AppState::first_launch();
        off.set_on_desktop(false);
        assert!(off.guide_due());
        // an older state file without the field, or none at all, has the desktop on
        assert!(!AppState::default().guide_due());
        assert!(!parse(Ok("{}".into())).unwrap().guide_due());
    }

    #[test]
    fn ignoring_covering_windows_is_off_until_turned_on_and_kept() {
        let old = r#"{"wallpaperEnabled": true, "welcomeShown": true, "verboseLogging": false}"#;
        assert!(!parse(Ok(old.into())).unwrap().ignore_occlusion);
        let on = AppState { ignore_occlusion: true, ..Default::default() };
        let text = serde_json::to_string(&on).unwrap();
        assert!(text.contains("\"ignoreOcclusion\":true"), "{text}");
        assert!(parse(Ok(text)).unwrap().ignore_occlusion);
    }

    #[test]
    fn the_update_check_is_on_in_an_older_state_file() {
        let old = r#"{"wallpaperEnabled": true, "welcomeShown": true}"#;
        let s = parse(Ok(old.into())).unwrap();
        assert!(s.check_for_updates);
        assert_eq!((s.last_update_check, s.latest_version), (None, None));
        let kept = AppState { check_for_updates: false, last_update_check: Some(5), latest_version: Some("1.0.0".into()), ..Default::default() };
        assert_eq!(parse(Ok(serde_json::to_string(&kept).unwrap())).unwrap(), kept);
    }
}
