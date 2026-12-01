//! The commands that read or change the settings, the presets and the event list: `status`,
//! `get`, `set`, `scene`, `reset`, `keys`, `scenes`, `presets`, `preset` and `events`, and the
//! checks of `event`. They work on a `Context` the app fills (the settings showing, the saved
//! presets, whether it's running) and hand back what to do as `Effects`: the config to show, the
//! new preset list, the event to start. The app carries those out its own way (the Mac in the app
//! or on the saved settings, Windows through its pipe or the settings files), which keeps the
//! running app and the platform's storage out of here.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use super::{resolve, Output, ParsedArgs, Platform};
use crate::config::{SceneKind, WallpaperConfig};
use crate::events::NAMED;
use crate::keys;
use crate::presets::{named, new_id, read_file, same_name, UserPreset, FILE_EXTENSION};
use crate::transition::TransitionStyle;

/// The verbs `run` takes; the rest (on, off, pause, schedule, login, customize, quit) are each
/// app's own.
pub const VERBS: [&str; 11] = ["status", "get", "set", "scene", "reset", "keys", "scenes", "presets", "preset", "events", "event"];

pub fn handles(name: &str) -> bool {
    VERBS.contains(&name)
}

/// What the app knows about itself, for `status`.
#[derive(Clone, Debug, Default)]
pub struct Status {
    pub version: String,
    /// whether the scene is on the desktop
    pub wallpaper: bool,
    /// whether the animation is paused, when the running app said
    pub paused: Option<bool>,
    pub schedule_enabled: bool,
    pub schedule_rotating: bool,
    pub schedule_entries: usize,
    /// the next scheduled change, as ISO 8601 in UTC and as local time for people
    pub next_change: Option<(String, String)>,
    /// Mac: whether a Focus filter is choosing the wallpaper
    pub focus_filter: Option<bool>,
    /// Windows: whether it starts at login
    pub login: Option<bool>,
}

pub struct Context<'a> {
    pub platform: Platform,
    /// whether the app is running, so a change shows at once
    pub running: bool,
    /// the settings showing (or saved, when it isn't running)
    pub config: WallpaperConfig,
    pub presets: Vec<UserPreset>,
    pub cwd: &'a Path,
    pub home: &'a Path,
    /// filled for `status` only
    pub status: Option<Status>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Commit {
    pub config: WallpaperConfig,
    /// seconds to transition over, 0 to cut
    pub fade: f64,
    pub style: TransitionStyle,
}

/// An event to start now, once the app has checked it can be seen.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub id: u64,
    /// printed if it starts
    pub note: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Effects {
    pub commit: Option<Commit>,
    pub presets: Option<Vec<UserPreset>>,
    pub event: Option<Event>,
}

type Result<T = ()> = std::result::Result<T, String>;

struct Service<'a> {
    ctx: &'a Context<'a>,
    o: Output,
    effects: Effects,
}

