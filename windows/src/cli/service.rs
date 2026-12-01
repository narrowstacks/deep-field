//! The commands that read or change the wallpaper. The settings, preset and event verbs are the
//! core's (deepfield_core::cli::service, shared with the Mac), which says what to change; the rest
//! (on, off, pause, schedule, login, customize, quit, launch) are Windows' own. They run in the
//! command's own process against the settings files, which the wallpaper and the Customize window
//! watch, and go to the running wallpaper through `control` only for what it alone can do. A
//! settings change goes to it as the keys that changed, so it shows at once (with a transition when
//! asked) and the wallpaper, the only writer of config.json while it runs, is the one that saves it.

use std::path::PathBuf;

use deepfield_core::cli::service::{self as core, Context, Effects, Status};
use deepfield_core::cli::Platform;
use serde_json::{json, Value};

use super::keys;
use super::ParsedArgs;
use crate::app_state::AppState;
use crate::config::WallpaperConfig;
use crate::config_store::ConfigStore;
use crate::control::{self, Request};
use crate::presets::PresetStore;
use crate::schedule::{self, Mode, ScheduleStore, SystemCalendar};

type Result<T = ()> = std::result::Result<T, String>;

struct Service {
    cwd: PathBuf,
    running: bool,
}

pub fn run(name: &str, args: &[String]) -> Result {
    let cwd = std::env::current_dir().unwrap_or_default();
    // launch and the commands that don't need to know are spared the round trip
    let running = !matches!(name, "launch" | "login" | "customize") && control::is_running();
    let s = Service { cwd, running };
    match name {
        n if core::handles(n) => s.core(n, args),
        "on" => s.wallpaper(args, Some(true)),
        "off" => s.wallpaper(args, Some(false)),
        "toggle" => s.wallpaper(args, None),
        "pause" => s.pause(args, true),
        "resume" => s.pause(args, false),
        "schedule" => s.schedule(args),
        "login" => s.login(args),
        "customize" => s.customize(args),
        "launch" => launch(args),
        "quit" => s.quit(args),
        _ => Err(format!("unknown command {name}")),
    }
}

fn warn(s: &str) {
    eprintln!("{s}");
}

impl Service {
    fn require_running(&self, what: &str) -> Result {
        if self.running {
            Ok(())
        } else {
            Err(format!("Deep Field isn't running, so there's nothing to {what}. Start it with `deepfield launch`."))
        }
    }

    fn saved_note(&self) {
        if !self.running {
            warn("Deep Field isn't running; saved for its next launch.");
        }
    }

    /// What's showing: the running wallpaper's settings, or the saved ones.
    fn config(&self) -> WallpaperConfig {
        if self.running {
            if let Some(c) = control::live_config() {
                return c;
            }
        }
        ConfigStore::saved()
    }

    // MARK: settings, presets and events

    /// One of the core's verbs, then what it asks for: the config shown (or saved), the presets
    /// saved, an event started.
    fn core(&self, name: &str, args: &[String]) -> Result {
        let cwd = self.cwd.clone();
        let home = keys::home();
        let mut store = PresetStore::load();
        let ctx = Context {
            platform: Platform::Windows,
            running: self.running,
            config: self.config(),
            presets: store.presets.clone(),
            cwd: &cwd,
            home: &home,
            status: (name == "status").then(|| self.status()),
        };
        let (o, effects) = core::run(name, args, &ctx);
        let Effects { commit, presets, event } = effects;
        // saved before it is reported, so "Saved" is never printed for a list that wasn't
        if let Some(list) = presets {
            store.replace(list)?;
        }
        print!("{}", o.out);
        eprint!("{}", o.err);
        if name.starts_with("preset") {
            if let Some(p) = store.problem() {
                warn(&format!("note: {p}"));
            }
        }
        if let Some(c) = commit {
            self.commit(keys::patch_between(&ctx.config, &c.config), c.fade, c.style.raw())?;
        }
        if let Some(e) = event {
            let c = &ctx.config;
            // at the moment the wallpaper is showing, as Show Me checks it
            let at = crate::demo::wallpaper_elapsed().unwrap_or(300.0);
            let kind = crate::events::NAMED.iter().find(|n| n.1.id == e.id).map(|n| n.1).ok_or("no such event")?;
            if let Some(reason) = crate::sky_cover::hidden_reason(kind, c, &crate::wallpaper::monitor_aspects(), at) {
                return Err(reason);
            }
            if let Some(note) = e.note {
                warn(&note);
            }
            crate::demo::request(e.id);
        }
        // an empty error: the core printed its message already
        if o.code == 0 { Ok(()) } else { Err(String::new()) }
    }

