//! The tray menu without the tray: its items, what each does, their titles and when they're
//! checked, the request file that opens the Customize window on one of its dialogs, and the
//! commands that update a tray running on a thread of its own. `tree` lays the whole menu out as
//! data (order, submenus, separators, titles, checks); the host only translates that into its
//! tray library's menu (tray-icon on Windows, ksni on Linux) and hands back each clicked entry's
//! `TrayAction`.

use std::path::PathBuf;

use deepfield_core::config::{SceneKind, WallpaperConfig, PIXEL_SIZES};
use deepfield_core::presets::PresetStore;
use deepfield_core::text::text;
use deepfield_core::tr;
use deepfield_core::schedule::{Mode, WallpaperSchedule};
use crate::recovery::Trouble;

#[derive(Clone, Debug, PartialEq)]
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
    /// Show Scene on Lock Screen
    ToggleLockScreen,
    TogglePause,
    EditSettings,
    /// Troubleshooting: the log folder in the file manager
    ShowLogs,
    /// Troubleshooting's Detailed Logs
    ToggleVerbose,
    /// Troubleshooting's Draw When Windows Cover the Desktop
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

impl TrayAction {
    /// A name for the entry that sends it, the same each time the menu is made, so a host can
    /// tag its native items with it and map a click back without keeping the old items.
    pub fn id(&self) -> String {
        format!("{self:?}")
    }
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
            Item::ShowOnDesktop => text("tray-show-on-desktop"),
            Item::Pause => pause_title(false),
            Item::Customize => text("tray-customize"),
            Item::Schedule => text("tray-schedule"),
            Item::Skip => text("tray-skip"),
            Item::LockScreen => text("tray-lock-screen"),
            Item::Guide => text("tray-guide"),
            Item::EditSettings => text("tray-edit-settings"),
            Item::ShowLogs => text("tray-show-logs"),
            Item::Verbose => text("tray-verbose"),
            Item::IgnoreOcclusion => text("tray-ignore-occlusion"),
            Item::CopyDiagnostics => text("tray-copy-diagnostics"),
            Item::CheckForUpdates => text("tray-check-for-updates"),
            Item::Quit => text("tray-quit"),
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
    PIXEL_SIZES.iter().map(|&n| (n, tr!("tray-pixels", size = n)))
}

pub fn pause_title(paused: bool) -> &'static str {
    text(if paused { "tray-resume" } else { "tray-pause" })
}

/// With nothing scheduled yet the toggle opens Customize to set it up.
pub fn schedule_title(s: &WallpaperSchedule) -> &'static str {
    text(if s.entries.is_empty() { "tray-set-up-schedule" } else { "tray-schedule" })
}

/// Next in Schedule shows only while a rotation of two or more runs (the Mac's menu).
pub fn shows_skip(s: &WallpaperSchedule) -> bool {
    s.enabled && s.mode == Mode::Rotate && s.entries.len() > 1
}

/// The Presets submenu's item with no presets saved (not clickable).
pub fn no_presets() -> &'static str {
    text("tray-no-presets")
}

/// The requests after the presets in their submenu, and their titles' message ids.
pub const PRESET_REQUESTS: [(&str, &str); 3] = [
    ("save-preset", "tray-save-preset"),
    ("import-preset", "tray-import-preset"),
    ("export-preset", "tray-export-preset"),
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

/// What the menu shows: the loop's settings and state, as `TrayCommand`s report them.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuState {
    pub scene: SceneKind,
    pub pixel_size: i64,
    pub lock_screen: bool,
    pub paused: bool,
    /// Show on Desktop's check; Pause is greyed out without it
    pub on_desktop: bool,
    pub verbose: bool,
    pub ignore_occlusion: bool,
    pub schedule_on: bool,
    pub schedule_title: &'static str,
    pub skip: bool,
    pub presets: PresetsMenu,
    /// Linux's daily check for a newer version (`Updates::Checker`)
    pub auto_update: bool,
    /// a newer version the check found, offered as an item that opens its release page
    pub update: Option<String>,
}

