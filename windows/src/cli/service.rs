//! The commands that read or change the wallpaper. The core runs them (deepfield_core::cli::service,
//! shared with the Mac): their arguments, checks and messages are its, and it asks `WinApp` for
//! what only this side knows or can do. `launch` alone is Windows' own. The commands run in their
//! own process against the settings files, which the wallpaper and the Customize window watch,
//! and go to the running wallpaper through `control` only for what it alone can do. A settings
//! change goes to it as the keys that changed, so it shows at once (with a transition when asked)
//! and the wallpaper, the only writer of config.json while it runs, is the one that saves it.

use deepfield_core::cli::service::{self as core, App, Commit, Context, Login, NextChange, ScheduleInfo, Status};
use deepfield_core::cli::Platform;
use serde_json::Value;

use super::keys;
use super::ParsedArgs;
use crate::app_state::AppState;
use crate::config::WallpaperConfig;
use crate::config_store::ConfigStore;
use crate::control::{self, Request};
use crate::presets::{PresetStore, UserPreset};
use crate::schedule::{self, Mode, ScheduleStore, SystemCalendar};

type Result<T = ()> = std::result::Result<T, String>;

pub fn run(name: &str, args: &[String]) -> Result {
    if name == "launch" {
        return launch(args);
    }
    let cwd = std::env::current_dir().unwrap_or_default();
    let home = keys::home();
    // the commands that don't need to know are spared the round trip
    let running = !matches!(name, "login" | "customize") && control::is_running();
    let ctx = Context { platform: Platform::Windows, running, cwd: &cwd, home: &home };
    let mut app = WinApp { running, config: None, store: None, notes: Vec::new() };
    let o = core::run(name, args, &ctx, &mut app);
    print!("{}", o.out);
    eprint!("{}", o.err);
    for n in &app.notes {
        warn(n);
    }
    if name.starts_with("preset") {
        if let Some(p) = app.store.as_ref().and_then(PresetStore::problem) {
            warn(&format!("note: {p}"));
        }
    }
    // an empty error: the core printed its message already
    if o.code == 0 { Ok(()) } else { Err(String::new()) }
}

fn warn(s: &str) {
    eprintln!("{s}");
}

/// This side of the commands: the settings files, the login item, and the running wallpaper
/// through its pipe.
struct WinApp {
    running: bool,
    /// the settings the command read, which a change is measured against
    config: Option<WallpaperConfig>,
    store: Option<PresetStore>,
    /// printed after the command's own output
    notes: Vec<String>,
}

impl App for WinApp {
    /// The running wallpaper's settings, or the saved ones.
    fn settings(&mut self) -> (WallpaperConfig, Vec<UserPreset>) {
        let config = self.running.then(control::live_config).flatten().unwrap_or_else(ConfigStore::saved);
        let store = PresetStore::load();
        let presets = store.presets().to_vec();
        self.config = Some(config.clone());
        self.store = Some(store);
        (config, presets)
    }

    fn status(&mut self) -> Status {
        let live = if self.running { control::send(&Request::Status).and_then(|r| r.ok()) } else { None };
        Status {
            version: super::version().to_string(),
            wallpaper: AppState::load().wallpaper_enabled,
            paused: live.as_ref().and_then(|v| v.get("paused")).and_then(Value::as_bool),
            focus_filter: None,
            login: Some(crate::login::login_item().is_some()),
        }
    }

    fn schedule(&mut self) -> ScheduleInfo {
        let store = ScheduleStore::load();
        let s = store.schedule().clone();
        let next = if s.enabled { s.slot(schedule::now(), &SystemCalendar).and_then(|x| x.next) } else { None };
        ScheduleInfo {
            enabled: s.enabled,
            rotating: s.mode == Mode::Rotate,
            entries: s.entries.len(),
            fade_seconds: s.fade_seconds,
            transition: s.transition,
            next: next.map(|at| {
                let local = schedule::local_time_string(at);
                NextChange { at, time: local.clone(), date_time: local }
            }),
            // as the Customize window's caption and the tray's tooltip say it
            note: store.problem().or_else(|| store.note()),
        }
    }

    fn login(&mut self) -> Login {
        if crate::login::login_item().is_some() { Login::On } else { Login::Off }
    }