    /// Shows the settings the command changed: over `fade` seconds in the running wallpaper, which
    /// applies them to what it shows now and saves, or saved on top of the file for its next
    /// launch (the core said so already). Only the changed keys go, so a change made since the
    /// command read the settings (a slider in the Customize window, the schedule) stays. The
    /// core printed its warnings already, so the second application's go unsaid.
    fn commit(&self, patch: keys::Patch, fade: f64, style: &str) -> Result {
        if patch.is_empty() {
            return Ok(());
        }
        if self.running {
            let req = Request::Patch { patch: patch.clone(), fade, style: style.to_string() };
            if let Some(reply) = control::send(&req) {
                return reply.map(|_| ()).map_err(|e| format!("couldn't save the settings: {e}"));
            }
            // it quit in between: save instead
            warn("Deep Field isn't running; saved for its next launch.");
        }
        let mut store = ConfigStore::load();
        if let Some(e) = &store.unreadable {
            warn(&store.unreadable_note(e));
        }
        store.patch(&patch).map(|_| ()).map_err(|e| format!("couldn't save the settings: {}", e.reason()))
    }

    /// What `status` shows that only this side knows.
    fn status(&self) -> Status {
        let live = if self.running { control::send(&Request::Status).and_then(|r| r.ok()) } else { None };
        let sched = ScheduleStore::load().schedule;
        let next = if sched.enabled { sched.slot(schedule::now(), &SystemCalendar).and_then(|s| s.next) } else { None };
        Status {
            version: super::version().to_string(),
            wallpaper: AppState::load().wallpaper_enabled,
            paused: live.as_ref().and_then(|v| v.get("paused")).and_then(Value::as_bool),
            schedule_enabled: sched.enabled,
            schedule_rotating: sched.mode == Mode::Rotate,
            schedule_entries: sched.entries.len(),
            next_change: next.map(|n| (iso8601(n), schedule::local_time_string(n))),
            focus_filter: None,
            login: Some(crate::login::login_item().is_some()),
        }
    }

    // MARK: app state

    fn wallpaper(&self, args: &[String], on: Option<bool>) -> Result {
        ParsedArgs::new(args, &[], &[])?;
        let state = AppState::update(|s| s.wallpaper_enabled = on.unwrap_or(!s.wallpaper_enabled));
        self.saved_note();
        println!("{}", if state.wallpaper_enabled { "Shown on the desktop" } else { "Hidden from the desktop" });
        Ok(())
    }

    fn pause(&self, args: &[String], paused: bool) -> Result {
        ParsedArgs::new(args, &[], &[])?;
        self.require_running(if paused { "pause" } else { "resume" })?;
        control::send(&Request::Pause { paused }).unwrap_or(Err("Deep Field quit".into())).map(|_| ())
    }

