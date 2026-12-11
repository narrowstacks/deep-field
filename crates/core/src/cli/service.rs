//! The commands that read or change the wallpaper, for both apps: the settings (`status`, `get`,
//! `set`, `scene`, `reset`, `keys`), the lists and presets (`scenes`, `presets`, `preset`), the
//! events (`events`, `event`) and the app itself (`on`, `off`, `toggle`, `pause`, `resume`,
//! `schedule`, `login`, `customize`, `quit`). Their arguments, checks and messages are all here;
//! what only the app can do (read its live state, show or save a change, open a window, quit) it
//! does through `App`, the Mac in the app or on its saved settings, Windows through its pipe or
//! the settings files. That keeps the running app and the platform's storage out of here.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use super::{resolve, Output, ParsedArgs, Platform};
use crate::config::{SceneKind, WallpaperConfig};
use crate::events::NAMED;
use crate::keys;
use crate::presets::{named, new_id, read_file, same_name, UserPreset, FILE_EXTENSION};
use crate::schedule::{civil_from_days, REFERENCE_UNIX};
use crate::transition::TransitionStyle;

/// The verbs `run` takes. `launch` is each app's own, since starting a program is all it does.
pub const VERBS: [&str; 20] = [
    "status", "get", "set", "scene", "reset", "keys", "scenes", "presets", "preset", "events", "event", "on", "off", "toggle",
    "pause", "resume", "schedule", "login", "customize", "quit",
];

/// The verbs that read the settings and presets (`App::settings`), which the others leave unread.
pub const SETTINGS_VERBS: [&str; 11] = ["status", "get", "set", "scene", "reset", "keys", "scenes", "presets", "preset", "events", "event"];

/// The Customize window's sections, as `customize --section` names them.
pub const SECTIONS: [&str; 6] = ["scene", "sky", "image", "system", "phone", "schedule"];

/// What the app knows about itself, for `status`.
#[derive(Clone, Debug, Default)]
pub struct Status {
    pub version: String,
    /// whether the scene is on the desktop
    pub wallpaper: bool,
    /// whether the animation is paused, when the running app said
    pub paused: Option<bool>,
    /// Mac: whether a Focus filter is choosing the wallpaper
    pub focus_filter: Option<bool>,
    /// Windows: whether it starts at login
    pub login: Option<bool>,
}

/// The schedule, as `schedule` and `status` describe it.
#[derive(Clone, Debug, PartialEq)]
pub struct ScheduleInfo {
    pub enabled: bool,
    /// rotating through the entries, rather than switching at set times
    pub rotating: bool,
    pub entries: usize,
    pub fade_seconds: f64,
    pub transition: TransitionStyle,
    /// the next switch, if one is due (left unsaid while the schedule is off)
    pub next: Option<NextChange>,
    /// what's wrong with the saved schedule (it didn't read, a copy was kept, entries this version
    /// can't read), as the app's Schedule section says it
    pub note: Option<String>,
}

/// When the schedule next switches, in the forms the commands print it.
#[derive(Clone, Debug, PartialEq)]
pub struct NextChange {
    /// seconds from 2001 (Swift's reference date), as the schedule counts them
    pub at: f64,
    /// the local time, for `status`
    pub time: String,
    /// the local date and time, for `schedule`
    pub date_time: String,
}

/// Whether the app starts at login.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Login {
    On,
    Off,
    /// Mac: asked for, waiting for the user's approval in System Settings
    Pending,
}

pub struct Context<'a> {
    pub platform: Platform,
    /// whether the app is running, so a change shows at once
    pub running: bool,
    pub cwd: &'a Path,
    pub home: &'a Path,
}

/// Settings to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Commit {
    pub config: WallpaperConfig,
    /// seconds to transition over, 0 to cut
    pub fade: f64,
    pub style: TransitionStyle,
}

/// What each app does for the commands: it reads what only it knows and carries out the changes
/// they decide on. An `Err` is printed as the command's error. `commit` and `start_event` come
/// only after `settings`, which their verbs, all in `SETTINGS_VERBS`, read first.
pub trait App {
    /// The settings showing (or saved, when the app isn't running) and the saved presets, read
    /// only by the verbs that use them.
    fn settings(&mut self) -> (WallpaperConfig, Vec<UserPreset>);
    fn status(&mut self) -> Status;
    fn schedule(&mut self) -> ScheduleInfo;
    fn login(&mut self) -> Login;

    /// Shows the settings in the running app (over `fade` seconds), or saves them for its next
    /// launch.
    fn commit(&mut self, c: Commit) -> Result;
    /// Replaces the saved presets with `list`.
    fn save_presets(&mut self, list: Vec<UserPreset>) -> Result;
    /// Starts the event in the running app, once it has checked the event can be seen (the sky
    /// can hide it).
    fn start_event(&mut self, id: u64) -> Result;
    /// Shows or hides the scene on the desktop, `None` toggling it; whether it's shown now.
    fn set_wallpaper(&mut self, on: Option<bool>) -> bool;
    /// Pauses or resumes the running app's animation.
    fn set_paused(&mut self, paused: bool) -> Result;
    /// Turns the schedule on or off; Err when it couldn't be saved.
    fn set_schedule(&mut self, enabled: bool) -> Result;
    /// Moves a rotating schedule on to its next entry now.
    fn skip_schedule(&mut self) -> Result;
    fn set_login(&mut self, on: bool) -> Result;
    /// Opens the Customize window, at one of `SECTIONS` when given.
    fn open_customize(&mut self, section: Option<&str>) -> Result;
    /// Asks the running app to quit; false when none was running.
    fn quit(&mut self) -> Result<bool>;
}

type Result<T = ()> = std::result::Result<T, String>;

struct Settings {
    config: WallpaperConfig,
    presets: Vec<UserPreset>,
}

struct Service<'a> {
    ctx: &'a Context<'a>,
    s: &'a Settings,
    app: &'a mut dyn App,
    o: Output,
}