    /// Over `fade` seconds in the running wallpaper, which applies the change to what it shows
    /// now and saves, or saved on top of the file for its next launch (the core said so already).
    /// Only the changed keys go, so a change made since the command read the settings (a slider
    /// in the Customize window, the schedule) stays. The core printed its warnings already, so the
    /// second application's go unsaid.
    fn commit(&mut self, c: Commit) -> Result {
        let before = self.config.as_ref().expect("the settings, read before a change");
        let patch = keys::patch_between(before, &c.config);
        if patch.is_empty() {
            return Ok(());
        }
        if self.running {
            let req = Request::Patch { patch: patch.clone(), fade: c.fade, style: c.style.raw().to_string() };
            if let Some(reply) = control::send(&req) {
                return reply.map(|_| ()).map_err(|e| format!("couldn't save the settings: {e}"));
            }
            // it quit in between: save instead
            self.notes.push("Deep Field isn't running; saved for its next launch.".into());
        }
        let mut store = ConfigStore::load();
        if let Some(e) = &store.unreadable {
            self.notes.push(store.unreadable_note(e));
        }
        store.patch(&patch).map(|_| ()).map_err(|e| format!("couldn't save the settings: {}", e.reason()))
    }

    fn save_presets(&mut self, list: Vec<UserPreset>) -> Result {
        self.store.get_or_insert_with(PresetStore::load).replace(list)
    }

    /// At the moment the wallpaper is showing, as Show Me checks it.
    fn start_event(&mut self, id: u64) -> Result {
        let c = self.config.as_ref().expect("the settings, read before an event");
        let at = crate::demo::wallpaper_elapsed().unwrap_or(300.0);
        let kind = crate::events::NAMED.iter().find(|n| n.1.id == id).map(|n| n.1).ok_or("no such event")?;
        if let Some(reason) = crate::sky_cover::hidden_reason(kind, c, &crate::wallpaper::monitor_aspects(), at) {
            return Err(reason);
        }
        crate::demo::request(id);
        Ok(())
    }

    fn set_wallpaper(&mut self, on: Option<bool>) -> bool {
        AppState::update(|s| s.wallpaper_enabled = on.unwrap_or(!s.wallpaper_enabled)).wallpaper_enabled
    }

    fn set_paused(&mut self, paused: bool) -> Result {
        control::send(&Request::Pause { paused }).unwrap_or(Err("Deep Field quit".into())).map(|_| ())
    }

    fn set_schedule(&mut self, enabled: bool) -> Result {
        let mut st = ScheduleStore::load();
        let mut s = st.schedule().clone();
        s.enabled = enabled;
        st.set(s);
        st.save_error.map_or(Ok(()), |e| Err(format!("couldn't save the schedule: {e}")))
    }

    fn skip_schedule(&mut self) -> Result {
        let mut st = ScheduleStore::load();
        if let Some(skipped) = st.schedule().skipped(schedule::now(), &SystemCalendar) {
            st.set(skipped);
        }
        st.save_error.map_or(Ok(()), |e| Err(format!("couldn't save the schedule: {e}")))
    }

    fn set_login(&mut self, on: bool) -> Result {
        crate::login::set_login_item(on)
    }

    /// The Customize window is a program of its own here, so it opens whether or not the
    /// wallpaper is running.
    fn open_customize(&mut self, section: Option<&str>) -> Result {
        if let Some(s) = section {
            let _ = std::fs::create_dir_all(crate::config_store::dir());
            std::fs::write(crate::tray::customize_request_path(), format!("show-{s}")).map_err(|e| e.to_string())?;
        }
        crate::tray::start_customize()
    }

    fn quit(&mut self) -> Result<bool> {
        crate::tray::close_customize();
        if !self.running {
            // an older copy without the pipe still has its windows to ask
            if crate::wallpaper::quit_running() {
                wait_for_exit();
                return Ok(true);
            }
            return Ok(false);
        }
        control::send(&Request::Quit).unwrap_or(Ok(Value::Null))?;
        wait_for_exit();
        Ok(true)
    }
}

/// Waits a few seconds for the wallpaper process to end (its mutex goes with it), so
/// `deepfield quit && deepfield launch` starts a new copy rather than finding the old one.
fn wait_for_exit() {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while crate::app_state::wallpaper_running() {
        if std::time::Instant::now() >= deadline {
            warn("Deep Field is still quitting");
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Starts the wallpaper (it puts the tray icon up), and waits until it answers, so a command
/// right after this one reaches it.
fn launch(args: &[String]) -> Result {
    let a = ParsedArgs::new(args, &[], &["--customize"])?;
    // The mutex, not the pipe: a copy still starting holds it before it answers, and a second
    // copy started now would only open Customize.
    if crate::app_state::wallpaper_running() {
        if a.has("--customize") {
            return crate::tray::start_customize();
        }
        println!("Deep Field is already running");
        return Ok(());
    }
    let exe = crate::login::wallpaper_exe().ok_or("deepfield-wallpaper.exe wasn't found next to deepfield.exe")?;
    crate::login::spawn_detached(&exe, &[]).map_err(|e| format!("couldn't start Deep Field: {e}"))?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !control::is_running() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if !control::is_running() {
        warn("Deep Field started but isn't answering yet");
    }
    if a.has("--customize") {
        crate::tray::start_customize()?;
    }
    Ok(())
}