    fn schedule(&self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &[], &["--json"])?;
        let mut st = ScheduleStore::load();
        let sub = a.positional.first().map(String::as_str).unwrap_or("status");
        match sub {
            "on" | "off" => {
                if st.schedule.entries.is_empty() {
                    return Err("nothing is scheduled yet; set it up in Customize > Schedule".into());
                }
                let mut s = st.schedule.clone();
                s.enabled = sub == "on";
                st.set(s);
                self.saved_note();
                Ok(())
            }
            "next" | "skip" => {
                let s = &st.schedule;
                if !s.enabled || s.mode != Mode::Rotate || s.entries.len() < 2 {
                    return Err("skipping ahead needs a rotating schedule with more than one entry, turned on".into());
                }
                if let Some(skipped) = s.skipped(schedule::now(), &SystemCalendar) {
                    st.set(skipped);
                }
                self.saved_note();
                Ok(())
            }
            "status" => {
                let s = &st.schedule;
                let next = if s.enabled { s.slot(schedule::now(), &SystemCalendar).and_then(|x| x.next) } else { None };
                let mode = if s.mode == Mode::Rotate { "rotate" } else { "timed" };
                if a.has("--json") {
                    let mut info = json!({ "enabled": s.enabled, "mode": mode, "entries": s.entries.len(),
                                           "fadeSeconds": s.fade_seconds, "transition": s.transition.raw() });
                    if let Some(n) = next {
                        info["next"] = json!(iso8601(n));
                    }
                    println!("{}", keys::json(&info, true));
                    return Ok(());
                }
                println!("Schedule {}: {}, {} entries, {} over {} s", if s.enabled { "on" } else { "off" },
                         if s.mode == Mode::Rotate { "rotating" } else { "timed" }, s.entries.len(),
                         s.transition.title().to_lowercase(), keys::number(s.fade_seconds));
                if let Some(n) = next {
                    println!("Next change at {}", schedule::local_time_string(n));
                }
                Ok(())
            }
            _ => Err("usage: deepfield schedule [status|on|off|next]".into()),
        }
    }

    fn login(&self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &[], &[])?;
        match a.positional.first().map(String::as_str).unwrap_or("status") {
            "on" => crate::login::set_login_item(true)?,
            "off" => crate::login::set_login_item(false)?,
            "status" => {}
            _ => return Err("usage: deepfield login [status|on|off]".into()),
        }
        println!("{}", if crate::login::login_item().is_some() { "Starts at login" } else { "Doesn't start at login" });
        Ok(())
    }

    /// The Customize window is a program of its own here, so it opens whether or not the
    /// wallpaper is running.
    fn customize(&self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &["--section"], &[])?;
        let sections = ["scene", "sky", "image", "system", "phone", "schedule"];
        if let Some(name) = a.value("--section") {
            let s = sections.iter().find(|s| s.eq_ignore_ascii_case(name))
                .ok_or(format!("no section \u{201C}{name}\u{201D} (choose from {})", sections.join(", ")))?;
            let _ = std::fs::create_dir_all(crate::config_store::dir());
            std::fs::write(crate::tray::customize_request_path(), format!("show-{s}")).map_err(|e| e.to_string())?;
        }
        crate::tray::start_customize()
    }

    fn quit(&self, args: &[String]) -> Result {
        ParsedArgs::new(args, &[], &[])?;
        crate::tray::close_customize();
        if !self.running {
            // an older copy without the pipe still has its windows to ask
            if crate::wallpaper::quit_running() {
                wait_for_exit();
                return Ok(());
            }
            println!("Deep Field isn't running");
            return Ok(());
        }
        control::send(&Request::Quit).unwrap_or(Ok(Value::Null))?;
        wait_for_exit();
        Ok(())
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

/// A schedule time (seconds from 2001, as the Mac counts) as ISO 8601 in UTC.
fn iso8601(t: f64) -> String {
    let unix = (t + schedule::REFERENCE_UNIX).floor() as i64;
    let (days, secs) = (unix.div_euclid(86_400), unix.rem_euclid(86_400));
    let (y, m, d) = schedule::civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", secs / 3600, secs / 60 % 60, secs % 60)
}

#[cfg(test)]
mod tests {
    #[test]
    fn iso_dates() {
        // 2001-01-01T00:00:00Z is the schedule's zero
        assert_eq!(super::iso8601(0.0), "2001-01-01T00:00:00Z");
        assert_eq!(super::iso8601(86_400.0 * 366.0 + 3723.0), "2002-01-02T01:02:03Z");
    }
}
