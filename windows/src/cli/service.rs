//! The commands that read or change the wallpaper (CLI/CLIService.swift). The Mac runs these in
//! the app when it's running; here they run in the command's own process against the settings
//! files, which the wallpaper and the Customize window watch, and go to the running wallpaper
//! through `control` only for what it alone can do. A change is sent to it whole, so it shows at
//! once (with a transition when asked) and the wallpaper is the one that saves it.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use super::keys::{self, Assignment};
use super::ParsedArgs;
use crate::app_state::AppState;
use crate::config::{SceneKind, WallpaperConfig};
use crate::config_store::ConfigStore;
use crate::control::{self, Request};
use crate::events::NAMED;
use crate::presets::{PresetStore, UserPreset, FILE_EXTENSION};
use crate::schedule::{self, Mode, ScheduleStore, SystemCalendar};
use crate::transition::TransitionStyle;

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
        "launch" => launch(args),
        "quit" => s.quit(args),
        _ => Err(format!("unknown command {name}")),
    }
}

const CHANGE_VALUES: [&str; 3] = ["--fade", "--style", "--preset"];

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

    // MARK: applying changes

    /// Shows `new`: over `--fade` seconds in the running wallpaper, or saved for its next launch.
    fn commit(&self, new: WallpaperConfig, a: &ParsedArgs) -> Result {
        let fade = a.double("--fade")?.unwrap_or(0.0).max(0.0);
        let style = match a.value("--style") {
            None => TransitionStyle::Dissolve,
            Some(s) => TransitionStyle::from_raw(s).ok_or_else(|| {
                let all: Vec<&str> = TransitionStyle::ALL.iter().map(|t| t.raw()).collect();
                format!("no transition style \u{201C}{s}\u{201D} (choose from {})", all.join(", "))
            })?,
        };
        if self.running {
            let req = Request::Apply { config: Box::new(new.clone()), fade, style: style.raw().to_string() };
            if let Some(reply) = control::send(&req) {
                return reply.map(|_| ());
            }
            // it quit in between: save instead
        }
        let mut store = ConfigStore::load();
        store.config = new;
        store.save();
        warn("Deep Field isn't running; saved for its next launch.");
        Ok(())
    }

    fn apply_changes(&self, assignments: &[String], preset: Option<&str>, base: WallpaperConfig) -> Result<WallpaperConfig> {
        let mut c = base;
        if let Some(p) = preset {
            keys::apply_preset(p, &mut c, &self.cwd)?;
        }
        let (new, warnings) = keys::apply(&keys::assignments(assignments)?, &c, true)?;
        for w in warnings {
            warn(&format!("note: {w}"));
        }
        Ok(new)
    }

    // MARK: status

    fn status(&self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &[], &["--json"])?;
        let c = self.config();
        let live = if self.running { control::send(&Request::Status).and_then(|r| r.ok()) } else { None };
        let paused = live.as_ref().and_then(|v| v.get("paused")).and_then(Value::as_bool);
        let on_desktop = AppState::load().wallpaper_enabled;
        let sched = ScheduleStore::load().schedule;
        let next = if sched.enabled { sched.slot(schedule::now(), &SystemCalendar).and_then(|s| s.next) } else { None };
        let preset = PresetStore::load().current(&c).map(|p| p.name.clone());
        let login = crate::login::login_item().is_some();
        if a.has("--json") {
            let mut info = Map::new();
            info.insert("running".into(), json!(self.running));
            info.insert("version".into(), json!(super::version()));
            info.insert("scene".into(), json!(c.scene.raw()));
            info.insert("sceneTitle".into(), json!(c.scene.title()));
            info.insert("wallpaper".into(), json!(on_desktop));
            info.insert("schedule".into(), json!(sched.enabled));
            info.insert("lockScreenStill".into(), json!(c.lock_screen_still));
            info.insert("login".into(), json!(login));
            if let Some(p) = &preset {
                info.insert("preset".into(), json!(p));
            }
            if let Some(p) = paused {
                info.insert("paused".into(), json!(p));
            }
            if let Some(n) = next {
                info.insert("nextScheduledChange".into(), json!(iso8601(n)));
            }
            println!("{}", keys::json(&Value::Object(info), true));
            return Ok(());
        }
        println!("Deep Field {}, {}", super::version(), if self.running { "running" } else { "not running" });
        println!("Scene:      {} ({})", c.scene.title(), c.scene.raw());
        if let Some(p) = preset {
            println!("Preset:     {p}");
        }
        let mut desktop = if on_desktop { "shown" } else { "hidden" }.to_string();
        if paused == Some(true) {
            desktop += ", paused";
        }
        println!("Desktop:    {desktop}");
        let mut line = if sched.enabled {
            format!("on ({}, {} entries)", if sched.mode == Mode::Rotate { "rotating" } else { "timed" }, sched.entries.len())
        } else {
            "off".into()
        };
        if let Some(n) = next {
            line += &format!(", next change {}", schedule::local_time_string(n));
        }
        println!("Schedule:   {line}");
        println!("Lock screen still: {}", if c.lock_screen_still { "on" } else { "off" });
        println!("Start at login: {}", if login { "on" } else { "off" });
        Ok(())
    }

    // MARK: settings

    fn get(&self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &[], &["--json", "--raw"])?;
        let c = self.config();
        let dict = keys::object(&c);
        if a.has("--raw") {
            // everything, per-scene image settings included
            println!("{}", keys::json(&Value::Object(dict), false));
            return Ok(());
        }
        if a.positional.is_empty() {
            let mut shown = dict;
            for k in keys::INTERNAL_KEYS {
                shown.remove(k);
            }
            println!("{}", keys::json(&Value::Object(shown), true));
            return Ok(());
        }
        let paths = keys::all_paths(&c);
        let mut values = Vec::new();
        for key in &a.positional {
            let v = keys::value_at(&keys::split(key), &dict).ok_or_else(|| {
                format!("unknown setting \u{201C}{key}\u{201D}{}", keys::did_you_mean(&keys::suggestions(key, &paths)))
            })?;
            values.push((key.clone(), v.clone()));
        }
        if a.has("--json") {
            let v = if values.len() == 1 { values[0].1.clone() } else { Value::Object(values.into_iter().collect()) };
            println!("{}", keys::json(&v, true));
        } else if values.len() == 1 {
            println!("{}", keys::display(&values[0].1));
        } else {
            for (k, v) in values {
                println!("{k} = {}", keys::display(&v));
            }
        }
        Ok(())
    }

    fn set(&self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &CHANGE_VALUES, &[])?;
        if a.positional.is_empty() && a.value("--preset").is_none() {
            return Err("usage: deepfield set KEY=VALUE...".into());
        }
        let new = self.apply_changes(&a.positional, a.value("--preset"), self.config())?;
        self.commit(new, &a)
    }

    fn scene(&self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &CHANGE_VALUES, &[])?;
        let mut c = self.config();
        let Some(name) = a.positional.first() else {
            println!("{}", c.scene.raw());
            return Ok(());
        };
        c.set_scene(keys::scene_named(name, true, Some(c.scene))?);
        let new = self.apply_changes(&a.positional[1..], a.value("--preset"), c)?;
        let title = new.scene.title();
        self.commit(new, &a)?;
        println!("{title}");
        Ok(())
    }

    fn reset(&self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &["--fade", "--style", "--scene"], &["--all"])?;
        let c = self.config();
        let new = if a.has("--all") {
            let mut defaults = UserPreset::new("", WallpaperConfig::default());
            defaults.includes_place = true;
            defaults.applied(&c)
        } else if !a.positional.is_empty() {
            let defaults = keys::object(&WallpaperConfig::default());
            let list = a.positional.iter().map(|key| {
                keys::value_at(&keys::split(key), &defaults).map(|v| keys::assignment_of(key, v))
                    .ok_or(format!("unknown setting \u{201C}{key}\u{201D}"))
            }).collect::<Result<Vec<Assignment>>>()?;
            keys::apply(&list, &c, true)?.0
        } else {
            let kind = match a.value("--scene") {
                Some(s) => keys::scene_named(s, true, None)?,
                None => c.scene,
            };
            crate::customization::resetting_scene(&c, kind)
        };
        self.commit(new, &a)
    }

    fn keys(&self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &["--scene"], &["--all", "--names", "--json"])?;
        let mut c = self.config();
        let list: Vec<String> = if a.has("--all") {
            keys::all_paths(&c)
        } else {
            // switched to, for the tilt and image settings that scene has
            if let Some(name) = a.value("--scene") {
                c.set_scene(keys::scene_named(name, false, None)?);
            }
            keys::scene_keys(c.scene).into_iter().chain(keys::IMAGE_KEYS.iter().map(|k| k.to_string())).collect()
        };
        if a.has("--names") {
            for k in list {
                println!("{k}");
            }
            return Ok(());
        }
        let dict = keys::object(&c);
        let rows: Vec<(String, String, String)> = list.into_iter().filter_map(|key| {
            let v = keys::value_at(&keys::split(&key), &dict)?;
            let kind = if let Some(choices) = keys::choices(&key) {
                choices.join("|")
            } else if keys::is_color(v) {
                "color".into()
            } else {
                match v {
                    Value::Bool(_) => "bool",
                    Value::Number(_) => "number",
                    Value::String(_) => "text",
                    _ => "json",
                }.into()
            };
            Some((key, keys::display(v), kind))
        }).collect();
        if a.has("--json") {
            let out: Vec<Value> = rows.iter().map(|(k, v, t)| json!({ "key": k, "value": v, "type": t })).collect();
            println!("{}", keys::json(&Value::Array(out), true));
            return Ok(());
        }
        let w0 = rows.iter().map(|r| r.0.len()).max().unwrap_or(0);
        let w1 = rows.iter().map(|r| r.1.chars().count()).max().unwrap_or(0).min(28);
        for (k, v, t) in rows {
            let pad = w1.max(v.chars().count()) + 2;
            println!("{k:<w0$}{v:<pad$}{t}", w0 = w0 + 2);
        }
        Ok(())
    }

    // MARK: lists

    fn scenes(&self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &[], &["--names", "--json"])?;
        let listed = SceneKind::listed();
        if a.has("--names") {
            for k in listed {
                println!("{}", k.raw());
            }
            return Ok(());
        }
        let current = self.config().scene;
        if a.has("--json") {
            let out: Vec<Value> = listed.iter().map(|k| json!({ "id": k.raw(), "title": k.title(), "current": *k == current })).collect();
            println!("{}", keys::json(&Value::Array(out), true));
            return Ok(());
        }
        let w = listed.iter().map(|k| k.raw().len()).max().unwrap_or(0);
        for k in listed {
            println!("{} {:<w$}{}", if k == current { "*" } else { " " }, k.raw(), k.title(), w = w + 2);
        }
        Ok(())
    }

    fn presets(&self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &["--scene"], &["--names", "--json"])?;
        let c = self.config();
        let kind = match a.value("--scene") {
            Some(s) => keys::scene_named(s, true, None)?,
            None => c.scene,
        };
        let store = PresetStore::load();
        let user: Vec<String> = store.presets.iter().map(|p| p.name.clone()).collect();
        let palettes: Vec<&str> = crate::palette::PaletteConfig::presets().into_iter().map(|(n, _)| n).collect();
        let colors: Vec<String> = crate::color_presets::color_presets(kind).into_iter().map(|p| p.name.to_string()).collect();
        if a.has("--names") {
            for n in user.iter().chain(&colors).map(String::as_str).chain(palettes.iter().copied()) {
                println!("{n}");
            }
            return Ok(());
        }
        let current = store.current(&c).map(|p| p.name.clone());
        if a.has("--json") {
            let out = json!({ "saved": user, "scene": colors, "palette": palettes, "current": current });
            println!("{}", keys::json(&out, true));
            return Ok(());
        }
        println!("Saved presets:");
        if user.is_empty() {
            println!("  (none yet: `deepfield preset save NAME`)");
        }
        for n in &user {
            println!("{}{n}", if Some(n) == current.as_ref() { "* " } else { "  " });
        }
        if !colors.is_empty() {
            println!("{} colors:", kind.title());
            for n in &colors {
                println!("  {n}");
            }
        }
        println!("Palettes (disk, wormhole and star colors):");
        for n in palettes {
            println!("  {n}");
        }
        Ok(())
    }

    fn preset(&self, args: &[String]) -> Result {
        let usage = "usage: deepfield preset apply|save|delete|rename|export|import ...";
        let (sub, rest) = args.split_first().ok_or(usage)?;
        let a = ParsedArgs::new(rest, &["--fade", "--style", "--name"], &["--with-place"])?;
        let p = &a.positional;
        let mut store = PresetStore::load();
        let find = |store: &PresetStore, name: &str| -> Result<UserPreset> {
            store.named(name).cloned().ok_or(format!("no saved preset called \u{201C}{name}\u{201D}"))
        };
        match sub.as_str() {
            "apply" => {
                let name = p.first().ok_or("usage: deepfield preset apply NAME|FILE [KEY=VALUE...]")?;
                let new = self.apply_changes(&p[1..], Some(name), self.config())?;
                self.commit(new, &a)
            }
            "save" => {
                let name = p.first().ok_or("usage: deepfield preset save NAME")?;
                let saved = store.save_current(name, &self.config(), a.has("--with-place").then_some(true));
                println!("Saved \u{201C}{}\u{201D}", saved.name);
                Ok(())
            }
            "delete" => {
                let name = p.first().ok_or("usage: deepfield preset delete NAME")?;
                let found = find(&store, name)?;
                store.delete(&found.id);
                Ok(())
            }
            "rename" => {
                let [old, new] = &p[..] else { return Err("usage: deepfield preset rename OLD NEW".into()) };
                let found = find(&store, old)?;
                if store.rename(&found.id, new) {
                    Ok(())
                } else {
                    Err(format!("can't rename to \u{201C}{new}\u{201D}: the name is empty or another preset has it"))
                }
            }
            "export" => {
                // export [NAME] FILE: a saved preset, or the current settings
                let path = p.last().ok_or("usage: deepfield preset export [NAME] FILE.deepfield")?;
                let preset = if p.len() >= 2 {
                    find(&store, &p[0])?
                } else {
                    let c = self.config();
                    let name = a.value("--name").map(String::from)
                        .or_else(|| store.current(&c).map(|p| p.name.clone()))
                        .unwrap_or_else(|| c.scene.title().to_string());
                    UserPreset::new(&name, c)
                };
                let mut out = keys::resolve(path, &self.cwd);
                if out.extension().is_none() {
                    out.set_extension(FILE_EXTENSION);
                }
                write_atomic(&out, &preset.file_data(a.has("--with-place")))?;
                println!("{}", out.display());
                Ok(())
            }
            "import" => {
                if p.is_empty() {
                    return Err("usage: deepfield preset import FILE...".into());
                }
                for path in p {
                    let added = store.import_file(&keys::resolve(path, &self.cwd))?;
                    println!("Imported \u{201C}{}\u{201D}", added.name);
                }
                Ok(())
            }
            other => Err(format!("unknown preset command {other} (apply, save, delete, rename, export, import)")),
        }
    }

    // MARK: events

    fn events(&self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &[], &["--names", "--json", "--all"])?;
        let every = a.has("--all") || a.has("--names");
        let current = if every { SceneKind::BlackHole } else { self.config().scene };
        let list: Vec<_> = NAMED.iter()
            .filter(|e| every || e.2 == Some(current) || (e.2.is_none() && !current.draws_real_sky()))
            .collect();
        if a.has("--names") {
            for e in list {
                println!("{}", e.0);
            }
            return Ok(());
        }
        if a.has("--json") {
            let out: Vec<Value> = list.iter()
                .map(|e| json!({ "name": e.0, "id": e.1.id, "scene": e.2.map(|s| s.raw()).unwrap_or("sky") }))
                .collect();
            println!("{}", keys::json(&Value::Array(out), true));
            return Ok(());
        }
        let w = list.iter().map(|e| e.0.len()).max().unwrap_or(0);
        for e in &list {
            println!("{:<w$}{:<4}{}", e.0, e.1.id, e.2.map(|s| s.title()).unwrap_or("sky (shared)"), w = w + 2);
        }
        if !a.has("--all") {
            println!("{}", if list.is_empty() {
                format!("(none in {}; --all lists every scene's)", current.title())
            } else {
                "(this scene's and the sky's; --all lists every scene's)".to_string()
            });
        }
        Ok(())
    }

    fn event(&self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &[], &[])?;
        let name = a.positional.first().ok_or("usage: deepfield event NAME|ID (`deepfield events` lists them)")?;
        let norm = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
        let e = NAMED.iter().find(|e| norm(e.0) == norm(name) || e.1.id.to_string() == *name)
            .ok_or(format!("no event called \u{201C}{name}\u{201D}; `deepfield events --all` lists them"))?;
        self.require_running("show")?;
        let c = self.config();
        if let Some(reason) = crate::events::real_sky_reason(e.0, e.2, c.scene) {
            return Err(reason);
        }
        // at the moment the wallpaper is showing, as Show Me checks it
        let at = crate::demo::wallpaper_elapsed().unwrap_or(300.0);
        if let Some(reason) = crate::sky_cover::hidden_reason(e.1, &c, &crate::wallpaper::monitor_aspects(), at) {
            return Err(reason);
        }
        if let Some(s) = e.2.filter(|s| *s != c.scene) {
            warn(&format!("note: {} happens in {}; switch with `deepfield scene {}` to see it", e.0, s.title(), s.raw()));
        }
        crate::demo::request(e.1.id);
        Ok(())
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
                return Ok(());
            }
            println!("Deep Field isn't running");
            return Ok(());
        }
        control::send(&Request::Quit).unwrap_or(Ok(Value::Null)).map(|_| ())
    }
}

/// Starts the wallpaper (it puts the tray icon up), and waits until it answers, so a command
/// right after this one reaches it.
fn launch(args: &[String]) -> Result {
    let a = ParsedArgs::new(args, &[], &["--customize"])?;
    if control::is_running() {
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

fn write_atomic(path: &Path, text: &str) -> Result {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("can't write {}: {e}", path.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("can't write {}: {e}", path.display()))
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