impl MenuState {
    /// How the menu starts: the scene on the desktop and playing, the schedule off, no presets
    /// until the loop sends them.
    pub fn new(c: &WallpaperConfig, verbose: bool, ignore_occlusion: bool) -> MenuState {
        MenuState {
            scene: c.scene,
            pixel_size: c.pixel_size,
            lock_screen: c.lock_screen_still,
            paused: false,
            on_desktop: true,
            verbose,
            ignore_occlusion,
            schedule_on: false,
            schedule_title: Item::Schedule.title(),
            skip: false,
            presets: PresetsMenu::default(),
            auto_update: false,
            update: None,
        }
    }

    /// Takes in what `c` reports. False for the tooltip, which isn't the menu's.
    pub fn apply(&mut self, c: &TrayCommand) -> bool {
        match c {
            TrayCommand::Checks { scene, pixel_size, lock_screen, paused } => {
                self.scene = *scene;
                self.pixel_size = *pixel_size;
                self.lock_screen = *lock_screen;
                self.paused = *paused;
            }
            TrayCommand::Desktop(on) => self.on_desktop = *on,
            TrayCommand::Verbose(on) => self.verbose = *on,
            TrayCommand::IgnoreOcclusion(on) => self.ignore_occlusion = *on,
            TrayCommand::Schedule { enabled, title, skip } => {
                self.schedule_on = *enabled;
                self.schedule_title = title;
                self.skip = *skip;
            }
            TrayCommand::Presets(p) => self.presets = p.clone(),
            TrayCommand::CurrentPreset(current) => self.presets.current = current.clone(),
            TrayCommand::Tooltip(_) => return false,
        }
        true
    }
}

/// What a host's tray offers for updates, which differs by platform and build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Updates {
    /// nothing: a copy that can't update itself
    None,
    /// Check for Updates..., the updater's own (WinSparkle on Windows)
    Updater,
    /// Linux's own check (`update_check`): a newer version once found, Check for Updates..., and
    /// the daily check's switch
    Checker,
}

/// What the host's tray can do, which decides the items it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Features {
    /// Troubleshooting's Copy Diagnostics
    pub copy_diagnostics: bool,
    pub updates: Updates,
}

/// One entry of the menu: a clickable item, a note, a separator or a submenu.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Entry(Entry),
    Separator,
    Submenu { title: &'static str, children: Vec<Node> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub title: String,
    /// Some for a check item, with whether it's checked
    pub checked: Option<bool>,
    pub enabled: bool,
    /// what a click does; None for a note (greyed out)
    pub action: Option<TrayAction>,
}

impl Entry {
    fn item(title: impl Into<String>, enabled: bool, action: TrayAction) -> Node {
        Node::Entry(Entry { title: title.into(), checked: None, enabled, action: Some(action) })
    }

    fn check(title: impl Into<String>, checked: bool, action: TrayAction) -> Node {
        Node::Entry(Entry { title: title.into(), checked: Some(checked), enabled: true, action: Some(action) })
    }

    fn note(title: impl Into<String>) -> Node {
        Node::Entry(Entry { title: title.into(), checked: None, enabled: false, action: None })
    }

    fn fixed(i: Item) -> Node {
        Entry::item(i.title(), true, i.action())
    }

    fn fixed_check(i: Item, checked: bool) -> Node {
        Entry::check(i.title(), checked, i.action())
    }
}

/// The Presets submenu as the Mac's menu bar has it: each preset, checked when it's the current
/// look, then saving, importing and exporting.
fn presets_submenu(p: &PresetsMenu) -> Vec<Node> {
    let mut nodes: Vec<Node> = if p.presets.is_empty() {
        vec![Entry::note(no_presets())]
    } else {
        p.presets
            .iter()
            .map(|(id, name)| Entry::check(name, p.current.as_ref() == Some(id), TrayAction::Preset(id.clone())))
            .collect()
    };
    // entries or a whole file this version can't read, which saving leaves alone
    if let Some(problem) = &p.problem {
        nodes.push(Entry::note(problem));
    }
    nodes.push(Node::Separator);
    nodes.extend(PRESET_REQUESTS.iter().map(|&(request, title)| Entry::item(text(title), true, TrayAction::Request(request))));
    nodes
}

