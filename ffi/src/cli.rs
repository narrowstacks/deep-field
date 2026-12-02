//! The command line's parser, help and completion scripts for the Mac (deepfield_core::cli).
//! Arguments cross as JSON lists of strings; a call that can fail returns {"error": message}.

use std::ffi::{c_char, c_void, CStr, CString};
use std::path::PathBuf;

use deepfield_core::cli::{self, args, render, service, Output, ParsedArgs, Platform, Route};
use deepfield_core::config::WallpaperConfig;
use deepfield_core::presets::UserPreset;
use deepfield_core::transition::TransitionStyle;
use serde_json::{json, Map, Value};

use crate::guard::guard;
use crate::presets::preset_value;
use crate::{arg, out};

fn strings(list: *const c_char) -> Option<Vec<String>> {
    serde_json::from_str(unsafe { arg(list) }?).ok()
}

fn output(o: Output) -> Value {
    json!({ "out": o.out, "err": o.err, "code": o.code })
}

/// What `deepfield ARGS` does before a command's own code: {"out", "err", "code"} when that's
/// all (help, the version, a completion script, an unknown command), or {"run": name,
/// "service": bool} for the app to run.
///
/// # Safety
/// Both are NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_cli_route(args_json: *const c_char, version: *const c_char) -> *mut c_char {
    guard("df_cli_route", || {
        let (Some(list), Some(version)) = (strings(args_json), arg(version)) else { return std::ptr::null_mut() };
        out(Some(match cli::route(&list, Platform::Mac, version, None) {
            Route::Done(o) => output(o),
            Route::Run { name, service } => json!({ "run": name, "service": service }),
        }.to_string()))
    })
}

/// Whether `name` is one of the commands.
///
/// # Safety
/// `name` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_cli_is_command(name: *const c_char) -> bool {
    guard("df_cli_is_command", || arg(name).is_some_and(cli::commands::is_command))
}

/// One command's options: {"positional": [...], "options": {name: last value}, "all": {name:
/// [values]}, "flags": [...]}, `values` naming the options that take a value and `flags` the bare
/// ones.
///
/// # Safety
/// All three are NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_cli_parse(args_json: *const c_char, values_json: *const c_char, flags_json: *const c_char) -> *mut c_char {
    guard("df_cli_parse", || {
        let (Some(list), Some(values), Some(flags)) = (strings(args_json), strings(values_json), strings(flags_json)) else {
            return std::ptr::null_mut();
        };
        let values: Vec<&str> = values.iter().map(String::as_str).collect();
        let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
        out(Some(match ParsedArgs::new(&list, &values, &flags) {
            Ok(a) => json!({ "positional": a.positional, "options": a.options, "all": a.all, "flags": a.flags }),
            Err(e) => json!({ "error": e }),
        }.to_string()))
    })
}

/// {} when `text`, the value given for `option`, is a number (`whole`: a whole one), or the error
/// to print. It only checks: the number itself would come back through Foundation's JSON reader,
/// which rounds 17-digit values, so Swift reads the text itself.
///
/// # Safety
/// Both are NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_cli_number(option: *const c_char, text: *const c_char, whole: bool) -> *mut c_char {
    guard("df_cli_number", || {
        let (Some(option), Some(text)) = (arg(option), arg(text)) else { return std::ptr::null_mut() };
        let r = if whole { args::whole_number(option, text).map(|_| ()) } else { args::number(option, text).map(|_| ()) };
        out(Some(match r {
            Ok(()) => json!({}),
            Err(e) => json!({ "error": e }),
        }.to_string()))
    })
}

