//! The tray menu without the tray: its items, what each does, their titles and when they're
//! checked, the request file that opens the Customize window on one of its dialogs, and the
//! commands that update a tray running on a thread of its own. The host draws it with its own
//! tray library (tray-icon on Windows) and hands back a `TrayAction` for each click.

use std::path::PathBuf;

use deepfield_core::config::{SceneKind, WallpaperConfig, PIXEL_SIZES};
use deepfield_core::presets::PresetStore;
use deepfield_core::schedule::{Mode, WallpaperSchedule};
use crate::recovery::Trouble;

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
    /// the updater's check, in a copy that can update itself, or the newest version's check
    /// where there is no updater (Linux: `update_check`)
    CheckForUpdates,
    /// Linux: Check for Updates Automatically, the daily check on or off
    ToggleAutoUpdateCheck,
    /// Linux: the newer version's release page, once a check found one
    OpenUpdate,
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
    /// A bug stopped the scene or a worker (`supervise::bug_note`).
    Bug,
    /// Drawing in software, with no GPU the renderer can use (`frame_loop::SOFTWARE_NOTE`).
    Gpu,
    /// config.json not reading or saving.
    Config,
    /// schedule.json not reading or saving.
    Schedule,
    /// The command line's pipe isn't up (`PIPE_NOTE`).
    Pipe,
    /// The last run crashed, for a few minutes after the launch (`supervise::last_run_note`).
    /// Last, as it's about the past: anything wrong now matters more.
    LastRun,
}

pub const PROBLEMS: usize = 7;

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

/// What the tray shows, sent from the wallpaper's loop to the thread that runs the tray, so the
/// menu's modal loop holds up only that thread. Each says how its part looks now, so only the
/// latest of a kind matters (`coalesce`, `Shown`).
#[derive(Clone, Debug, PartialEq)]
pub enum TrayCommand {
    /// The Scene and Pixel Size checks, Use Scene on Lock Screen, and Pause's title.
    Checks { scene: SceneKind, pixel_size: i64, lock_screen: bool, paused: bool },
    /// Show on Desktop's check, and whether Pause can be used.
    Desktop(bool),
    Verbose(bool),
    IgnoreOcclusion(bool),
    /// The schedule toggle's check and title, and whether Next in Schedule shows.
    Schedule { enabled: bool, title: &'static str, skip: bool },
    /// The Presets submenu, made again.
    Presets(PresetsMenu),
    /// The preset check moved to this preset's item, or off all of them.
    CurrentPreset(Option<String>),
    Tooltip(String),
}

/// The Presets submenu's contents: each preset's id and name, the current one, and a note about
/// entries or a file this version can't read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PresetsMenu {
    pub presets: Vec<(String, String)>,
    pub current: Option<String>,
    pub problem: Option<String>,
}

impl TrayCommand {
    pub fn checks(c: &WallpaperConfig, paused: bool) -> TrayCommand {
        TrayCommand::Checks { scene: c.scene, pixel_size: c.pixel_size, lock_screen: c.lock_screen_still, paused }
    }

    pub fn schedule(s: &WallpaperSchedule) -> TrayCommand {
        TrayCommand::Schedule { enabled: s.enabled, title: schedule_title(s), skip: shows_skip(s) }
    }

    pub fn presets(store: &PresetStore, c: &WallpaperConfig) -> TrayCommand {
        TrayCommand::Presets(PresetsMenu {
            presets: store.presets().iter().map(|p| (p.id.clone(), p.name.clone())).collect(),
            current: current_preset(store, c),
            problem: store.problem(),
        })
    }

    /// Which part of the menu or icon it sets; a later command of the same kind replaces it.
    fn kind(&self) -> usize {
        match self {
            TrayCommand::Checks { .. } => 0,
            TrayCommand::Desktop(_) => 1,
            TrayCommand::Verbose(_) => 2,
            TrayCommand::IgnoreOcclusion(_) => 3,
            TrayCommand::Schedule { .. } => 4,
            TrayCommand::Presets(_) => 5,
            TrayCommand::CurrentPreset(_) => 6,
            TrayCommand::Tooltip(_) => 7,
        }
    }