/// The whole menu: the Mac's order, with the Scene and Pixel Size submenus it doesn't have.
pub fn tree(m: &MenuState, f: Features) -> Vec<Node> {
    let scenes = scenes().into_iter().map(|s| Entry::check(s.title(), s == m.scene, TrayAction::Scene(s))).collect();
    let sizes = pixel_sizes().map(|(n, title)| Entry::check(title, n == m.pixel_size, TrayAction::PixelSize(n))).collect();
    let mut menu = vec![
        Entry::fixed_check(Item::ShowOnDesktop, m.on_desktop),
        // nothing to pause with the scene off the desktop (the Mac hides it; a tray item can
        // only be greyed out)
        Entry::item(pause_title(m.paused), m.on_desktop, TrayAction::TogglePause),
        Entry::fixed(Item::Customize),
        Node::Separator,
        Node::Submenu { title: text("tray-scene"), children: scenes },
        Node::Submenu { title: text("tray-presets"), children: presets_submenu(&m.presets) },
        Entry::check(m.schedule_title, m.schedule_on, TrayAction::ToggleSchedule),
    ];
    if m.skip {
        menu.push(Entry::fixed(Item::Skip));
    }
    let mut troubleshooting = vec![
        Entry::fixed(Item::ShowLogs),
        Entry::fixed_check(Item::Verbose, m.verbose),
        Entry::fixed_check(Item::IgnoreOcclusion, m.ignore_occlusion),
    ];
    if f.copy_diagnostics {
        troubleshooting.push(Entry::fixed(Item::CopyDiagnostics));
    }
    menu.extend([
        Node::Submenu { title: text("tray-pixel-size"), children: sizes },
        Node::Separator,
        Entry::fixed_check(Item::LockScreen, m.lock_screen),
        Node::Separator,
        Entry::fixed(Item::Guide),
        Entry::fixed(Item::EditSettings),
        Node::Submenu { title: text("tray-troubleshooting"), children: troubleshooting },
    ]);
    match f.updates {
        Updates::None => {}
        Updates::Updater => menu.push(Entry::fixed(Item::CheckForUpdates)),
        // Check for Updates with the daily check's switch, which the Mac keeps in Sparkle's
        // settings, and the newer version once one is out
        Updates::Checker => {
            if let Some(v) = &m.update {
                menu.push(Entry::item(crate::update_check::available_title(v), true, TrayAction::OpenUpdate));
            }
            menu.push(Entry::fixed(Item::CheckForUpdates));
            menu.push(Entry::check(crate::update_check::auto_title(), m.auto_update, TrayAction::ToggleAutoUpdateCheck));
        }
    }
    menu.extend([Node::Separator, Entry::fixed(Item::Quit)]);
    menu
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
    /// Drawing in software, with no GPU the renderer can use (`frame_loop::software_note_text()`).
    Gpu,
    /// config.json not reading or saving.
    Config,
    /// schedule.json not reading or saving.
    Schedule,
    /// The command line's pipe isn't up (`pipe_note`).
    Pipe,
    /// The last run crashed, for a few minutes after the launch (`supervise::last_run_note`).
    /// Last, as it's about the past: anything wrong now matters more.
    LastRun,
}

pub const PROBLEMS: usize = 7;

/// The tooltip's note while the command line's pipe can't be made, its name most likely taken by
/// another process: commands and the Customize window can't reach this copy.
pub fn pipe_note() -> &'static str {
    text("tooltip-pipe")
}

/// The tooltip's longest, in characters (Windows cuts it there).
pub const TOOLTIP_MAX: usize = 127;