/// Runs one of `VERBS`, asking `app` for what only it can do; what it printed.
pub fn run(name: &str, args: &[String], ctx: &Context, app: &mut dyn App) -> Output {
    let (config, presets) = if SETTINGS_VERBS.contains(&name) { app.settings() } else { Default::default() };
    let settings = Settings { config, presets };
    let mut s = Service { ctx, s: &settings, app, o: Output::default() };
    let r = match name {
        "status" => s.status(args),
        "get" => s.get(args),
        "set" => s.set(args),
        "scene" => s.scene(args),
        "reset" => s.reset(args),
        "keys" => s.keys(args),
        "scenes" => s.scenes(args),
        "presets" => s.presets(args),
        "preset" => s.preset(args),
        "events" => s.events(args),
        "event" => s.event(args),
        "on" => s.wallpaper(args, Some(true)),
        "off" => s.wallpaper(args, Some(false)),
        "toggle" => s.wallpaper(args, None),
        "pause" => s.pause(args, true),
        "resume" => s.pause(args, false),
        "schedule" => s.schedule(args),
        "login" => s.login(args),
        "customize" => s.customize(args),
        "quit" => s.quit(args),
        _ => Err(format!("unknown command {name}")),
    };
    if let Err(e) = r {
        s.o.fail(&e);
    }
    s.o
}

const CHANGE_VALUES: [&str; 3] = ["--fade", "--style", "--preset"];