/// The saved presets, or None when any of them doesn't read: a list handed back after `preset
/// save` replaces the app's, so one skipped here would be deleted there.
fn presets(v: Option<&Value>) -> Option<Vec<UserPreset>> {
    match v {
        None => Some(Vec::new()),
        Some(v) => v.as_array()?.iter().map(|p| preset_value(p.clone())).collect(),
    }
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

/// `deepfield render`'s plan: {"notes": [...], "plan": {...}} or {"notes": [...], "error"}.
/// `context` is {"cwd", "home", "display": [w, h], "presets": [...], "base": config or null},
/// `base` being the settings to start from without `--defaults`.
///
/// # Safety
/// Both are NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_cli_render_plan(args_json: *const c_char, context_json: *const c_char) -> *mut c_char {
    guard("df_cli_render_plan", || {
        let (Some(list), Some(ctx)) = (strings(args_json), arg(context_json).and_then(|t| serde_json::from_str::<Value>(t).ok())) else {
            return std::ptr::null_mut();
        };
        let display = ctx.get("display").and_then(Value::as_array);
        let size = |i: usize| display.and_then(|d| d.get(i)).and_then(Value::as_u64).unwrap_or(0) as u32;
        let Some(saved) = presets(ctx.get("presets")) else { return std::ptr::null_mut() };
        let (cwd, home) = (PathBuf::from(text(&ctx, "cwd")), PathBuf::from(text(&ctx, "home")));
        let host = render::Host { platform: Platform::Mac, cwd: &cwd, home: &home, display: (size(0), size(1)), presets: &saved };
        let base = ctx.get("base").and_then(|b| serde_json::from_value::<WallpaperConfig>(b.clone()).ok());
        let (notes, plan) = render::plan(&list, &host, || base.unwrap_or_default());
        out(Some(match plan {
            Ok(p) => json!({ "notes": notes, "plan": {
                "out": p.out.to_string_lossy(), "ext": p.ext,
                "output": match p.output { render::Output::Still => "still", render::Output::Frames => "frames", render::Output::Video => "video" },
                "config": p.config, "demo": p.demo.iter().map(|(k, v)| (k.to_string(), json!(v))).collect::<Map<String, Value>>(),
                "width": p.width, "height": p.height, "time": p.time, "events": p.events, "smooth": p.smooth, "quiet": p.quiet,
                "open": p.open, "codec": p.codec, "bitrate": p.bitrate,
                "motion": p.motion.map(|m| json!({ "fps": m.fps, "duration": m.duration, "speed": m.speed, "blend": m.blend })),
            } }),
            Err(e) => json!({ "notes": notes, "error": e }),
        }.to_string()))
    })
}

/// The Mac app, as the commands see it (`service::App`). Each request is JSON {"do": what, ...}
/// (`MacApp`'s methods list them); `call` carries it out and returns its answer as JSON, in a
/// string from malloc that the core frees, with {"error": message} for a change that failed.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DFCliApp {
    pub ctx: *mut c_void,
    pub call: extern "C" fn(ctx: *mut c_void, request: *const c_char) -> *mut c_char,
}

extern "C" {
    fn free(p: *mut c_void);
}

struct MacApp {
    app: DFCliApp,
    config: WallpaperConfig,
    presets: Vec<UserPreset>,
}

impl MacApp {
    /// The app's answer to `request`, or the error it gave. An answer that doesn't read is a bug,
    /// which stops the command (the export's guard logs it and returns NULL).
    fn ask(&self, request: Value) -> Result<Value, String> {
        let what = request["do"].as_str().unwrap_or("?").to_string();
        let text = CString::new(request.to_string()).expect("JSON has no NUL");
        let answer = (self.app.call)(self.app.ctx, text.as_ptr());
        assert!(!answer.is_null(), "the app didn't answer {what}");
        let s = unsafe { CStr::from_ptr(answer) }.to_string_lossy().into_owned();
        unsafe { free(answer.cast()) };
        let v: Value = serde_json::from_str(&s).unwrap_or_else(|_| panic!("the app's answer to {what} didn't read"));
        match v.get("error").and_then(Value::as_str) {
            Some(e) => Err(e.to_string()),
            None => Ok(v),
        }
    }

    /// For a request that can't fail.
    fn tell(&self, request: Value) -> Value {
        let what = request["do"].clone();
        self.ask(request).unwrap_or_else(|e| panic!("the app failed {what}: {e}"))
    }

    fn done(&self, request: Value) -> Result<(), String> {
        self.ask(request).map(|_| ())
    }
}