/// Runs one of `VERBS`. Its output, and what the app should then do.
pub fn run(name: &str, args: &[String], ctx: &Context) -> (Output, Effects) {
    let mut s = Service { ctx, o: Output::default(), effects: Effects::default() };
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
        _ => Err(format!("unknown command {name}")),
    };
    // a failed import keeps the files read before it, as the Mac always has; nothing else is set
    // before a verb succeeds
    if let Err(e) = r {
        s.o.fail(&e);
    }
    (s.o, s.effects)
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
        self.effects.commit = Some(Commit { config: new, fade, style });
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
            keys::apply_preset(p, &self.path(p), &self.ctx.presets, &mut c)?;
        }
        let (new, warnings) = keys::apply(&keys::assignments(assignments)?, &c, true)?;
        for w in warnings {
            self.o.warn(&format!("note: {w}"));
        }
        Ok(new)
    }

    fn current_preset(&self) -> Option<&UserPreset> {
        self.ctx.presets.iter().find(|p| p.matches(&self.ctx.config))
    }

    // MARK: status

    fn status(&mut self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &[], &["--json"])?;
        let st = self.ctx.status.clone().unwrap_or_default();
        let c = &self.ctx.config;
        let running = self.ctx.running;
        let preset = self.current_preset().map(|p| p.name.clone());
        if a.has("--json") {
            let mut info = Map::new();
            info.insert("running".into(), json!(running));
            info.insert("version".into(), json!(st.version));
            info.insert("scene".into(), json!(c.scene.raw()));
            info.insert("sceneTitle".into(), json!(c.scene.title()));
            info.insert("wallpaper".into(), json!(st.wallpaper));
            info.insert("schedule".into(), json!(st.schedule_enabled));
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
            if let Some((iso, _)) = &st.next_change {
                info.insert("nextScheduledChange".into(), json!(iso));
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
        let mut sched = if st.schedule_enabled {
            format!("on ({}, {} entries)", if st.schedule_rotating { "rotating" } else { "timed" }, st.schedule_entries)
        } else {
            "off".into()
        };
        if let Some((_, local)) = &st.next_change {
            sched += &format!(", next change {local}");
        }
        lines.push(format!("Schedule:   {sched}"));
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
        let c = &self.ctx.config;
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
        let new = self.apply_changes(&a.positional, a.value("--preset"), self.ctx.config.clone())?;
        self.commit(new, &a)
    }

    fn scene(&mut self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &CHANGE_VALUES, &[])?;
        let mut c = self.ctx.config.clone();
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
        let c = &self.ctx.config;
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
        let mut c = self.ctx.config.clone();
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
        let current = self.ctx.config.scene;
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
            None => self.ctx.config.scene,
        };
        let user: Vec<String> = self.ctx.presets.iter().map(|p| p.name.clone()).collect();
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
        let mut list = self.ctx.presets.clone();
        let find = |list: &[UserPreset], name: &str| -> Result<UserPreset> {
            named(list, name).cloned().ok_or(format!("no saved preset called \u{201C}{name}\u{201D}"))
        };
        match sub.as_str() {
            "apply" => {
                let name = p.first().ok_or("usage: deepfield preset apply NAME|FILE [KEY=VALUE...]")?;
                let new = self.apply_changes(&p[1..], Some(name), self.ctx.config.clone())?;
                return self.commit(new, &a);
            }
            "save" => {
                let name = p.first().ok_or("usage: deepfield preset save NAME")?;
                let saved = save_current(&mut list, name, &self.ctx.config, a.has("--with-place").then_some(true));
                self.print(&format!("Saved \u{201C}{}\u{201D}", saved.name));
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
                    let c = &self.ctx.config;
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
                for path in p {
                    // each one added as it's read, so an error leaves the ones before it
                    let r = import(&mut list, &self.path(path));
                    self.effects.presets = Some(list.clone());
                    let added = r?;
                    self.print(&format!("Imported \u{201C}{}\u{201D}", added.name));
                }
                return Ok(());
            }
            other => return Err(format!("unknown preset command {other} (apply, save, delete, rename, export, import)")),
        }
        self.effects.presets = Some(list);
        Ok(())
    }

    // MARK: events

    fn events(&mut self, args: &[String]) -> Result {
        let a = ParsedArgs::new(args, &[], &["--names", "--json", "--all"])?;
        let every = a.has("--all") || a.has("--names");
        let current = self.ctx.config.scene;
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
        if !self.ctx.running {
            return Err("Deep Field isn't running, so there's nothing to show. Start it with `deepfield launch`.".into());
        }
        let scene = self.ctx.config.scene;
        if let Some(reason) = crate::events::real_sky_reason(e.0, e.2, scene) {
            return Err(reason);
        }
        let note = e.2.filter(|s| *s != scene)
            .map(|s| format!("note: {} happens in {}; switch with `deepfield scene {}` to see it", e.0, s.title(), s.raw()));
        self.effects.event = Some(Event { id: e.1.id, note });
        Ok(())
    }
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

    fn ctx<'a>(config: WallpaperConfig, presets: Vec<UserPreset>, running: bool, dir: &'a Path) -> Context<'a> {
        Context { platform: Platform::Mac, running, config, presets, cwd: dir, home: dir, status: None }
    }

    fn args(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn changes_come_back_as_a_commit() {
        let dir = Path::new("/nonexistent");
        let c = ctx(WallpaperConfig::default(), vec![], false, dir);
        let (o, e) = run("set", &args(&["bloom=0.5", "--fade", "2", "--style", "WARP"]), &c);
        assert_eq!(o.code, 0, "{o:?}");
        assert_eq!(o.err, "Deep Field isn't running; saved for its next launch.\n");
        let commit = e.commit.unwrap();
        assert_eq!((commit.config.bloom, commit.fade, commit.style), (0.5, 2.0, TransitionStyle::Warp));
        let (o, e) = run("set", &args(&["bloom=0.5", "--style", "nope"]), &c);
        assert_eq!(o.code, 1);
        assert!(e.commit.is_none() && o.err.starts_with("deepfield: no transition style"));
        let (o, e) = run("scene", &args(&["comet"]), &ctx(WallpaperConfig::default(), vec![], true, dir));
        assert_eq!((o.out.as_str(), o.err.as_str()), ("Comet\n", ""));
        assert_eq!(e.commit.unwrap().config.scene, SceneKind::Comet);
    }

    #[test]
    fn presets_are_edited_as_a_list() {
        let dir = Path::new("/nonexistent");
        let mine = UserPreset::new("Straße", WallpaperConfig::default());
        let c = ctx(WallpaperConfig::default(), vec![mine.clone()], false, dir);
        let (o, e) = run("preset", &args(&["save", " STRASSE ", "--with-place"]), &c);
        assert_eq!(o.out, "Saved \u{201C}STRASSE\u{201D}\n");
        let list = e.presets.unwrap();
        assert_eq!((list.len(), list[0].id.as_str(), list[0].includes_place), (1, mine.id.as_str(), true));
        let (_, e) = run("preset", &args(&["rename", "strasse", "Other"]), &c);
        assert_eq!(e.presets.unwrap()[0].name, "Other");
        let (o, e) = run("preset", &args(&["delete", "nosuch"]), &c);
        assert!(o.code == 1 && e.presets.is_none());
        let (_, e) = run("preset", &args(&["delete", "STRASSE"]), &c);
        assert!(e.presets.unwrap().is_empty());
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
        let c = ctx(WallpaperConfig::default(), vec![mine], false, &dir.0);
        let (o, e) = run("preset", &args(&["import", "one.deepfield", "bad.deepfield", "one.deepfield"]), &c);
        assert_eq!(o.code, 1);
        assert_eq!(o.out, "Imported \u{201C}One 2\u{201D}\n");
        assert!(o.err.contains("bad.deepfield isn't a Deep Field preset"), "{o:?}");
        let names: Vec<String> = e.presets.unwrap().into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["One", "One 2"]);
    }

    #[test]
    fn export_adds_the_extension_and_writes_the_file() {
        let dir = Scratch::new("export");
        let mine = UserPreset::new("Mine", WallpaperConfig::default());
        let c = ctx(WallpaperConfig::default(), vec![mine], false, &dir.0);
        for (argv, file) in [(&["export", "Mine", "a"][..], "a.deepfield"), (&["export", "b.json"][..], "b.json"),
                             (&["export", "c."][..], "c..deepfield")] {
            let (o, e) = run("preset", &args(argv), &c);
            let path = dir.0.join(file);
            assert_eq!(o.out, format!("{}\n", path.display()), "{argv:?}");
            assert!(e.presets.is_none() && e.commit.is_none());
            assert!(read_file(&path).is_ok(), "{argv:?}");
        }
        let (o, _) = run("preset", &args(&["export", "nodir/x"]), &c);
        assert!(o.err.starts_with("deepfield: can't write ") && o.code == 1, "{o:?}");
    }

    #[test]
    fn status_as_text_and_json() {
        let dir = Path::new("/nonexistent");
        let mut c = ctx(WallpaperConfig::default(), vec![UserPreset::new("Mine", WallpaperConfig::default())], true, dir);
        c.status = Some(Status {
            version: "1.2".into(), wallpaper: true, paused: Some(true), schedule_enabled: true, schedule_rotating: true,
            schedule_entries: 3, next_change: Some(("2026-01-01T00:00:00Z".into(), "9:00 AM".into())), focus_filter: Some(true),
            login: None,
        });
        let (o, _) = run("status", &[], &c);
        assert_eq!(o.out, "Deep Field 1.2, running\nScene:      Black Hole (blackHole)\nPreset:     Mine\nDesktop:    shown, paused\n\
                           Schedule:   on (rotating, 3 entries), next change 9:00 AM\nFocus:      a Focus filter is choosing the wallpaper\n\
                           Lock screen still: off\n");
        let (o, _) = run("status", &args(&["--json"]), &c);
        let v: Value = serde_json::from_str(&o.out).unwrap();
        assert_eq!(v, json!({ "running": true, "version": "1.2", "scene": "blackHole", "sceneTitle": "Black Hole", "wallpaper": true,
                              "schedule": true, "lockScreenStill": false, "focusFilter": true, "preset": "Mine", "paused": true,
                              "nextScheduledChange": "2026-01-01T00:00:00Z" }));
        // Windows' line instead of the Focus filter's
        c.status = Some(Status { login: Some(false), ..Status::default() });
        c.running = false;
        let (o, _) = run("status", &[], &c);
        assert!(o.out.starts_with("Deep Field , not running\n") && o.out.ends_with("Lock screen still: off\nStart at login: off\n"), "{o:?}");
    }

    #[test]
    fn reset_keys_scene_and_everything() {
        let dir = Path::new("/nonexistent");
        let mut changed = WallpaperConfig::default();
        changed.bloom = 0.9;
        changed.fps = 60;
        changed.home_latitude = 12.0;
        let c = ctx(changed.clone(), vec![], true, dir);
        let (_, e) = run("reset", &args(&["bloom"]), &c);
        assert_eq!(e.commit.unwrap().config.bloom, WallpaperConfig::default().bloom);
        let (_, e) = run("reset", &args(&["--all", "--fade", "2"]), &c);
        let all = e.commit.unwrap();
        // everything but the machine's own settings, Live Earth's place included
        assert_eq!((all.config.bloom, all.config.fps, all.config.home_latitude, all.fade),
                   (WallpaperConfig::default().bloom, 60, WallpaperConfig::default().home_latitude, 2.0));
        let (o, e) = run("reset", &args(&["nosuch"]), &c);
        assert!(o.code == 1 && e.commit.is_none());
        let (o, _) = run("reset", &args(&["--scene", "nosuch"]), &c);
        assert!(o.err.contains("no scene called"));
    }

    #[test]
    fn events_check_the_scene_and_the_app() {
        let dir = Path::new("/nonexistent");
        let (o, _) = run("event", &args(&["supernova"]), &ctx(WallpaperConfig::default(), vec![], false, dir));
        assert!(o.err.contains("isn't running"));
        let (o, e) = run("event", &args(&["Super Nova"]), &ctx(WallpaperConfig::default(), vec![], true, dir));
        assert_eq!(o.code, 0);
        assert!(e.event.unwrap().note.is_none());
        let (o, _) = run("events", &args(&["--names"]), &ctx(WallpaperConfig::default(), vec![], false, dir));
        assert_eq!(o.out.lines().count(), NAMED.len());
    }
}