    /// It sets check marks (or the titles beside them), which a click on a check item changes
    /// on its own.
    fn marks(&self) -> bool {
        !matches!(self, TrayCommand::Presets(_) | TrayCommand::Tooltip(_))
    }
}

const KINDS: usize = 8;

/// The commands that queued up while the tray's thread was busy (its menu open), down to the
/// latest of each kind, in the order those came.
pub fn coalesce(commands: Vec<TrayCommand>) -> Vec<TrayCommand> {
    let mut last = [None; KINDS];
    for (i, c) in commands.iter().enumerate() {
        last[c.kind()] = Some(i);
    }
    commands.into_iter().enumerate().filter(|(i, c)| last[c.kind()] == Some(*i)).map(|(_, c)| c).collect()
}

/// The latest command of each kind: on the loop's side what the tray was last told, so a command
/// that changes nothing isn't sent (some are made every second); on the tray's side what it shows,
/// to put the marks back after a click toggles one.
#[derive(Default)]
pub struct Shown([Option<TrayCommand>; KINDS]);

impl Shown {
    /// Keeps `c` as the latest of its kind. False when it's the same as the last.
    pub fn record(&mut self, c: &TrayCommand) -> bool {
        // a rebuilt Presets submenu checks its current preset itself
        if let TrayCommand::Presets(p) = c {
            self.0[6] = Some(TrayCommand::CurrentPreset(p.current.clone()));
        }
        let slot = &mut self.0[c.kind()];
        if slot.as_ref() == Some(c) {
            return false;
        }
        *slot = Some(c.clone());
        true
    }

    /// The latest commands that set check marks, to apply again after a click.
    pub fn marks(&self) -> impl Iterator<Item = &TrayCommand> {
        self.0.iter().flatten().filter(|c| c.marks())
    }

    /// The latest command of each kind, in an order that applies cleanly (a Presets submenu
    /// before its check): what a tray made again is sent to show what the old one did.
    pub fn all(&self) -> impl Iterator<Item = &TrayCommand> {
        self.0.iter().flatten()
    }
}

/// How long the tray's thread waits after Quit for the wallpaper's loop to start quitting. A loop
/// that hasn't by then is stuck (in a driver call, say), and the tray's thread ends the process
/// itself, since nothing else would read the Quit (`quit_is_stuck`).
pub const QUIT_STUCK_AFTER: std::time::Duration = std::time::Duration::from_secs(5);
/// How long a quit the loop has started may take (its windows, the desktop picture's restore,
/// the updater) before the tray's thread ends the process all the same.
pub const QUIT_TEARDOWN_LIMIT: std::time::Duration = std::time::Duration::from_secs(20);

/// Whether a Quit clicked `since_quit` ago should end the process from the tray's thread, given
/// whether the loop has begun quitting. A quit underway gets longer, so the tray doesn't cut off
/// the loop's own restore of the desktop picture.
pub fn quit_is_stuck(since_quit: std::time::Duration, loop_quitting: bool) -> bool {
    since_quit >= if loop_quitting { QUIT_TEARDOWN_LIMIT } else { QUIT_STUCK_AFTER }
}

/// The tooltip's problems as the loop reports them; some callers pass theirs every pass.
#[derive(Default)]
pub struct Problems([Option<String>; PROBLEMS]);

impl Problems {
    /// Sets `kind`'s problem (None clears it). The new tooltip when that changed it.
    pub fn set(&mut self, kind: Problem, problem: Option<&str>) -> Option<String> {
        let slot = &mut self.0[kind as usize];
        if slot.as_deref() == problem {
            return None;
        }
        *slot = problem.map(str::to_string);
        Some(tooltip(&self.0))
    }
}

/// How the tray menu is drawn, as uxtheme's PreferredAppMode values (ForceDark, ForceLight).
/// Classic Win32 popup menus are light unless the process asks for dark through these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum MenuTheme {
    Dark = 2,
    Light = 3,
}

/// Windows 10 1903, the first build whose uxtheme ordinal 135 is SetPreferredAppMode; 1809's
/// took a bool instead, so older builds keep the light menu.
pub const DARK_MENU_BUILD: u32 = 18362;