impl Service<'_> {
    fn print(&mut self, s: &str) {
        self.o.print(s);
    }

    fn path(&self, p: &str) -> PathBuf {
        resolve(p, self.ctx.cwd, self.ctx.home, self.ctx.platform)
    }

    /// Shows `new`: over `--fade` seconds when the app is running, or saved for its next launch.
    fn commit(&mut self, new: WallpaperConfig, a: &ParsedArgs) -> Result {
        let fade = a.double("--fade")?.unwrap_or(0.0).max(0.0);
        let style = match a.value("--style") {
            None => TransitionStyle::Dissolve,
            Some(s) => TransitionStyle::ALL.into_iter().find(|t| keys::same_name(t.raw(), s)).ok_or_else(|| {
                let all: Vec<&str> = TransitionStyle::ALL.iter().map(|t| t.raw()).collect();
                format!("no transition style \u{201C}{s}\u{201D} (choose from {})", all.join(", "))
            })?,
        };
        self.app.commit(Commit { config: new, fade, style })?;
        self.saved_note();
        Ok(())
    }

    fn saved_note(&mut self) {
        if !self.ctx.running {
            self.o.warn("Deep Field isn't running; saved for its next launch.");
        }
    }

    fn apply_changes(&mut self, assignments: &[String], preset: Option<&str>, base: WallpaperConfig) -> Result<WallpaperConfig> {
        let mut c = base;
        if let Some(p) = preset {
            keys::apply_preset(p, &self.path(p), &self.s.presets, &mut c)?;
        }
        let (new, warnings) = keys::apply(&keys::assignments(assignments)?, &c, true)?;
        for w in warnings {
            self.o.warn(&format!("note: {w}"));
        }
        Ok(new)
    }

    fn current_preset(&self) -> Option<&UserPreset> {
        self.s.presets.iter().find(|p| p.matches(&self.s.config))
    }

    // MARK: status

    fn status(&mut self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &[], &["--json"])?;
        let st = self.app.status();
        let sched = self.app.schedule();
        let next = sched.next.as_ref().filter(|_| sched.enabled);
        let c = &self.s.config;
        let running = self.ctx.running;
        let preset = self.current_preset().map(|p| p.name.clone());
        if a.has("--json") {
            let mut info = Map::new();
            info.insert("running".into(), json!(running));
            info.insert("version".into(), json!(st.version));
            info.insert("scene".into(), json!(c.scene.raw()));
            info.insert("sceneTitle".into(), json!(c.scene.title()));
            info.insert("wallpaper".into(), json!(st.wallpaper));
            info.insert("schedule".into(), json!(sched.enabled));
            info.insert("lockScreenStill".into(), json!(c.lock_screen_still));
            if let Some(f) = st.focus_filter {
                info.insert("focusFilter".into(), json!(f));
            }
            if let Some(l) = st.login {
                info.insert("login".into(), json!(l));
            }
            if let Some(p) = &preset {
                info.insert("preset".into(), json!(p));
            }
            if let Some(p) = st.paused {
                info.insert("paused".into(), json!(p));
            }
            if let Some(n) = next {
                info.insert("nextScheduledChange".into(), json!(iso8601(n.at)));
            }
            self.print(&keys::json(&Value::Object(info), true));
            return Ok(());
        }
        let mut lines = vec![
            format!("Deep Field {}, {}", st.version, if running { "running" } else { "not running" }),
            format!("Scene:      {} ({})", c.scene.title(), c.scene.raw()),
        ];
        if let Some(p) = preset {
            lines.push(format!("Preset:     {p}"));
        }
        let mut desktop = if st.wallpaper { "shown" } else { "hidden" }.to_string();
        if st.paused == Some(true) {
            desktop += ", paused";
        }
        lines.push(format!("Desktop:    {desktop}"));
        let mut line = if sched.enabled {
            format!("on ({}, {} entries)", if sched.rotating { "rotating" } else { "timed" }, sched.entries)
        } else {
            "off".into()
        };
        if let Some(n) = next {
            line += &format!(", next change {}", n.time);
        }
        lines.push(format!("Schedule:   {line}"));
        if st.focus_filter == Some(true) {
            lines.push("Focus:      a Focus filter is choosing the wallpaper".into());
        }
        lines.push(format!("Lock screen still: {}", if c.lock_screen_still { "on" } else { "off" }));
        if let Some(l) = st.login {
            lines.push(format!("Start at login: {}", if l { "on" } else { "off" }));
        }
        for l in lines {
            self.print(&l);
        }
        Ok(())
    }

    // MARK: settings

    fn get(&mut self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &[], &["--json", "--raw"])?;
        let c = &self.s.config;
        if a.has("--raw") || a.positional.is_empty() {
            // --raw: everything, per-scene image settings included (for `render`)
            let text = keys::json(&Value::Object(keys::settings(c, a.has("--raw"))), !a.has("--raw"));
            self.print(&text);
            return Ok(());
        }
        let values = keys::get(c, &a.positional)?;
        if a.has("--json") {
            let v = if values.len() == 1 { values[0].1.clone() } else { Value::Object(values.into_iter().collect()) };
            self.print(&keys::json(&v, true));
        } else if values.len() == 1 {
            self.print(&keys::display(&values[0].1));
        } else {
            for (k, v) in values {
                self.print(&format!("{k} = {}", keys::display(&v)));
            }
        }
        Ok(())
    }

    fn set(&mut self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &CHANGE_VALUES, &[])?;
        if a.positional.is_empty() && a.value("--preset").is_none() {
            return Err("usage: deepfield set KEY=VALUE...".into());
        }
        let new = self.apply_changes(&a.positional, a.value("--preset"), self.s.config.clone())?;
        self.commit(new, &a)
    }

    fn scene(&mut self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &CHANGE_VALUES, &[])?;
        let mut c = self.s.config.clone();
        let Some(name) = a.positional.first() else {
            self.print(c.scene.raw());
            return Ok(());
        };
        c.set_scene(keys::scene_named(name, true, Some(c.scene))?);
        let new = self.apply_changes(&a.positional[1..], a.value("--preset"), c)?;
        let title = new.scene.title();
        self.commit(new, &a)?;
        self.print(title);
        Ok(())
    }

    fn reset(&mut self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &["--fade", "--style", "--scene"], &["--all"])?;
        let c = &self.s.config;
        let new = if a.has("--all") {
            let mut defaults = UserPreset::new("", WallpaperConfig::default());
            defaults.includes_place = true;
            defaults.applied(c)
        } else if !a.positional.is_empty() {
            keys::reset(&a.positional, c)?
        } else {
            let kind = match a.value("--scene") {
                Some(s) => keys::scene_named(s, true, None)?,
                None => c.scene,
            };
            crate::customization::resetting_scene(c, kind)
        };
        self.commit(new, &a)
    }

    fn keys(&mut self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &["--scene"], &["--all", "--names", "--json"])?;
        let mut c = self.s.config.clone();
        // switched to, for the tilt and image settings that scene has
        if !a.has("--all") {
            if let Some(name) = a.value("--scene") {
                c.set_scene(keys::scene_named(name, false, None)?);
            }
        }
        let list = keys::listed_keys(&c, a.has("--all"));
        if a.has("--names") {
            for k in list {
                self.print(&k);
            }
            return Ok(());
        }
        let rows = keys::rows(&c, &list);
        if a.has("--json") {
            let out: Vec<Value> = rows.iter().map(|r| json!({ "key": r.key, "value": r.value, "type": r.kind })).collect();
            self.print(&keys::json(&Value::Array(out), true));
            return Ok(());
        }
        let w0 = rows.iter().map(|r| r.key.chars().count()).max().unwrap_or(0);
        let w1 = rows.iter().map(|r| r.value.chars().count()).max().unwrap_or(0).min(28);
        for r in rows {
            let pad = w1.max(r.value.chars().count()) + 2;
            self.print(&format!("{:<w0$}{:<pad$}{}", r.key, r.value, r.kind, w0 = w0 + 2));
        }
        Ok(())
    }

    // MARK: lists

    fn scenes(&mut self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &[], &["--names", "--json"])?;
        let listed = SceneKind::listed();
        let current = self.s.config.scene;
        if a.has("--names") {
            for k in listed {
                self.print(k.raw());
            }
            return Ok(());
        }
        if a.has("--json") {
            let out: Vec<Value> = listed.iter().map(|k| json!({ "id": k.raw(), "title": k.title(), "current": *k == current })).collect();
            self.print(&keys::json(&Value::Array(out), true));
            return Ok(());
        }
        let w = listed.iter().map(|k| k.raw().len()).max().unwrap_or(0);
        for k in listed {
            self.print(&format!("{} {:<w$}{}", if k == current { "*" } else { " " }, k.raw(), k.title(), w = w + 2));
        }
        Ok(())
    }

    fn presets(&mut self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &["--scene"], &["--names", "--json"])?;
        let kind = match a.value("--scene") {
            Some(s) => keys::scene_named(s, true, None)?,
            None => self.s.config.scene,
        };
        let user: Vec<String> = self.s.presets.iter().map(|p| p.name.clone()).collect();
        let palettes: Vec<&str> = crate::palette::PaletteConfig::presets().into_iter().map(|(n, _)| n).collect();
        let colors: Vec<String> = crate::color_presets::color_presets(kind).into_iter().map(|p| p.name.to_string()).collect();
        if a.has("--names") {
            for n in user.iter().chain(&colors).map(String::as_str).chain(palettes.iter().copied()) {
                self.print(n);
            }
            return Ok(());
        }
        let current = self.current_preset().map(|p| p.name.clone());
        if a.has("--json") {
            let out = json!({ "saved": user, "scene": colors, "palette": palettes, "current": current });
            self.print(&keys::json(&out, true));
            return Ok(());
        }
        self.print("Saved presets:");
        if user.is_empty() {
            self.print("  (none yet: `deepfield preset save NAME`)");
        }
        for n in &user {
            self.print(&format!("{}{n}", if Some(n) == current.as_ref() { "* " } else { "  " }));
        }
        if !colors.is_empty() {
            self.print(&format!("{} colors:", kind.title()));
            for n in &colors {
                self.print(&format!("  {n}"));
            }
        }
        self.print("Palettes (disk, wormhole and star colors):");
        for n in palettes {
            self.print(&format!("  {n}"));
        }
        Ok(())
    }

    fn preset(&mut self, args: &[String]) -> Result {
        let (sub, rest) = args.split_first().ok_or("usage: deepfield preset apply|save|delete|rename|export|import ...")?;
        let a = ParsedArgs::new(rest, &["--fade", "--style", "--name"], &["--with-place"])?;
        let p = &a.positional;
        let mut list = self.s.presets.clone();
        let find = |list: &[UserPreset], name: &str| -> Result<UserPreset> {
            named(list, name).cloned().ok_or(format!("no saved preset called \u{201C}{name}\u{201D}"))
        };
        match sub.as_str() {
            "apply" => {
                let name = p.first().ok_or("usage: deepfield preset apply NAME|FILE [KEY=VALUE...]")?;
                let new = self.apply_changes(&p[1..], Some(name), self.s.config.clone())?;
                return self.commit(new, &a);
            }
            "save" => {
                let name = p.first().ok_or("usage: deepfield preset save NAME")?;
                let saved = save_current(&mut list, name, &self.s.config, a.has("--with-place").then_some(true));
                // saved before it's reported, so "Saved" is never printed for a list that wasn't
                self.app.save_presets(list)?;
                self.print(&format!("Saved \u{201C}{}\u{201D}", saved.name));
                return Ok(());
            }
            "delete" => {
                let name = p.first().ok_or("usage: deepfield preset delete NAME")?;
                let found = find(&list, name)?;
                list.retain(|q| q.id != found.id);
            }
            "rename" => {
                let [old, new] = &p[..] else { return Err("usage: deepfield preset rename OLD NEW".into()) };
                let found = find(&list, old)?;
                if !rename(&mut list, &found.id, new) {
                    return Err(format!("can't rename to \u{201C}{new}\u{201D}: the name is empty or another preset has it"));
                }
            }
            "export" => {
                // export [NAME] FILE: a saved preset, or the current settings
                let path = p.last().ok_or("usage: deepfield preset export [NAME] FILE.deepfield")?;
                let preset = if p.len() >= 2 {
                    find(&list, &p[0])?
                } else {
                    let c = &self.s.config;
                    let name = a.value("--name").map(String::from)
                        .or_else(|| self.current_preset().map(|p| p.name.clone()))
                        .unwrap_or_else(|| c.scene.title().to_string());
                    UserPreset::new(&name, c.clone())
                };
                let mut out = self.path(path);
                if out.extension().is_none_or(|e| e.is_empty()) {
                    let mut s = out.into_os_string();
                    s.push(format!(".{FILE_EXTENSION}"));
                    out = PathBuf::from(s);
                }
                write_atomic(&out, &preset.file_data(a.has("--with-place")))?;
                self.print(&out.display().to_string());
                return Ok(());
            }
            "import" => {
                if p.is_empty() {
                    return Err("usage: deepfield preset import FILE...".into());
                }
                // each one added as it's read, so an error keeps the ones before it
                let (mut added, mut failed) = (Vec::new(), None);
                for path in p {
                    match import(&mut list, &self.path(path)) {
                        Ok(preset) => added.push(preset.name),
                        Err(e) => {
                            failed = Some(e);
                            break;
                        }
                    }
                }
                if !added.is_empty() {
                    self.app.save_presets(list)?;
                }
                for name in added {
                    self.print(&format!("Imported \u{201C}{name}\u{201D}"));
                }
                return failed.map_or(Ok(()), Err);
            }
            other => return Err(format!("unknown preset command {other} (apply, save, delete, rename, export, import)")),
        }
        self.app.save_presets(list)
    }

    // MARK: events

    fn events(&mut self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &[], &["--names", "--json", "--all"])?;
        let every = a.has("--all") || a.has("--names");
        let current = self.s.config.scene;
        let list: Vec<_> = NAMED.iter()
            .filter(|e| every || e.2 == Some(current) || (e.2.is_none() && !current.draws_real_sky()))
            .collect();
        if a.has("--names") {
            for e in list {
                self.print(e.0);
            }
            return Ok(());
        }
        if a.has("--json") {
            let out: Vec<Value> = list.iter()
                .map(|e| json!({ "name": e.0, "id": e.1.id, "scene": e.2.map(|s| s.raw()).unwrap_or("sky") }))
                .collect();
            self.print(&keys::json(&Value::Array(out), true));
            return Ok(());
        }
        let w = list.iter().map(|e| e.0.len()).max().unwrap_or(0);
        for e in &list {
            self.print(&format!("{:<w$}{:<4}{}", e.0, e.1.id, e.2.map(|s| s.title()).unwrap_or("sky (shared)"), w = w + 2));
        }
        if !a.has("--all") {
            self.print(&if list.is_empty() {
                format!("(none in {}; --all lists every scene's)", current.title())
            } else {
                "(this scene's and the sky's; --all lists every scene's)".to_string()
            });
        }
        Ok(())
    }

    /// Finds the event and checks it can happen in the scene; the app then checks it can be seen
    /// (the sky can hide it) and starts it.
    fn event(&mut self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &[], &[])?;
        let name = a.positional.first().ok_or("usage: deepfield event NAME|ID (`deepfield events` lists them)")?;
        let norm = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
        let e = NAMED.iter().find(|e| norm(e.0) == norm(name) || e.1.id.to_string() == *name)
            .ok_or(format!("no event called \u{201C}{name}\u{201D}; `deepfield events --all` lists them"))?;
        self.require_running("show")?;
        let scene = self.s.config.scene;
        if let Some(reason) = crate::events::real_sky_reason(e.0, e.2, scene) {
            return Err(reason);
        }
        let note = e.2.filter(|s| *s != scene)
            .map(|s| format!("note: {} happens in {}; switch with `deepfield scene {}` to see it", e.0, s.title(), s.raw()));
        self.app.start_event(e.1.id)?;
        if let Some(note) = note {
            self.o.warn(&note);
        }
        Ok(())
    }

    // MARK: the app

    fn require_running(&self, what: &str) -> Result {
        if self.ctx.running {
            Ok(())
        } else {
            Err(format!("Deep Field isn't running, so there's nothing to {what}. Start it with `deepfield launch`."))
        }
    }

    fn wallpaper(&mut self, args: &[String], on: Option<bool>) -> Result {
        ParsedArgs::new(args, &[], &[])?;
        let shown = self.app.set_wallpaper(on);
        self.saved_note();
        self.print(if shown { "Shown on the desktop" } else { "Hidden from the desktop" });
        Ok(())
    }

    fn pause(&mut self, args: &[String], paused: bool) -> Result {
        ParsedArgs::new(args, &[], &[])?;
        self.require_running(if paused { "pause" } else { "resume" })?;
        self.app.set_paused(paused)
    }

    fn schedule(&mut self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &[], &["--json"])?;
        let s = self.app.schedule();
        match a.positional.first().map(String::as_str).unwrap_or("status") {
            sub @ ("on" | "off") => {
                if s.entries == 0 {
                    // a saved schedule that didn't read shows as empty: say why, rather than "yet"
                    return Err(match &s.note {
                        Some(n) => format!("nothing to turn {sub}: {n}; see Customize > Schedule"),
                        None => "nothing is scheduled yet; set it up in Customize > Schedule".into(),
                    });
                }
                self.app.set_schedule(sub == "on")?;
            }
            "next" | "skip" => {
                if !s.enabled || !s.rotating || s.entries < 2 {
                    return Err("skipping ahead needs a rotating schedule with more than one entry, turned on".into());
                }
                self.app.skip_schedule()?;
            }
            "status" => {
                let next = s.next.as_ref().filter(|_| s.enabled);
                if a.has("--json") {
                    let mut info = json!({ "enabled": s.enabled, "mode": if s.rotating { "rotate" } else { "timed" },
                                           "entries": s.entries, "fadeSeconds": s.fade_seconds, "transition": s.transition.raw() });
                    if let Some(n) = next {
                        info["next"] = json!(iso8601(n.at));
                    }
                    if let Some(n) = &s.note {
                        info["note"] = json!(n);
                    }
                    self.print(&keys::json(&info, true));
                    return Ok(());
                }
                self.print(&format!("Schedule {}: {}, {} entries, {} over {} s", if s.enabled { "on" } else { "off" },
                                    if s.rotating { "rotating" } else { "timed" }, s.entries,
                                    s.transition.title().to_lowercase(), keys::number(s.fade_seconds)));
                if let Some(n) = next {
                    self.print(&format!("Next change at {}", n.date_time));
                }
                if let Some(n) = &s.note {
                    self.print(n);
                }
                return Ok(());
            }
            _ => return Err("usage: deepfield schedule [status|on|off|next]".into()),
        }
        self.saved_note();
        Ok(())
    }

    fn login(&mut self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &[], &[])?;
        match a.positional.first().map(String::as_str).unwrap_or("status") {
            "on" => self.app.set_login(true)?,
            "off" => self.app.set_login(false)?,
            "status" => {}
            _ => return Err("usage: deepfield login [status|on|off]".into()),
        }
        // each in its own words, as its help says it: a Mac app launches, a Windows or Linux
        // program starts
        let state = (self.app.login(), self.ctx.platform != Platform::Mac);
        self.print(match state {
            (Login::On, false) => "Launches at login",
            (Login::On, true) => "Starts at login",
            (Login::Pending, _) => "Waiting for approval in System Settings > General > Login Items",
            (Login::Off, false) => "Doesn't launch at login",
            (Login::Off, true) => "Doesn't start at login",
        });
        Ok(())
    }

    fn customize(&mut self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &["--section"], &[])?;
        // Windows' and Linux's Customize window is a program of its own, so it opens whether or
        // not the wallpaper is running; the Mac's is the app's
        if self.ctx.platform == Platform::Mac {
            self.require_running("open")?;
        }
        let section = match a.value("--section") {
            None => None,
            Some(name) => Some(*SECTIONS.iter().find(|s| s.eq_ignore_ascii_case(name)).ok_or_else(|| {
                format!("no section \u{201C}{name}\u{201D} (choose from {})", SECTIONS.join(", "))
            })?),
        };
        self.app.open_customize(section)
    }

    fn quit(&mut self, args: &[String]) -> Result {
        ParsedArgs::new(args, &[], &[])?;
        if !self.app.quit()? {
            self.print("Deep Field isn't running");
        }
        Ok(())
    }
}

