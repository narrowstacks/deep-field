//! The commands that read or change the wallpaper. The core runs them (deepfield_core::cli::service,
//! shared with the Mac): their arguments, checks and messages are its, and it asks `DesktopApp`
//! for what only this side knows or can do, which the host answers where it's the platform's.
//! `launch` alone is the desktop's own. The commands run in their own process against the settings
//! files, which the wallpaper and the Customize window watch, and go to the running wallpaper
//! through the host's pipe or socket only for what it alone can do. A settings
//! change goes to it as the keys that changed, so it shows at once (with a transition when asked)
//! and the wallpaper, the only writer of config.json while it runs, is the one that saves it.

use deepfield_core::cli::service::{self as core, App, Commit, Context, Login, NextChange, ScheduleInfo, Status};
use deepfield_desktop::control::Request;
use deepfield_desktop::host::Host;
use serde_json::Value;

use super::keys;
use super::ParsedArgs;
use crate::app_state::AppState;
use crate::config::WallpaperConfig;
use crate::config_store::ConfigStore;
use crate::presets::{PresetStore, UserPreset};
use crate::schedule::{self, Mode, ScheduleStore};

type Result<T = ()> = std::result::Result<T, String>;

pub fn run(name: &str, args: &[String]) -> Result {
    if name == "launch" {
        return launch(args);
    }
    let cwd = std::env::current_dir().unwrap_or_default();
    let home = keys::home();
    // the commands that don't need to know are spared the round trip
    let host = crate::host();
    let running = !matches!(name, "login" | "customize") && host.is_answering();
    let ctx = Context { platform: host.platform(), running, cwd: &cwd, home: &home };
    let mut app = DesktopApp { host, running, config: None, store: None, notes: Vec::new() };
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
/// through its pipe or socket.
struct DesktopApp {
    host: &'static dyn Host,
    running: bool,
    /// the settings the command read, which a change is measured against
    config: Option<WallpaperConfig>,
    store: Option<PresetStore>,
    /// printed after the command's own output
    notes: Vec<String>,
}

impl App for DesktopApp {
    /// The running wallpaper's settings, or the saved ones.
    fn settings(&mut self) -> (WallpaperConfig, Vec<UserPreset>) {
        let config = self.running.then(|| self.host.live_config()).flatten().unwrap_or_else(ConfigStore::saved);
        let store = PresetStore::load();
        let presets = store.presets().to_vec();
        self.config = Some(config.clone());
        self.store = Some(store);
        (config, presets)
    }

    fn status(&mut self) -> Status {
        let live = if self.running { self.host.send(&Request::Status).and_then(|r| r.ok()) } else { None };
        Status {
            version: super::version().to_string(),
            wallpaper: AppState::load().wallpaper_enabled,
            paused: live.as_ref().and_then(|v| v.get("paused")).and_then(Value::as_bool),
            focus_filter: None,
            login: Some(self.host.login_item().is_some()),
        }
    }

    fn schedule(&mut self) -> ScheduleInfo {
        let store = ScheduleStore::load();
        let s = store.schedule().clone();
        let next = if s.enabled { s.slot(schedule::now(), self.host.calendar()).and_then(|x| x.next) } else { None };
        ScheduleInfo {
            enabled: s.enabled,
            rotating: s.mode == Mode::Rotate,
            entries: s.entries.len(),
            fade_seconds: s.fade_seconds,
            transition: s.transition,
            next: next.map(|at| {
                let local = self.host.local_time_string(at);
                NextChange { at, time: local.clone(), date_time: local }
            }),
            // as the Customize window's caption and the tray's tooltip say it
            note: store.problem().or_else(|| store.note()),
        }
    }

    fn login(&mut self) -> Login {
        if self.host.login_item().is_some() { Login::On } else { Login::Off }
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
            if let Some(reply) = self.host.send(&req) {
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
        if let Some(reason) = crate::sky_cover::hidden_reason(kind, c, &self.host.monitor_aspects(), at) {
            return Err(reason);
        }
        crate::demo::request(id);
        Ok(())
    }

    fn set_wallpaper(&mut self, on: Option<bool>) -> bool {
        AppState::update(|s| s.set_on_desktop(on.unwrap_or(!s.wallpaper_enabled))).wallpaper_enabled
    }

    fn set_paused(&mut self, paused: bool) -> Result {
        self.host.send(&Request::Pause { paused }).unwrap_or(Err("Deep Field quit".into())).map(|_| ())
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
        if let Some(skipped) = st.schedule().skipped(schedule::now(), self.host.calendar()) {
            st.set(skipped);
        }
        st.save_error.map_or(Ok(()), |e| Err(format!("couldn't save the schedule: {e}")))
    }

    fn set_login(&mut self, on: bool) -> Result {
        self.host.set_login_item(on)
    }

    /// The Customize window is a program of its own here, so it opens whether or not the
    /// wallpaper is running. A section to show goes in the file the tray's requests use too.
    fn open_customize(&mut self, section: Option<&str>) -> Result {
        if let Some(s) = section {
            let _ = std::fs::create_dir_all(crate::config_store::dir());
            std::fs::write(deepfield_desktop::tray_menu::customize_request_path(), format!("show-{s}"))
                .map_err(|e| e.to_string())?;
        }
        self.host.start_customize()
    }

    fn quit(&mut self) -> Result<bool> {
        self.host.close_customize();
        if !self.running {
            // an older copy without the pipe still has its windows to ask
            if self.host.quit_unanswering() {
                wait_for_exit(self.host);
                return Ok(true);
            }
            return Ok(false);
        }
        self.host.send(&Request::Quit).unwrap_or(Ok(Value::Null))?;
        wait_for_exit(self.host);
        Ok(true)
    }
}

/// Waits a few seconds for the wallpaper process to end (its mutex or lock goes with it), so
/// `deepfield quit && deepfield launch` starts a new copy rather than finding the old one.
fn wait_for_exit(host: &dyn Host) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while host.wallpaper_running() {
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
    let host = crate::host();
    // The mutex or lock, not the pipe: a copy still starting holds it before it answers, and a
    // second copy started now would only open Customize.
    if host.wallpaper_running() {
        if a.has("--customize") {
            return host.start_customize();
        }
        println!("Deep Field is already running");
        return Ok(());
    }
    host.start_wallpaper()?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !host.is_answering() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if !host.is_answering() {
        warn("Deep Field started but isn't answering yet");
    }
    if a.has("--customize") {
        host.start_customize()?;
    }
    Ok(())
}
