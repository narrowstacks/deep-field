//! The tray menu without the tray: its items, what each does, their titles and when they're
//! checked, and the request file that opens the Customize window on one of its dialogs. The host
//! draws it with its own tray library (tray-icon on Windows) and hands back a `TrayAction` for
//! each click.

use std::path::PathBuf;

use deepfield_core::config::{SceneKind, WallpaperConfig, PIXEL_SIZES};
use deepfield_core::presets::PresetStore;
use deepfield_core::schedule::{Mode, WallpaperSchedule};

pub enum TrayAction {
    /// Show on Desktop: the scene behind the icons, or the desktop picture back
    ToggleWallpaper,
    Customize,
    Scene(SceneKind),
    /// a saved preset, by id
    Preset(String),
    /// asks the Customize window to save, import or export (see `customize_request_path`)
    Request(&'static str),
    /// turns the schedule on or off (or, with nothing in it yet, opens it in Customize)
    ToggleSchedule,
    /// the schedule's next entry now
    SkipSchedule,
    PixelSize(i64),
    /// Use Scene on Lock Screen
    ToggleLockScreen,
    TogglePause,
    EditSettings,
    /// Troubleshooting: the log folder in the file manager
    ShowLogs,
    /// Troubleshooting's Verbose Logging
    ToggleVerbose,
    /// Troubleshooting: version, system, GPU, settings and the recent log on the clipboard
    CopyDiagnostics,
    /// the updater's check, in a copy that can update itself
    CheckForUpdates,
    Quit,
}

/// The menu's fixed items (the scenes, pixel sizes, presets and preset requests are lists).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    ShowOnDesktop,
    Pause,
    Customize,
    Schedule,
    Skip,
    LockScreen,
    Guide,
    EditSettings,
    ShowLogs,
    Verbose,
    CopyDiagnostics,
    CheckForUpdates,
    Quit,
}

impl Item {
    /// The title it starts with (Pause and the schedule's toggle change theirs: `pause_title`,
    /// `schedule_title`).
    pub fn title(self) -> &'static str {
        match self {
            Item::ShowOnDesktop => "Show on Desktop",
            Item::Pause => pause_title(false),
            Item::Customize => "Customize...",
            Item::Schedule => "Change on Schedule",
            Item::Skip => "Next in Schedule",
            Item::LockScreen => "Use Scene on Lock Screen",
            Item::Guide => "Welcome Guide...",
            Item::EditSettings => "Edit Settings File...",
            Item::ShowLogs => "Show Logs",
            Item::Verbose => "Verbose Logging",
            Item::CopyDiagnostics => "Copy Diagnostics",
            Item::CheckForUpdates => "Check for Updates...",
            Item::Quit => "Quit Deep Field",
        }
    }

    pub fn action(self) -> TrayAction {
        match self {
            Item::ShowOnDesktop => TrayAction::ToggleWallpaper,
            Item::Pause => TrayAction::TogglePause,
            Item::Customize => TrayAction::Customize,
            Item::Schedule => TrayAction::ToggleSchedule,
            Item::Skip => TrayAction::SkipSchedule,
            Item::LockScreen => TrayAction::ToggleLockScreen,
            Item::Guide => TrayAction::Request("welcome"),
            Item::EditSettings => TrayAction::EditSettings,
            Item::ShowLogs => TrayAction::ShowLogs,
            Item::Verbose => TrayAction::ToggleVerbose,
            Item::CopyDiagnostics => TrayAction::CopyDiagnostics,
            Item::CheckForUpdates => TrayAction::CheckForUpdates,
            Item::Quit => TrayAction::Quit,
        }
    }
}

/// The Scene submenu: the ported scenes, checked when showing.
pub fn scenes() -> Vec<SceneKind> {
    SceneKind::all().iter().copied().filter(|s| s.is_ported()).collect()
}

/// The Pixel Size submenu: each size and its title, checked when it's the setting.
pub fn pixel_sizes() -> impl Iterator<Item = (i64, String)> {
    PIXEL_SIZES.iter().map(|&n| (n, format!("{n} px")))
}

pub fn scene_checked(scene: SceneKind, c: &WallpaperConfig) -> bool {
    scene == c.scene
}

pub fn pixel_size_checked(n: i64, c: &WallpaperConfig) -> bool {
    n == c.pixel_size
}

pub fn pause_title(paused: bool) -> &'static str {
    if paused { "Resume Animation" } else { "Pause Animation" }
}

/// With nothing scheduled yet the toggle opens Customize to set it up.
pub fn schedule_title(s: &WallpaperSchedule) -> &'static str {
    if s.entries.is_empty() { "Set Up Schedule..." } else { "Change on Schedule" }
}

/// Next in Schedule shows only while a rotation of two or more runs (the Mac's menu).
pub fn shows_skip(s: &WallpaperSchedule) -> bool {
    s.enabled && s.mode == Mode::Rotate && s.entries.len() > 1
}

/// The Presets submenu's item with no presets saved (not clickable).
pub const NO_PRESETS: &str = "No saved presets yet";

/// The requests after the presets in their submenu, and their titles.
pub const PRESET_REQUESTS: [(&str, &str); 3] = [
    ("save-preset", "Save Current Settings as Preset..."),
    ("import-preset", "Import Preset..."),
    ("export-preset", "Export Current Settings..."),
];

/// The id of the preset that is the current look, whose item is checked.
pub fn current_preset(store: &PresetStore, c: &WallpaperConfig) -> Option<String> {
    store.current(c).map(|p| p.id.clone())
}

/// Where the tray asks the Customize window to open one of its preset dialogs, or the Schedule
/// section to set one up: the request's name, read and removed by the window within half a
/// second, whether it was open already or is just starting.
pub fn customize_request_path() -> PathBuf {
    deepfield_core::config_store::dir().join("customize-request")
}

/// Leaves `request` for the Customize window (`customize_request_path`); the host opens it.
pub fn write_customize_request(request: &str) {
    let _ = std::fs::create_dir_all(deepfield_core::config_store::dir());
    let _ = std::fs::write(customize_request_path(), request);
}

#[cfg(test)]
mod tests {
    use super::*;
    use deepfield_core::schedule::{ScheduleEntry, ScheduleTarget};

    #[test]
    fn the_guide_asks_customize_for_the_welcome() {
        assert!(matches!(Item::Guide.action(), TrayAction::Request("welcome")));
        assert!(matches!(Item::Quit.action(), TrayAction::Quit));
    }

    #[test]
    fn the_schedule_items_follow_the_schedule() {
        let mut s = WallpaperSchedule::default();
        assert_eq!(schedule_title(&s), "Set Up Schedule...");
        assert!(!shows_skip(&s));
        let entry = || ScheduleEntry::new(ScheduleTarget::Scene { kind: SceneKind::GasGiant });
        s.entries = vec![entry(), entry()];
        s.enabled = true;
        s.mode = Mode::Rotate;
        assert_eq!(schedule_title(&s), "Change on Schedule");
        assert!(shows_skip(&s));
        s.entries.truncate(1);
        assert!(!shows_skip(&s));
    }

    #[test]
    fn only_ported_scenes_are_listed() {
        assert!(scenes().iter().all(|s| s.is_ported()));
        assert!(!scenes().is_empty());
    }
}