/// A schedule time (seconds from 2001, as the schedule counts) as ISO 8601 in UTC, to the second.
/// Rounded to the millisecond, then cut to the second, as Foundation's ISO8601DateFormatter does.
fn iso8601(t: f64) -> String {
    let unix = (((t + REFERENCE_UNIX) * 1000.0).round() as i64).div_euclid(1000);
    let (days, secs) = (unix.div_euclid(86_400), unix.rem_euclid(86_400));
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", secs / 3600, secs / 60 % 60, secs % 60)
}

// MARK: the preset list, edited as the Mac's PresetStore does

/// Saves `config` under `name`, replacing a preset of the same name (which keeps its place option
/// unless `include_place` is given).
fn save_current(list: &mut Vec<UserPreset>, name: &str, config: &WallpaperConfig, include_place: Option<bool>) -> UserPreset {
    let trimmed = name.trim();
    let mut p = UserPreset::new(if trimmed.is_empty() { "Untitled" } else { trimmed }, config.clone());
    p.includes_place = include_place.unwrap_or(false);
    if let Some(i) = list.iter().position(|q| same_name(&q.name, &p.name)) {
        p.id = list[i].id.clone();
        p.includes_place = include_place.unwrap_or(list[i].includes_place);
        list[i] = p.clone();
    } else {
        list.push(p.clone());
    }
    p
}

