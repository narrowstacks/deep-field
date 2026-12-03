//! The tray menu without the tray: its items, what each does, their titles and when they're
//! checked, and the request file that opens the Customize window on one of its dialogs. The host
//! draws it with its own tray library (tray-icon on Windows) and hands back a `TrayAction` for
//! each click.

use std::path::PathBuf;

use deepfield_core::config::{SceneKind, WallpaperConfig, PIXEL_SIZES};
use deepfield_core::presets::PresetStore;
use deepfield_core::schedule::{Mode, WallpaperSchedule};
use deepfield_render::recovery::Trouble;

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
    /// Troubleshooting's Draw Under Covering Windows
    ToggleIgnoreOcclusion,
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
    /// Keeps every screen drawing under windows that seem to cover it: a full-screen see-through
    /// overlay (capture and overlay tools) otherwise stops it, as `DEEPFIELD_IGNORE_OCCLUSION` does.
    IgnoreOcclusion,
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
            Item::IgnoreOcclusion => "Draw Under Covering Windows",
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
            Item::IgnoreOcclusion => TrayAction::ToggleIgnoreOcclusion,
            Item::CopyDiagnostics => TrayAction::CopyDiagnostics,
            Item::CheckForUpdates => TrayAction::CheckForUpdates,
            Item::Quit => TrayAction::Quit,
        }
    }
}

/// The Scene submenu: the scenes the Customize window lists, checked when showing.
pub fn scenes() -> Vec<SceneKind> {
    SceneKind::listed()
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

/// What the icon's tooltip can report, each until it clears, in the order shown: the most
/// urgent first, since Windows cuts a tooltip at 127 characters and a settings file's message
/// can be long.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The wallpaper isn't showing though Show on Desktop is on (`wallpaper_note`).
    Wallpaper,
    /// Drawing in software, with no GPU the renderer can use.
    Gpu,
    /// config.json not reading or saving.
    Config,
    /// schedule.json not reading or saving.
    Schedule,
    /// The command line's pipe isn't up (`PIPE_NOTE`).
    Pipe,
}

pub const PROBLEMS: usize = 5;

/// The tooltip's note while the command line's pipe can't be made, its name most likely taken by
/// another process: commands and the Customize window can't reach this copy.
pub const PIPE_NOTE: &str = "Commands and Customize can't reach it (Troubleshooting: Show Logs)";

/// The tooltip's longest, in characters (Windows cuts it there).
pub const TOOLTIP_MAX: usize = 127;

/// The tooltip: the app's name, then each problem in `Problem` order, cut to `TOOLTIP_MAX`.
pub fn tooltip(problems: &[Option<String>; PROBLEMS]) -> String {
    let all: Vec<&str> = problems.iter().flatten().map(String::as_str).collect();
    let text = if all.is_empty() { "Deep Field".to_string() } else { format!("Deep Field: {}", all.join("; ")) };
    text.chars().take(TOOLTIP_MAX).collect()
}

/// Where a wallpaper problem's note points: the log says what failed, and the report is what a
/// bug report needs.
const SEE_TROUBLESHOOTING: &str = "(Troubleshooting: Show Logs, Copy Diagnostics)";

/// The tooltip's note when the wallpaper isn't showing, from `Recovery::trouble`. `any_screens`:
/// some displays show it, so only the others are missing.
pub fn wallpaper_note(t: Trouble, any_screens: bool) -> String {
    let what = match t {
        Trouble::GpuGaveUp => "The GPU keeps failing, wallpaper off",
        Trouble::NoScreens if any_screens => "A display has no wallpaper",
        Trouble::NoScreens => "The wallpaper can't reach the desktop",
    };
    format!("{what} {SEE_TROUBLESHOOTING}")
}

/// The tooltip's note while the first renderer can't be made at startup: still trying, or
/// stopped until the displays change or Explorer restarts.
pub fn no_gpu_note(gave_up: bool) -> String {
    // nothing about the wallpaper, which Show on Desktop may have off anyway
    let what = if gave_up { "The GPU didn't start" } else { "Waiting for the GPU" };
    format!("{what} {SEE_TROUBLESHOOTING}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use deepfield_core::schedule::{ScheduleEntry, ScheduleTarget};

    #[test]
    fn the_tooltip_puts_the_wallpaper_first_and_fits() {
        let mut p: [Option<String>; PROBLEMS] = Default::default();
        assert_eq!(tooltip(&p), "Deep Field");
        p[Problem::Config as usize] = Some("x".repeat(300));
        p[Problem::Wallpaper as usize] = Some(wallpaper_note(Trouble::NoScreens, false));
        let t = tooltip(&p);
        assert!(t.starts_with("Deep Field: The wallpaper can't reach the desktop (Troubleshooting"), "{t}");
        assert_eq!(t.chars().count(), TOOLTIP_MAX);
        // every note leaves room after "Deep Field: " for where to look
        for note in [wallpaper_note(Trouble::GpuGaveUp, true), wallpaper_note(Trouble::NoScreens, true),
                     wallpaper_note(Trouble::NoScreens, false), no_gpu_note(true), no_gpu_note(false)] {
            assert!(note.len() + "Deep Field: ".len() <= TOOLTIP_MAX, "{note}");
            assert!(note.ends_with("Copy Diagnostics)"), "{note}");
        }
        assert!(PIPE_NOTE.len() + "Deep Field: ".len() <= TOOLTIP_MAX);
        // the pipe's note comes last, after everything more urgent
        let mut p: [Option<String>; PROBLEMS] = Default::default();
        p[Problem::Pipe as usize] = Some(PIPE_NOTE.into());
        p[Problem::Schedule as usize] = Some("schedule".into());
        assert_eq!(tooltip(&p), format!("Deep Field: schedule; {PIPE_NOTE}"));
    }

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
    fn only_listed_scenes_are_offered() {
        assert!(scenes().iter().all(|s| s.is_listed()));
        assert!(!scenes().is_empty());
    }
}