/// The tray menu's theme on Windows `build` with the Personalize key's AppsUseLightTheme, which
/// is 0 in dark mode and missing on a system that never had the setting (light). None leaves
/// the menu as Windows draws it.
pub fn menu_theme(build: u32, apps_use_light_theme: Option<u32>) -> Option<MenuTheme> {
    if build < DARK_MENU_BUILD {
        return None;
    }
    Some(if apps_use_light_theme == Some(0) { MenuTheme::Dark } else { MenuTheme::Light })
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
    fn with_every_note_at_once_the_most_important_survive_the_cut() {
        use crate::frame_loop::SOFTWARE_NOTE;
        use crate::supervise::{bug_note, LAST_RUN_NOTE};
        let every = |wallpaper: bool| {
            let mut p = Problems::default();
            if wallpaper {
                p.set(Problem::Wallpaper, Some(&wallpaper_note(Trouble::NoScreens, false)));
            }
            p.set(Problem::Bug, bug_note(true, &[crate::lock_screen::FEATURE]).as_deref());
            p.set(Problem::Gpu, Some(SOFTWARE_NOTE));
            p.set(Problem::Config, Some(&"settings ".repeat(20)));
            p.set(Problem::Schedule, Some("schedule.json doesn't read"));
            p.set(Problem::Pipe, Some(PIPE_NOTE));
            p.set(Problem::LastRun, Some(LAST_RUN_NOTE)).unwrap()
        };
        // the wallpaper missing comes first, whole
        let t = every(true);
        assert_eq!(t.chars().count(), TOOLTIP_MAX);
        assert!(t.starts_with(&format!("Deep Field: {}; A bug stopped", wallpaper_note(Trouble::NoScreens, false))), "{t}");
        assert!(!t.contains("crashed last time"), "{t}");
        // without it, this run's bugs first; a scene's bug and drawing in software both fit whole,
        // ahead of the old crash
        let t = every(false);
        let bug = bug_note(true, &[]).unwrap();
        assert!(t.starts_with("Deep Field: A bug stopped this scene; pick another; A bug stopped the lock screen still"), "{t}");
        let mut p = Problems::default();
        p.set(Problem::LastRun, Some(LAST_RUN_NOTE));
        p.set(Problem::Pipe, Some(PIPE_NOTE));
        p.set(Problem::Bug, Some(&bug));
        let t = p.set(Problem::Gpu, Some(SOFTWARE_NOTE)).unwrap();
        assert!(t.starts_with(&format!("Deep Field: {bug}; {SOFTWARE_NOTE}")), "{t}");
        assert!(!t.contains("crashed last time"), "{t}");
        // alone, the crash note shows whole
        let mut p = Problems::default();
        assert_eq!(p.set(Problem::LastRun, Some(LAST_RUN_NOTE)).unwrap(), format!("Deep Field: {LAST_RUN_NOTE}"));
    }

    #[test]
    fn a_stuck_quit_is_ended_and_one_underway_gets_longer() {
        use std::time::Duration;
        assert!(!quit_is_stuck(QUIT_STUCK_AFTER - Duration::from_millis(1), false));
        assert!(quit_is_stuck(QUIT_STUCK_AFTER, false));
        assert!(!quit_is_stuck(QUIT_STUCK_AFTER, true));
        assert!(quit_is_stuck(QUIT_TEARDOWN_LIMIT, true));
    }

    #[test]
    fn a_tray_made_again_is_sent_everything_with_presets_before_their_check() {
        let mut s = Shown::default();
        let presets = PresetsMenu { presets: vec![("a".into(), "A".into())], current: None, problem: None };
        s.record(&TrayCommand::Tooltip("Deep Field: x".into()));
        s.record(&TrayCommand::CurrentPreset(Some("a".into())));
        s.record(&TrayCommand::Presets(presets.clone()));
        s.record(&TrayCommand::CurrentPreset(Some("a".into())));
        s.record(&TrayCommand::Desktop(false));
        let all: Vec<_> = s.all().cloned().collect();
        assert_eq!(all, vec![TrayCommand::Desktop(false), TrayCommand::Presets(presets),
                             TrayCommand::CurrentPreset(Some("a".into())), TrayCommand::Tooltip("Deep Field: x".into())]);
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

    fn preset_menu(current: Option<&str>) -> PresetsMenu {
        PresetsMenu {
            presets: vec![("a".into(), "Dusk".into()), ("b".into(), "Storm".into())],
            current: current.map(str::to_string),
            problem: None,
        }
    }

    #[test]
    fn queued_commands_come_down_to_the_latest_of_each_kind() {
        let checks = |paused| TrayCommand::Checks { scene: SceneKind::GasGiant, pixel_size: 4, lock_screen: false, paused };
        let queued = vec![
            checks(false),
            TrayCommand::Tooltip("Deep Field: one".into()),
            TrayCommand::Desktop(true),
            checks(true),
            TrayCommand::Tooltip("Deep Field".into()),
        ];
        assert_eq!(coalesce(queued), vec![TrayCommand::Desktop(true), checks(true), TrayCommand::Tooltip("Deep Field".into())]);
        assert!(coalesce(Vec::new()).is_empty());
    }

    #[test]
    fn a_command_that_changes_nothing_is_not_sent_again() {
        let mut shown = Shown::default();
        assert!(shown.record(&TrayCommand::Desktop(true)));
        assert!(!shown.record(&TrayCommand::Desktop(true)));
        assert!(shown.record(&TrayCommand::Desktop(false)));
        // other kinds are separate
        assert!(shown.record(&TrayCommand::Verbose(false)));
        // a rebuilt submenu checks its own current preset, so the same check after it is nothing new
        assert!(shown.record(&TrayCommand::Presets(preset_menu(Some("b")))));
        assert!(!shown.record(&TrayCommand::CurrentPreset(Some("b".into()))));
        assert!(shown.record(&TrayCommand::CurrentPreset(None)));
    }

    #[test]
    fn a_click_puts_back_the_marks_the_tray_was_told() {
        let mut shown = Shown::default();
        shown.record(&TrayCommand::CurrentPreset(Some("a".into())));
        shown.record(&TrayCommand::Presets(preset_menu(Some("b"))));
        shown.record(&TrayCommand::Tooltip("Deep Field".into()));
        shown.record(&TrayCommand::Verbose(true));
        let marks: Vec<_> = shown.marks().cloned().collect();
        // the rebuild's current preset, not the older check; no rebuild or tooltip again
        assert_eq!(marks, vec![TrayCommand::Verbose(true), TrayCommand::CurrentPreset(Some("b".into()))]);
    }

    #[test]
    fn the_tooltip_changes_only_with_its_problems() {
        let mut p = Problems::default();
        assert_eq!(p.set(Problem::Pipe, None), None);
        assert_eq!(p.set(Problem::Pipe, Some(PIPE_NOTE)), Some(format!("Deep Field: {PIPE_NOTE}")));
        // reported again every pass: nothing new
        assert_eq!(p.set(Problem::Pipe, Some(PIPE_NOTE)), None);
        assert_eq!(p.set(Problem::Pipe, None), Some("Deep Field".into()));
    }

    #[test]
    fn commands_follow_the_config_and_schedule() {
        let c = WallpaperConfig { lock_screen_still: true, ..Default::default() };
        assert_eq!(TrayCommand::checks(&c, true),
                   TrayCommand::Checks { scene: c.scene, pixel_size: c.pixel_size, lock_screen: true, paused: true });
        let s = WallpaperSchedule::default();
        assert_eq!(TrayCommand::schedule(&s), TrayCommand::Schedule { enabled: false, title: "Set Up Schedule...", skip: false });
    }

    #[test]
    fn only_listed_scenes_are_offered() {
        assert!(scenes().iter().all(|s| s.is_listed()));
        assert!(!scenes().is_empty());
    }

    #[test]
    fn the_menu_follows_the_app_mode_where_windows_allows() {
        assert_eq!(menu_theme(22631, Some(0)), Some(MenuTheme::Dark));
        assert_eq!(menu_theme(22631, Some(1)), Some(MenuTheme::Light));
        assert_eq!(menu_theme(DARK_MENU_BUILD, None), Some(MenuTheme::Light));
        // 1809 and older (or an unreadable build) keep Windows' own menu
        assert_eq!(menu_theme(17763, Some(0)), None);
        assert_eq!(menu_theme(0, Some(0)), None);
        assert_eq!(MenuTheme::Dark as i32, 2);
        assert_eq!(MenuTheme::Light as i32, 3);
    }
}