/// False, changing nothing, when the name is empty or another preset has it.
fn rename(list: &mut [UserPreset], id: &str, name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() || named(list, trimmed).is_some_and(|o| o.id != id) {
        return false;
    }
    let Some(p) = list.iter_mut().find(|p| p.id == id) else { return false };
    p.name = trimmed.to_string();
    true
}

/// Reads a `.deepfield` file and adds it (a name already in use gets a number).
fn import(list: &mut Vec<UserPreset>, path: &Path) -> Result<UserPreset> {
    let mut p = read_file(path)?;
    p.id = new_id();
    let base = p.name.clone();
    let (mut name, mut n) = (base.clone(), 2);
    while named(list, &name).is_some() {
        name = format!("{base} {n}");
        n += 1;
    }
    p.name = name;
    list.push(p.clone());
    Ok(p)
}

/// Written beside the file and renamed into place, so a reader never sees half of it.
/// A folder that isn't there is an error, as before, rather than made: likely a typo.
fn write_atomic(path: &Path, text: &str) -> Result {
    let err = |e: std::io::Error| format!("can't write {}: {e}", path.display());
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::metadata(dir).map_err(err)?;
    }
    crate::store::write_atomic(path, text).map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An app that answers from its fields and records what it's asked to do.
    struct Fake {
        platform: Platform,
        running: bool,
        config: WallpaperConfig,
        presets: Vec<UserPreset>,
        status: Status,
        schedule: ScheduleInfo,
        login: Login,
        wallpaper: bool,
        commit: Option<Commit>,
        saved: Option<Vec<UserPreset>>,
        event: Option<u64>,
        /// the other changes, in order
        done: Vec<String>,
        /// what `start_event` and `set_login` fail with
        refuse: Option<String>,
    }

    fn fake(config: WallpaperConfig, presets: Vec<UserPreset>, running: bool) -> Fake {
        Fake {
            platform: Platform::Mac, running, config, presets, status: Status::default(),
            schedule: ScheduleInfo { enabled: false, rotating: true, entries: 0, fade_seconds: 8.0, transition: TransitionStyle::Dissolve, next: None, note: None },
            login: Login::Off, wallpaper: true, commit: None, saved: None, event: None, done: Vec::new(), refuse: None,
        }
    }

    impl App for Fake {
        fn settings(&mut self) -> (WallpaperConfig, Vec<UserPreset>) {
            (self.config.clone(), self.presets.clone())
        }
        fn status(&mut self) -> Status {
            self.status.clone()
        }
        fn schedule(&mut self) -> ScheduleInfo {
            self.schedule.clone()
        }
        fn login(&mut self) -> Login {
            self.login
        }
        fn commit(&mut self, c: Commit) -> Result {
            self.commit = Some(c);
            Ok(())
        }
        fn save_presets(&mut self, list: Vec<UserPreset>) -> Result {
            self.saved = Some(list);
            Ok(())
        }
        fn start_event(&mut self, id: u64) -> Result {
            if let Some(r) = &self.refuse {
                return Err(r.clone());
            }
            self.event = Some(id);
            Ok(())
        }
        fn set_wallpaper(&mut self, on: Option<bool>) -> bool {
            self.wallpaper = on.unwrap_or(!self.wallpaper);
            self.wallpaper
        }
        fn set_paused(&mut self, paused: bool) -> Result {
            self.done.push(format!("paused {paused}"));
            Ok(())
        }
        fn set_schedule(&mut self, enabled: bool) -> Result {
            self.done.push(format!("schedule {enabled}"));
            Ok(())
        }
        fn skip_schedule(&mut self) -> Result {
            self.done.push("skip".into());
            Ok(())
        }
        fn set_login(&mut self, on: bool) -> Result {
            if let Some(r) = &self.refuse {
                return Err(r.clone());
            }
            self.login = if on { Login::Pending } else { Login::Off };
            Ok(())
        }
        fn open_customize(&mut self, section: Option<&str>) -> Result {
            self.done.push(format!("customize {section:?}"));
            Ok(())
        }
        fn quit(&mut self) -> Result<bool> {
            self.done.push("quit".into());
            Ok(self.running)
        }
    }

    fn args(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    /// `deepfield NAME ARGS` in `dir`.
    fn run_in(app: &mut Fake, dir: &Path, name: &str, argv: &[&str]) -> Output {
        let ctx = Context { platform: app.platform, running: app.running, cwd: dir, home: dir };
        run(name, &args(argv), &ctx, app)
    }

    fn call(app: &mut Fake, name: &str, argv: &[&str]) -> Output {
        run_in(app, Path::new("/nonexistent"), name, argv)
    }

    #[test]
    fn changes_come_back_as_a_commit() {
        let mut app = fake(WallpaperConfig::default(), vec![], false);
        let o = call(&mut app, "set", &["bloom=0.5", "--fade", "2", "--style", "WARP"]);
        assert_eq!(o.code, 0, "{o:?}");
        assert_eq!(o.err, "Deep Field isn't running; saved for its next launch.\n");
        let commit = app.commit.take().unwrap();
        assert_eq!((commit.config.bloom, commit.fade, commit.style), (0.5, 2.0, TransitionStyle::Warp));
        let o = call(&mut app, "set", &["bloom=0.5", "--style", "nope"]);
        assert_eq!(o.code, 1);
        assert!(app.commit.is_none() && o.err.starts_with("deepfield: no transition style"));
        let mut app = fake(WallpaperConfig::default(), vec![], true);
        let o = call(&mut app, "scene", &["comet"]);
        assert_eq!((o.out.as_str(), o.err.as_str()), ("Comet\n", ""));
        assert_eq!(app.commit.unwrap().config.scene, SceneKind::Comet);
    }

    #[test]
    fn presets_are_edited_as_a_list() {
        let mine = UserPreset::new("Straße", WallpaperConfig::default());
        let mut app = fake(WallpaperConfig::default(), vec![mine.clone()], false);
        let o = call(&mut app, "preset", &["save", " STRASSE ", "--with-place"]);
        assert_eq!(o.out, "Saved \u{201C}STRASSE\u{201D}\n");
        let list = app.saved.take().unwrap();
        assert_eq!((list.len(), list[0].id.as_str(), list[0].includes_place), (1, mine.id.as_str(), true));
        call(&mut app, "preset", &["rename", "strasse", "Other"]);
        assert_eq!(app.saved.take().unwrap()[0].name, "Other");
        let o = call(&mut app, "preset", &["delete", "nosuch"]);
        assert!(o.code == 1 && app.saved.is_none());
        call(&mut app, "preset", &["delete", "STRASSE"]);
        assert!(app.saved.unwrap().is_empty());
    }

    /// A folder of its own under the system's temporary one, removed when dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let d = std::env::temp_dir().join(format!("deepfield-cli-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Scratch(d)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn import_keeps_the_files_read_before_one_that_fails() {
        let dir = Scratch::new("import");
        std::fs::write(dir.0.join("one.deepfield"), UserPreset::new("One", WallpaperConfig::default()).file_data(false)).unwrap();
        std::fs::write(dir.0.join("bad.deepfield"), "not json").unwrap();
        let mine = UserPreset::new("One", WallpaperConfig::default());
        let mut app = fake(WallpaperConfig::default(), vec![mine], false);
        let o = run_in(&mut app, &dir.0, "preset", &["import", "one.deepfield", "bad.deepfield", "one.deepfield"]);
        assert_eq!(o.code, 1);
        assert_eq!(o.out, "Imported \u{201C}One 2\u{201D}\n");
        assert!(o.err.contains("bad.deepfield isn't a Deep Field preset"), "{o:?}");
        let names: Vec<String> = app.saved.unwrap().into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["One", "One 2"]);
    }

    #[test]
    fn export_adds_the_extension_and_writes_the_file() {
        let dir = Scratch::new("export");
        let mine = UserPreset::new("Mine", WallpaperConfig::default());
        let mut app = fake(WallpaperConfig::default(), vec![mine], false);
        for (argv, file) in [(&["export", "Mine", "a"][..], "a.deepfield"), (&["export", "b.json"][..], "b.json"),
                             (&["export", "c."][..], "c..deepfield")] {
            let o = run_in(&mut app, &dir.0, "preset", argv);
            let path = dir.0.join(file);
            assert_eq!(o.out, format!("{}\n", path.display()), "{argv:?}");
            assert!(app.saved.is_none() && app.commit.is_none());
            assert!(read_file(&path).is_ok(), "{argv:?}");
        }
        let o = run_in(&mut app, &dir.0, "preset", &["export", "nodir/x"]);
        assert!(o.err.starts_with("deepfield: can't write ") && o.code == 1, "{o:?}");
    }

    #[test]
    fn status_as_text_and_json() {
        let mut app = fake(WallpaperConfig::default(), vec![UserPreset::new("Mine", WallpaperConfig::default())], true);
        app.status = Status { version: "1.2".into(), wallpaper: true, paused: Some(true), focus_filter: Some(true), login: None };
        // 2026-01-01T00:00:00Z
        let at = 788_918_400.0;
        app.schedule = ScheduleInfo {
            enabled: true, rotating: true, entries: 3, fade_seconds: 8.0, transition: TransitionStyle::Dissolve,
            next: Some(NextChange { at, time: "9:00 AM".into(), date_time: "1/1/26, 9:00 AM".into() }),
            note: None,
        };
        let o = call(&mut app, "status", &[]);
        assert_eq!(o.out, "Deep Field 1.2, running\nScene:      Black Hole (blackHole)\nPreset:     Mine\nDesktop:    shown, paused\n\
                           Schedule:   on (rotating, 3 entries), next change 9:00 AM\nFocus:      a Focus filter is choosing the wallpaper\n\
                           Lock screen still: off\n");
        let o = call(&mut app, "status", &["--json"]);
        let v: Value = serde_json::from_str(&o.out).unwrap();
        assert_eq!(v, json!({ "running": true, "version": "1.2", "scene": "blackHole", "sceneTitle": "Black Hole", "wallpaper": true,
                              "schedule": true, "lockScreenStill": false, "focusFilter": true, "preset": "Mine", "paused": true,
                              "nextScheduledChange": "2026-01-01T00:00:00Z" }));
        // Windows' line instead of the Focus filter's; a schedule that's off says nothing of its next change
        app.status = Status { login: Some(false), ..Status::default() };
        app.schedule.enabled = false;
        app.running = false;
        let o = call(&mut app, "status", &[]);
        assert!(o.out.starts_with("Deep Field , not running\n") && o.out.ends_with("Schedule:   off\nLock screen still: off\nStart at login: off\n"),
                "{o:?}");
    }

    #[test]
    fn reset_keys_scene_and_everything() {
        let mut changed = WallpaperConfig::default();
        changed.bloom = 0.9;
        changed.fps = 60;
        changed.home_latitude = 12.0;
        let mut app = fake(changed, vec![], true);
        call(&mut app, "reset", &["bloom"]);
        assert_eq!(app.commit.take().unwrap().config.bloom, WallpaperConfig::default().bloom);
        call(&mut app, "reset", &["--all", "--fade", "2"]);
        let all = app.commit.take().unwrap();
        // everything but the machine's own settings, Live Earth's place included
        assert_eq!((all.config.bloom, all.config.fps, all.config.home_latitude, all.fade),
                   (WallpaperConfig::default().bloom, 60, WallpaperConfig::default().home_latitude, 2.0));
        let o = call(&mut app, "reset", &["nosuch"]);
        assert!(o.code == 1 && app.commit.is_none());
        let o = call(&mut app, "reset", &["--scene", "nosuch"]);
        assert!(o.err.contains("no scene called"));
    }

    #[test]
    fn events_check_the_scene_and_the_app() {
        let mut app = fake(WallpaperConfig::default(), vec![], false);
        let o = call(&mut app, "event", &["supernova"]);
        assert!(o.err.contains("isn't running") && app.event.is_none());
        let o = call(&mut app, "events", &["--names"]);
        assert_eq!(o.out.lines().count(), NAMED.len());
        app.running = true;
        let o = call(&mut app, "event", &["Super Nova"]);
        assert_eq!((o.code, o.err.as_str()), (0, ""));
        assert!(app.event.take().is_some());
        // one from another scene starts with a note; the app's refusal (hidden by the sky) is the error
        let o = call(&mut app, "event", &["cometOutburst"]);
        assert!(o.err.starts_with("note: cometOutburst happens in Comet") && app.event.take().is_some(), "{o:?}");
        app.refuse = Some("the clouds hide it".into());
        let o = call(&mut app, "event", &["cometOutburst"]);
        assert_eq!((o.code, o.err.as_str()), (1, "deepfield: the clouds hide it\n"));
    }

    #[test]
    fn wallpaper_pause_and_quit() {
        let mut app = fake(WallpaperConfig::default(), vec![], false);
        let o = call(&mut app, "toggle", &[]);
        assert_eq!((o.out.as_str(), o.err.as_str()), ("Hidden from the desktop\n", "Deep Field isn't running; saved for its next launch.\n"));
        assert_eq!(call(&mut app, "on", &["extra"]).out, "Shown on the desktop\n");
        assert_eq!(call(&mut app, "off", &["--x"]).err, "deepfield: unknown option --x\n");
        assert!(app.wallpaper);
        let o = call(&mut app, "pause", &[]);
        assert_eq!(o.err, "deepfield: Deep Field isn't running, so there's nothing to pause. Start it with `deepfield launch`.\n");
        assert_eq!(call(&mut app, "quit", &[]).out, "Deep Field isn't running\n");
        app.running = true;
        let o = call(&mut app, "resume", &[]);
        assert_eq!((o.code, o.out.as_str(), o.err.as_str()), (0, "", ""));
        assert_eq!(call(&mut app, "quit", &[]).out, "");
        assert_eq!(app.done, ["quit", "paused false", "quit"]);
    }

    #[test]
    fn schedule_checks_then_changes() {
        let mut app = fake(WallpaperConfig::default(), vec![], false);
        assert_eq!(call(&mut app, "schedule", &[]).out, "Schedule off: rotating, 0 entries, dissolve over 8 s\n");
        assert_eq!(call(&mut app, "schedule", &["on"]).err, "deepfield: nothing is scheduled yet; set it up in Customize > Schedule\n");
        assert_eq!(call(&mut app, "schedule", &["bogus"]).err, "deepfield: usage: deepfield schedule [status|on|off|next]\n");
        app.schedule = ScheduleInfo {
            enabled: true, rotating: false, entries: 2, fade_seconds: 2.5, transition: TransitionStyle::DriftAway,
            next: Some(NextChange { at: 788_918_400.5, time: "9:00 AM".into(), date_time: "1/1/26, 9:00 AM".into() }),
            note: None,
        };
        let o = call(&mut app, "schedule", &["status"]);
        assert_eq!(o.out, "Schedule on: timed, 2 entries, drift away over 2.5 s\nNext change at 1/1/26, 9:00 AM\n");
        let v: Value = serde_json::from_str(&call(&mut app, "schedule", &["--json"]).out).unwrap();
        assert_eq!(v, json!({ "enabled": true, "mode": "timed", "entries": 2, "fadeSeconds": 2.5, "transition": "driftAway",
                              "next": "2026-01-01T00:00:00Z" }));
        let o = call(&mut app, "schedule", &["next"]);
        assert_eq!(o.err, "deepfield: skipping ahead needs a rotating schedule with more than one entry, turned on\n");
        app.schedule.rotating = true;
        let o = call(&mut app, "schedule", &["skip"]);
        assert_eq!((o.code, o.err.as_str()), (0, "Deep Field isn't running; saved for its next launch.\n"));
        call(&mut app, "schedule", &["off"]);
        assert_eq!(app.done, ["skip", "schedule false"]);
    }

    #[test]
    fn a_schedule_that_did_not_read_says_why_and_is_not_turned_on() {
        let mut app = fake(WallpaperConfig::default(), vec![], false);
        let note = "Your saved schedule didn't load; your next schedule change keeps a copy of it";
        app.schedule.note = Some(note.into());
        assert_eq!(call(&mut app, "schedule", &["on"]).err,
                   format!("deepfield: nothing to turn on: {note}; see Customize > Schedule\n"));
        assert!(app.done.is_empty(), "the schedule was changed: {:?}", app.done);
        assert_eq!(call(&mut app, "schedule", &[]).out, format!("Schedule off: rotating, 0 entries, dissolve over 8 s\n{note}\n"));
        let v: Value = serde_json::from_str(&call(&mut app, "schedule", &["--json"]).out).unwrap();
        assert_eq!(v["note"], note);
    }

    #[test]
    fn login_in_each_apps_words() {
        let mut app = fake(WallpaperConfig::default(), vec![], false);
        assert_eq!(call(&mut app, "login", &[]).out, "Doesn't launch at login\n");
        assert_eq!(call(&mut app, "login", &["on"]).out, "Waiting for approval in System Settings > General > Login Items\n");
        app.login = Login::On;
        assert_eq!(call(&mut app, "login", &["status"]).out, "Launches at login\n");
        app.platform = Platform::Windows;
        assert_eq!(call(&mut app, "login", &[]).out, "Starts at login\n");
        assert_eq!(call(&mut app, "login", &["off"]).out, "Doesn't start at login\n");
        assert_eq!(call(&mut app, "login", &["maybe"]).err, "deepfield: usage: deepfield login [status|on|off]\n");
        app.refuse = Some("not allowed".into());
        assert_eq!(call(&mut app, "login", &["on"]).err, "deepfield: not allowed\n");
    }

    #[test]
    fn customize_needs_the_mac_app_running() {
        let mut app = fake(WallpaperConfig::default(), vec![], false);
        let o = call(&mut app, "customize", &[]);
        assert_eq!(o.err, "deepfield: Deep Field isn't running, so there's nothing to open. Start it with `deepfield launch`.\n");
        app.platform = Platform::Windows;
        call(&mut app, "customize", &["--section", "SKY"]);
        let o = call(&mut app, "customize", &["--section", "nope"]);
        assert_eq!(o.err, "deepfield: no section \u{201C}nope\u{201D} (choose from scene, sky, image, system, phone, schedule)\n");
        app.platform = Platform::Mac;
        app.running = true;
        call(&mut app, "customize", &[]);
        assert_eq!(app.done, ["customize Some(\"sky\")", "customize None"]);
    }

    #[test]
    fn verbs_that_dont_need_the_settings_leave_them_unread() {
        struct Untouchable;
        impl App for Untouchable {
            fn settings(&mut self) -> (WallpaperConfig, Vec<UserPreset>) {
                panic!("read the settings")
            }
            fn status(&mut self) -> Status {
                unreachable!()
            }
            fn schedule(&mut self) -> ScheduleInfo {
                unreachable!()
            }
            fn login(&mut self) -> Login {
                Login::Off
            }
            fn commit(&mut self, _: Commit) -> Result {
                unreachable!()
            }
            fn save_presets(&mut self, _: Vec<UserPreset>) -> Result {
                unreachable!()
            }
            fn start_event(&mut self, _: u64) -> Result {
                unreachable!()
            }
            fn set_wallpaper(&mut self, _: Option<bool>) -> bool {
                true
            }
            fn set_paused(&mut self, _: bool) -> Result {
                Ok(())
            }
            fn set_schedule(&mut self, _: bool) -> Result {
                Ok(())
            }
            fn skip_schedule(&mut self) -> Result {
                Ok(())
            }
            fn set_login(&mut self, _: bool) -> Result {
                Ok(())
            }
            fn open_customize(&mut self, _: Option<&str>) -> Result {
                Ok(())
            }
            fn quit(&mut self) -> Result<bool> {
                Ok(true)
            }
        }
        let dir = Path::new("/nonexistent");
        let ctx = Context { platform: Platform::Windows, running: true, cwd: dir, home: dir };
        for name in ["on", "toggle", "pause", "login", "customize", "quit"] {
            assert_eq!(run(name, &[], &ctx, &mut Untouchable).code, 0, "{name}");
        }
    }

    #[test]
    fn the_verbs_are_the_service_commands() {
        // the commands the Mac sends to the running app, which come here, but `launch`
        let mut service: Vec<&str> =
            super::super::commands::commands(Platform::Mac).into_iter().filter(|c| c.service && c.name != "launch").map(|c| c.name).collect();
        let mut verbs = VERBS.to_vec();
        service.sort();
        verbs.sort();
        assert_eq!(service, verbs);
    }

    #[test]
    fn iso_dates() {
        // 2001-01-01T00:00:00Z is the schedule's zero
        assert_eq!(iso8601(0.0), "2001-01-01T00:00:00Z");
        assert_eq!(iso8601(86_400.0 * 366.0 + 3723.0), "2002-01-02T01:02:03Z");
        // as the Mac printed them: 0.999 s still in the first second, 59.9996 s rounded into the next
        assert_eq!([iso8601(0.999), iso8601(59.9996), iso8601(-0.3)],
                   ["2001-01-01T00:00:00Z", "2001-01-01T00:01:00Z", "2000-12-31T23:59:59Z"]);
    }
}