/// The tooltip: the app's name, then each problem in `Problem` order, cut to `TOOLTIP_MAX`.
pub fn tooltip(problems: &[Option<String>; PROBLEMS]) -> String {
    let all: Vec<&str> = problems.iter().flatten().map(String::as_str).collect();
    let full = if all.is_empty() { text("tooltip-app").to_string() } else { tr!("tooltip-with-problems", problems = &all.join("; ")) };
    full.chars().take(TOOLTIP_MAX).collect()
}

/// `what`, pointing where to look: the log says what failed, and the report is what a bug
/// report needs.
fn see_troubleshooting(what: &str) -> String {
    tr!("tooltip-see-logs-and-diagnostics", what = what)
}

/// The tooltip's note when the wallpaper isn't showing, from `Recovery::trouble`. `any_screens`:
/// some displays show it, so only the others are missing.
pub fn wallpaper_note(t: Trouble, any_screens: bool) -> String {
    see_troubleshooting(text(match t {
        Trouble::GpuGaveUp => "tooltip-wallpaper-gpu-gave-up",
        Trouble::NoScreens if any_screens => "tooltip-wallpaper-one-display",
        Trouble::NoScreens => "tooltip-wallpaper-no-desktop",
    }))
}

/// The tooltip's note while the first renderer can't be made at startup: still trying, or
/// stopped until the displays change or Explorer restarts.
pub fn no_gpu_note(gave_up: bool) -> String {
    // nothing about the wallpaper, which Show on Desktop may have off anyway
    see_troubleshooting(text(if gave_up { "tooltip-gpu-gave-up" } else { "tooltip-gpu-waiting" }))
}