fn flag(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

impl service::App for MacApp {
    fn settings(&mut self) -> (WallpaperConfig, Vec<UserPreset>) {
        (self.config.clone(), self.presets.clone())
    }

    /// {"version", "wallpaper", "paused" (only while running), "focusFilter"}
    fn status(&mut self) -> service::Status {
        let s = self.tell(json!({ "do": "status" }));
        service::Status {
            version: text(&s, "version").to_string(),
            wallpaper: flag(&s, "wallpaper"),
            paused: s.get("paused").and_then(Value::as_bool),
            focus_filter: Some(flag(&s, "focusFilter")),
            login: None,
        }
    }

    /// {"enabled", "rotating", "entries", "fadeSeconds", "transition", "next": {"at" (reference
    /// seconds), "time", "dateTime"} or absent, "note": what's wrong with the saved schedule, or absent}
    fn schedule(&mut self) -> service::ScheduleInfo {
        let s = self.tell(json!({ "do": "schedule" }));
        let next = s.get("next").filter(|n| n.is_object()).map(|n| service::NextChange {
            at: n.get("at").and_then(Value::as_f64).expect("the next change's time"),
            time: text(n, "time").to_string(),
            date_time: text(n, "dateTime").to_string(),
        });
        service::ScheduleInfo {
            enabled: flag(&s, "enabled"),
            rotating: flag(&s, "rotating"),
            entries: s.get("entries").and_then(Value::as_u64).unwrap_or(0) as usize,
            fade_seconds: s.get("fadeSeconds").and_then(Value::as_f64).unwrap_or(0.0),
            transition: TransitionStyle::from_raw(text(&s, "transition")).expect("a transition style"),
            next,
            note: s.get("note").and_then(Value::as_str).map(str::to_string),
        }
    }

    /// {"login": "on", "off" or "pending"}
    fn login(&mut self) -> service::Login {
        match text(&self.tell(json!({ "do": "login" })), "login") {
            "on" => service::Login::On,
            "pending" => service::Login::Pending,
            _ => service::Login::Off,
        }
    }

    fn commit(&mut self, c: service::Commit) -> Result<(), String> {
        self.done(json!({ "do": "commit", "config": c.config, "fade": c.fade, "style": c.style.raw() }))
    }

    fn save_presets(&mut self, list: Vec<UserPreset>) -> Result<(), String> {
        self.done(json!({ "do": "savePresets", "list": list }))
    }

    fn start_event(&mut self, id: u64) -> Result<(), String> {
        self.done(json!({ "do": "startEvent", "id": id }))
    }

    /// {"on": whether it's shown now}
    fn set_wallpaper(&mut self, on: Option<bool>) -> bool {
        flag(&self.tell(json!({ "do": "setWallpaper", "on": on })), "on")
    }

    fn set_paused(&mut self, paused: bool) -> Result<(), String> {
        self.done(json!({ "do": "setPaused", "paused": paused }))
    }

    fn set_schedule(&mut self, enabled: bool) -> Result<(), String> {
        self.done(json!({ "do": "setSchedule", "enabled": enabled }))
    }

    fn skip_schedule(&mut self) -> Result<(), String> {
        self.done(json!({ "do": "skipSchedule" }))
    }

    fn set_login(&mut self, on: bool) -> Result<(), String> {
        self.done(json!({ "do": "setLogin", "on": on }))
    }

    fn open_customize(&mut self, section: Option<&str>) -> Result<(), String> {
        self.done(json!({ "do": "openCustomize", "section": section }))
    }

    /// {"quit": whether the app was running to quit}
    fn quit(&mut self) -> Result<bool, String> {
        self.ask(json!({ "do": "quit" })).map(|v| flag(&v, "quit"))
    }
}

/// One of the verbs that read or change the wallpaper (`service::VERBS`): {"out", "err", "code"}.
/// `context` is {"running", "config", "presets", "cwd", "home"}; the rest the app answers
/// through `app`. NULL for unreadable input, which for `preset` includes any saved preset that
/// doesn't read.
///
/// # Safety
/// All three are NUL-terminated strings; `app`'s callback works for the call.
#[no_mangle]
pub unsafe extern "C" fn df_cli_service(name: *const c_char, args_json: *const c_char, context_json: *const c_char,
                                        app: DFCliApp) -> *mut c_char {
    guard("df_cli_service", || {
        let (Some(name), Some(list), Some(ctx)) =
            (arg(name), strings(args_json), arg(context_json).and_then(|t| serde_json::from_str::<Value>(t).ok()))
        else {
            return std::ptr::null_mut();
        };
        // Only the verbs that read the settings parse them, so a preset that doesn't read can't
        // stop `on` or `quit`. Only `preset` needs every preset: the list it saves replaces the
        // app's, so one skipped here would be deleted there. The others leave it out.
        let (config, presets) = if service::SETTINGS_VERBS.contains(&name) {
            let Some(config) = ctx.get("config").and_then(|c| serde_json::from_value::<WallpaperConfig>(c.clone()).ok()) else {
                return std::ptr::null_mut();
            };
            let list = if name == "preset" {
                let Some(list) = presets(ctx.get("presets")) else { return std::ptr::null_mut() };
                list
            } else {
                let saved = ctx.get("presets").and_then(Value::as_array).cloned().unwrap_or_default();
                saved.into_iter().filter_map(preset_value).collect()
            };
            (config, list)
        } else {
            Default::default()
        };
        let (cwd, home) = (PathBuf::from(text(&ctx, "cwd")), PathBuf::from(text(&ctx, "home")));
        let context = service::Context { platform: Platform::Mac, running: flag(&ctx, "running"), cwd: &cwd, home: &home };
        let o = service::run(name, &list, &context, &mut MacApp { app, config, presets });
        out(Some(output(o).to_string()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    extern "C" {
        // the MSVC runtime has it only under its ISO name
        #[cfg_attr(windows, link_name = "_strdup")]
        fn strdup(s: *const c_char) -> *mut c_char;
    }

    /// A stand-in for the Mac app: `ctx` is a Vec<Value> that collects the requests. It answers
    /// as the app does when it isn't running, and refuses event 0.
    extern "C" fn fake_app(ctx: *mut c_void, request: *const c_char) -> *mut c_char {
        let seen = unsafe { &mut *ctx.cast::<Vec<Value>>() };
        let req: Value = serde_json::from_str(unsafe { CStr::from_ptr(request) }.to_str().unwrap()).unwrap();
        let answer = match req["do"].as_str().unwrap() {
            "status" => json!({ "version": "1.0", "wallpaper": true, "focusFilter": false }),
            "schedule" => json!({ "enabled": true, "rotating": true, "entries": 2, "fadeSeconds": 8, "transition": "warp",
                                  "next": { "at": 0.0, "time": "4:00 PM", "dateTime": "12/31/00, 4:00 PM" } }),
            "login" => json!({ "login": "pending" }),
            "setWallpaper" => json!({ "on": req["on"].as_bool().unwrap_or(false) }),
            "quit" => json!({ "quit": false }),
            "startEvent" if req["id"] == 0 => json!({ "error": "hidden" }),
            _ => json!({}),
        };
        seen.push(req);
        let text = CString::new(answer.to_string()).unwrap();
        unsafe { strdup(text.as_ptr()) }
    }

    /// `df_cli_service` against `fake_app`: the answer, and the requests the app got.
    fn service(name: &str, argv: &str, ctx: &Value) -> (Option<Value>, Vec<Value>) {
        let text = |a: &str| CString::new(a).unwrap();
        let (name, argv, ctx) = (text(name), text(argv), text(&ctx.to_string()));
        let mut seen: Vec<Value> = Vec::new();
        let app = DFCliApp { ctx: (&mut seen as *mut Vec<Value>).cast(), call: fake_app };
        let r = call(|| unsafe { df_cli_service(name.as_ptr(), argv.as_ptr(), ctx.as_ptr(), app) });
        (r, seen)
    }

    fn call(f: impl FnOnce() -> *mut c_char) -> Option<Value> {
        let s = f();
        (!s.is_null()).then(|| {
            let text = unsafe { CStr::from_ptr(s) }.to_str().unwrap().to_owned();
            unsafe { crate::df_string_free(s) };
            serde_json::from_str(&text).unwrap()
        })
    }

    #[test]
    fn routes_parses_and_reads_numbers() {
        let text = |a: &str| CString::new(a).unwrap();
        let v = text("1.2.3");
        let (help_args, set_args, bad_json) = (text(r#"["help","--commands"]"#), text(r#"["set","bloom=1"]"#), text("nope"));
        let help = call(|| unsafe { df_cli_route(help_args.as_ptr(), v.as_ptr()) }).unwrap();
        assert!(help["out"].as_str().unwrap().starts_with("status:") && help["code"] == 0);
        let run = call(|| unsafe { df_cli_route(set_args.as_ptr(), v.as_ptr()) }).unwrap();
        assert_eq!(run, json!({ "run": "set", "service": true }));
        assert!(call(|| unsafe { df_cli_route(bad_json.as_ptr(), v.as_ptr()) }).is_none());
        let (render, dash_h) = (text("render"), text("-h"));
        assert!(unsafe { df_cli_is_command(render.as_ptr()) } && !unsafe { df_cli_is_command(dash_h.as_ptr()) });

        let (list, values, flags) = (text(r#"["a","--fps=2","--demo","x","--demo","y","--loop"]"#), text(r#"["--fps","--demo"]"#),
                                     text(r#"["--loop"]"#));
        let parsed = call(|| unsafe { df_cli_parse(list.as_ptr(), values.as_ptr(), flags.as_ptr()) }).unwrap();
        assert_eq!(parsed["positional"], json!(["a"]));
        assert_eq!(parsed["options"]["--demo"], "y");
        assert_eq!(parsed["all"]["--demo"], json!(["x", "y"]));
        assert_eq!(parsed["flags"], json!(["--loop"]));
        let (x, none) = (text(r#"["--x"]"#), text("[]"));
        let bad = call(|| unsafe { df_cli_parse(x.as_ptr(), none.as_ptr(), none.as_ptr()) }).unwrap();
        assert_eq!(bad["error"], "unknown option --x");

        let (fps, hex, half, long) = (text("--fps"), text("0x10"), text("1.5"), text("0.013448320764660961"));
        assert_eq!(call(|| unsafe { df_cli_number(fps.as_ptr(), hex.as_ptr(), false) }).unwrap(), json!({}));
        // only checked: 17 significant digits pass, and Swift reads the text itself
        assert_eq!(call(|| unsafe { df_cli_number(fps.as_ptr(), long.as_ptr(), false) }).unwrap(), json!({}));
        let e = call(|| unsafe { df_cli_number(fps.as_ptr(), half.as_ptr(), true) }).unwrap();
        assert_eq!(e["error"], "--fps takes a whole number, got \u{201C}1.5\u{201D}");
    }

    #[test]
    fn render_plans_and_service_effects() {
        let text = |a: &str| CString::new(a).unwrap();
        let config = serde_json::to_value(WallpaperConfig::default()).unwrap();
        let ctx = text(&json!({ "cwd": "/tmp", "home": "/Users/me", "display": [800, 600], "presets": [], "base": config }).to_string());
        let argv = text(r#"["video","~/a.mp4","--loop","--demo","supernova:5","bloom=99"]"#);
        let r = call(|| unsafe { df_cli_render_plan(argv.as_ptr(), ctx.as_ptr()) }).unwrap();
        assert_eq!(r["notes"].as_array().unwrap().len(), 1);
        let p = &r["plan"];
        // the home folder is joined with the platform's own separator (a backslash on Windows)
        let out = std::path::Path::new("/Users/me").join("a.mp4");
        assert_eq!((p["out"].as_str(), p["output"].as_str(), p["width"].as_u64()), (out.to_str(), Some("video"), Some(800)));
        assert_eq!(p["motion"]["blend"], 1.0);
        assert_eq!(p["demo"].as_object().unwrap().len(), 1);
        let bad = text(r#"["a.txt"]"#);
        assert!(call(|| unsafe { df_cli_render_plan(bad.as_ptr(), ctx.as_ptr()) }).unwrap()["error"].as_str().unwrap().starts_with("can't tell"));

        let ctx = json!({ "running": false, "config": config, "presets": [], "cwd": "/tmp", "home": "/tmp" });
        let (r, seen) = service("set", r#"["bloom=0.5","--fade","1","--style","pan"]"#, &ctx);
        assert_eq!(r.unwrap()["code"], 0);
        assert_eq!((seen[0]["do"].as_str(), seen[0]["fade"].as_f64(), seen[0]["style"].as_str()), (Some("commit"), Some(1.0), Some("pan")));
        assert_eq!(seen[0]["config"]["bloom"], 0.5);
        let (r, seen) = service("preset", r#"["save","Mine"]"#, &ctx);
        assert_eq!(r.unwrap()["out"], "Saved \u{201C}Mine\u{201D}\n");
        assert_eq!((seen.len(), seen[0]["do"].as_str(), seen[0]["list"][0]["name"].as_str()), (1, Some("savePresets"), Some("Mine")));

        // the event to start, with the note for one from another scene, once the app is running
        let running = json!({ "running": true, "config": config, "presets": [], "cwd": "/tmp", "home": "/tmp" });
        let (r, seen) = service("event", r#"["cometOutburst"]"#, &running);
        let r = r.unwrap();
        assert_eq!(r["code"], 0);
        assert!(seen[0]["id"].as_u64().is_some());
        assert!(r["err"].as_str().unwrap().starts_with("note: cometOutburst happens in Comet"));
        let (r, seen) = service("event", r#"["cometOutburst"]"#, &ctx);
        assert!(seen.is_empty() && r.unwrap()["code"] == 1);

        // the app's own verbs: what it knows comes back through the callback
        let (r, _) = service("status", "[]", &ctx);
        assert!(r.unwrap()["out"].as_str().unwrap().contains("Schedule:   on (rotating, 2 entries), next change 4:00 PM\n"));
        let (r, _) = service("schedule", r#"["--json"]"#, &ctx);
        let v: Value = serde_json::from_str(r.unwrap()["out"].as_str().unwrap()).unwrap();
        assert_eq!((v["next"].as_str(), v["fadeSeconds"].as_f64()), (Some("2001-01-01T00:00:00Z"), Some(8.0)));
        let (r, seen) = service("toggle", "[]", &ctx);
        assert_eq!(r.unwrap()["out"], "Hidden from the desktop\n");
        assert_eq!(seen, [json!({ "do": "setWallpaper", "on": null })]);
        let (r, _) = service("login", "[]", &ctx);
        assert_eq!(r.unwrap()["out"], "Waiting for approval in System Settings > General > Login Items\n");
        let (r, _) = service("quit", "[]", &ctx);
        assert_eq!(r.unwrap()["out"], "Deep Field isn't running\n");
    }

    #[test]
    fn an_unreadable_preset_fails_a_preset_edit_rather_than_being_dropped() {
        // a list handed back after `preset save` replaces the app's, so a preset skipped on the way
        // in would be deleted
        let text = |a: &str| CString::new(a).unwrap();
        let config = serde_json::to_value(WallpaperConfig::default()).unwrap();
        let good = json!({ "id": "A", "name": "Good", "config": config, "includesPlace": false });
        let bad = json!({ "id": "B", "name": "Bad", "config": { "bloom": "lots" } });
        let ctx = json!({ "running": false, "config": config, "presets": [good, bad], "cwd": "/tmp", "home": "/tmp" });
        let (r, seen) = service("preset", r#"["save","New"]"#, &ctx);
        assert!(r.is_none() && seen.is_empty());
        // the verbs that don't save the list still run: those that read it leave the bad one out,
        // and the rest never read it
        let (r, _) = service("status", "[]", &ctx);
        assert!(r.unwrap()["out"].as_str().unwrap().starts_with("Deep Field 1.0, not running\n"));
        let (r, _) = service("presets", r#"["--json"]"#, &ctx);
        let v: Value = serde_json::from_str(r.unwrap()["out"].as_str().unwrap()).unwrap();
        assert_eq!(v["saved"], json!(["Good"]));
        let (r, seen) = service("on", "[]", &json!({ "running": false, "presets": [bad], "cwd": "/tmp", "home": "/tmp" }));
        assert_eq!(r.unwrap()["out"], "Shown on the desktop\n");
        assert_eq!(seen, [json!({ "do": "setWallpaper", "on": true })]);
        let plan_ctx = text(&json!({ "cwd": "/tmp", "home": "/tmp", "display": [8, 8], "presets": [bad] }).to_string());
        let argv = text(r#"["a.png","--defaults"]"#);
        assert!(call(|| unsafe { df_cli_render_plan(argv.as_ptr(), plan_ctx.as_ptr()) }).is_none());
    }
}