/// What the tray shows, sent from the wallpaper's loop to the thread that runs the tray, so the
/// menu's modal loop holds up only that thread. Each says how its part looks now, so only the
/// latest of a kind matters (`coalesce`, `Shown`).
#[derive(Clone, Debug, PartialEq)]
pub enum TrayCommand {
    /// The Scene and Pixel Size checks, Show Scene on Lock Screen, and Pause's title.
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
/// that changes nothing isn't sent (some are made every second), and what a tray made again is
/// sent.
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
        assert!(t.starts_with("Deep Field: The wallpaper cannot get to the desktop (Troubleshooting"), "{t}");
        assert_eq!(t.chars().count(), TOOLTIP_MAX);
        // every note leaves room after "Deep Field: " for where to look
        for note in [wallpaper_note(Trouble::GpuGaveUp, true), wallpaper_note(Trouble::NoScreens, true),
                     wallpaper_note(Trouble::NoScreens, false), no_gpu_note(true), no_gpu_note(false)] {
            assert!(note.len() + "Deep Field: ".len() <= TOOLTIP_MAX, "{note}");
            assert!(note.ends_with("Copy Diagnostics)"), "{note}");
        }
        assert!(pipe_note().len() + "Deep Field: ".len() <= TOOLTIP_MAX);
        // the pipe's note comes last, after everything more urgent
        let mut p: [Option<String>; PROBLEMS] = Default::default();
        p[Problem::Pipe as usize] = Some(pipe_note().into());
        p[Problem::Schedule as usize] = Some("schedule".into());
        assert_eq!(tooltip(&p), format!("Deep Field: schedule; {}", pipe_note()));
    }

    #[test]
    fn with_every_note_at_once_the_most_important_survive_the_cut() {
        use crate::frame_loop::software_note_text;
        use crate::supervise::{bug_note, last_run_note_text};
        let every = |wallpaper: bool| {
            let mut p = Problems::default();
            if wallpaper {
                p.set(Problem::Wallpaper, Some(&wallpaper_note(Trouble::NoScreens, false)));
            }
            p.set(Problem::Bug, bug_note(true, &[crate::lock_screen::FEATURE]).as_deref());
            p.set(Problem::Gpu, Some(software_note_text()));
            p.set(Problem::Config, Some(&"settings ".repeat(20)));
            p.set(Problem::Schedule, Some("schedule.json doesn't read"));
            p.set(Problem::Pipe, Some(pipe_note()));
            p.set(Problem::LastRun, Some(last_run_note_text())).unwrap()
        };
        // the wallpaper missing comes first, whole
        let t = every(true);
        assert_eq!(t.chars().count(), TOOLTIP_MAX);
        assert!(t.starts_with(&format!("Deep Field: {}; A bug stopped", wallpaper_note(Trouble::NoScreens, false))), "{t}");
        assert!(!t.contains("internal error last time"), "{t}");
        // without it, this run's bugs first; a scene's bug and drawing in software both fit whole,
        // ahead of the old crash
        let t = every(false);
        let bug = bug_note(true, &[]).unwrap();
        assert!(t.starts_with("Deep Field: A bug stopped this scene (select another); A bug stopped the lock screen still"), "{t}");
        let mut p = Problems::default();
        p.set(Problem::LastRun, Some(last_run_note_text()));
        p.set(Problem::Pipe, Some(pipe_note()));
        p.set(Problem::Bug, Some(&bug));
        let t = p.set(Problem::Gpu, Some(software_note_text())).unwrap();
        assert!(t.starts_with(&format!("Deep Field: {bug}; {}", software_note_text())), "{t}");
        assert!(!t.contains("internal error last time"), "{t}");
        // alone, the crash note shows whole
        let mut p = Problems::default();
        assert_eq!(p.set(Problem::LastRun, Some(last_run_note_text())).unwrap(), format!("Deep Field: {}", last_run_note_text()));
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

    /// The menu's shape in short: `-` a separator, `[x]`/`[ ]` a check item, `(off)` greyed out,
    /// a submenu's title with its entries indented beneath.
    fn outline(nodes: &[Node], depth: usize, out: &mut Vec<String>) {
        let pad = "  ".repeat(depth);
        for n in nodes {
            match n {
                Node::Separator => out.push(format!("{pad}-")),
                Node::Submenu { title, children } => {
                    out.push(format!("{pad}{title} >"));
                    outline(children, depth + 1, out);
                }
                Node::Entry(e) => {
                    let check = match e.checked { Some(true) => "[x] ", Some(false) => "[ ] ", None => "" };
                    let off = if e.enabled { "" } else { " (off)" };
                    out.push(format!("{pad}{check}{}{off}", e.title));
                }
            }
        }
    }

    /// The outline without the Scene and Pixel Size lists, which follow `SceneKind` and
    /// `PIXEL_SIZES`.
    fn shape(m: &MenuState, f: Features) -> Vec<String> {
        let mut out = Vec::new();
        outline(&tree(m, f), 0, &mut out);
        let mut skipping = false;
        out.retain(|l| {
            if l == "Scene >" || l == "Pixel Size >" {
                skipping = true;
                return true;
            }
            if skipping && l.starts_with("  ") {
                return false;
            }
            skipping = false;
            true
        });
        out
    }

    fn state() -> MenuState {
        MenuState::new(&WallpaperConfig::default(), false, false)
    }

    #[test]
    fn the_windows_menu_has_the_macs_order() {
        let f = Features { copy_diagnostics: true, updates: Updates::Updater };
        assert_eq!(shape(&state(), f), [
            "[x] Show on Desktop", "Pause Animation", "Customize...", "-",
            "Scene >", "Presets >", "  No saved presets (off)", "  -",
            "  Save Current Settings as Preset...", "  Import Preset...", "  Export Current Settings...",
            "[ ] Change on Schedule", "Pixel Size >", "-", "[ ] Show Scene on Lock Screen", "-",
            "Welcome Guide...", "Edit Settings File...", "Troubleshooting >", "  Show Logs",
            "  [ ] Detailed Logs", "  [ ] Draw When Windows Cover the Desktop", "  Copy Diagnostics",
            "Check for Updates...", "-", "Quit Deep Field",
        ]);
        // a copy that can't update itself has no Check for Updates
        let f = Features { updates: Updates::None, ..f };
        assert!(!shape(&state(), f).iter().any(|l| l.contains("Updates")));
    }

    #[test]
    fn the_linux_menu_adds_its_update_check() {
        let mut m = state();
        m.auto_update = true;
        m.update = Some("9.9.9".into());
        let f = Features { copy_diagnostics: false, updates: Updates::Checker };
        let lines = shape(&m, f);
        let at = lines.iter().position(|l| l == "  [ ] Draw When Windows Cover the Desktop").unwrap();
        assert_eq!(lines[at + 1..], [
            crate::update_check::available_title("9.9.9"), "Check for Updates...".into(),
            "[x] Check for Updates Automatically".into(), "-".into(), "Quit Deep Field".into(),
        ]);
        m.update = None;
        assert!(!shape(&m, f).contains(&crate::update_check::available_title("9.9.9")));
    }

    #[test]
    fn the_menu_follows_its_state() {
        let mut m = state();
        let f = Features { copy_diagnostics: true, updates: Updates::None };
        m.apply(&TrayCommand::Desktop(false));
        m.apply(&TrayCommand::Checks { scene: m.scene, pixel_size: m.pixel_size, lock_screen: true, paused: true });
        m.apply(&TrayCommand::Schedule { enabled: true, title: "Change on Schedule", skip: true });
        m.apply(&TrayCommand::Presets(PresetsMenu { problem: Some("odd entry".into()), ..preset_menu(Some("a")) }));
        m.apply(&TrayCommand::CurrentPreset(Some("b".into())));
        assert!(!m.apply(&TrayCommand::Tooltip("Deep Field: x".into())));
        let lines = shape(&m, f);
        assert_eq!(lines[..13], [
            "[ ] Show on Desktop", "Resume Animation (off)", "Customize...", "-", "Scene >", "Presets >",
            "  [ ] Dusk", "  [x] Storm", "  odd entry (off)", "  -", "  Save Current Settings as Preset...",
            "  Import Preset...", "  Export Current Settings...",
        ]);
        assert_eq!(lines[13..17], ["[x] Change on Schedule", "Next in Schedule", "Pixel Size >", "-"]);
        assert!(lines.contains(&"[x] Show Scene on Lock Screen".to_string()));
    }

    #[test]
    fn every_click_has_its_own_id_and_the_lists_their_checks() {
        let mut m = state();
        m.presets = preset_menu(None);
        m.skip = true;
        m.update = Some("9.9.9".into());
        let mut ids = Vec::new();
        let mut checked = Vec::new();
        fn walk(nodes: &[Node], ids: &mut Vec<String>, checked: &mut Vec<TrayAction>) {
            for n in nodes {
                match n {
                    Node::Submenu { children, .. } => walk(children, ids, checked),
                    Node::Entry(Entry { action: Some(a), checked: c, .. }) => {
                        ids.push(a.id());
                        if *c == Some(true) {
                            checked.push(a.clone());
                        }
                    }
                    _ => {}
                }
            }
        }
        for updates in [Updates::Updater, Updates::Checker] {
            walk(&tree(&m, Features { copy_diagnostics: true, updates }), &mut ids, &mut checked);
            let n = ids.len();
            ids.sort();
            ids.dedup();
            assert_eq!(ids.len(), n, "{ids:?}");
            ids.clear();
        }
        let c = WallpaperConfig::default();
        assert!(checked.contains(&TrayAction::Scene(c.scene)));
        assert!(checked.contains(&TrayAction::PixelSize(c.pixel_size)));
        assert_eq!(TrayAction::Preset("a".into()).id(), TrayAction::Preset("a".into()).id());
    }

    #[test]
    fn the_tooltip_changes_only_with_its_problems() {
        let mut p = Problems::default();
        assert_eq!(p.set(Problem::Pipe, None), None);
        assert_eq!(p.set(Problem::Pipe, Some(pipe_note())), Some(format!("Deep Field: {}", pipe_note())));
        // reported again every pass: nothing new
        assert_eq!(p.set(Problem::Pipe, Some(pipe_note())), None);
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
