//! The command line's parser, help and completion scripts for the Mac (deepfield_core::cli).
//! Arguments cross as JSON lists of strings; a call that can fail returns {"error": message}.

use std::ffi::c_char;
use std::path::PathBuf;

use deepfield_core::cli::{self, args, render, service, Output, ParsedArgs, Platform, Route};
use deepfield_core::config::WallpaperConfig;
use deepfield_core::presets::UserPreset;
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

/// One of the config, preset and event verbs (`status`, `get`, `set`, `scene`, `reset`, `keys`,
/// `scenes`, `presets`, `preset`, `events`, `event`): {"out", "err", "code"}, plus what the app
/// should then do: "commit": {"config", "fade", "style"}, "presets": the new list, "event": {"id",
/// "note"}. `context` is {"running", "config", "presets", "cwd", "home", "status"}, "status" (for
/// `status` only) being {"version", "wallpaper", "paused", "scheduleEnabled", "scheduleRotating",
/// "scheduleEntries", "nextChange": [iso, local], "focusFilter"}.
///
/// # Safety
/// All three are NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_cli_service(name: *const c_char, args_json: *const c_char, context_json: *const c_char) -> *mut c_char {
    guard("df_cli_service", || {
        let (Some(name), Some(list), Some(ctx)) =
            (arg(name), strings(args_json), arg(context_json).and_then(|t| serde_json::from_str::<Value>(t).ok()))
        else {
            return std::ptr::null_mut();
        };
        let (Some(config), Some(saved)) =
            (ctx.get("config").and_then(|c| serde_json::from_value::<WallpaperConfig>(c.clone()).ok()), presets(ctx.get("presets")))
        else {
            return std::ptr::null_mut();
        };
        let status = ctx.get("status").filter(|s| s.is_object()).map(|s| service::Status {
            version: text(s, "version").to_string(),
            wallpaper: s.get("wallpaper").and_then(Value::as_bool).unwrap_or(false),
            paused: s.get("paused").and_then(Value::as_bool),
            schedule_enabled: s.get("scheduleEnabled").and_then(Value::as_bool).unwrap_or(false),
            schedule_rotating: s.get("scheduleRotating").and_then(Value::as_bool).unwrap_or(false),
            schedule_entries: s.get("scheduleEntries").and_then(Value::as_u64).unwrap_or(0) as usize,
            next_change: s.get("nextChange").and_then(Value::as_array).and_then(|n| Some((n.first()?.as_str()?.to_string(), n.get(1)?.as_str()?.to_string()))),
            focus_filter: s.get("focusFilter").and_then(Value::as_bool),
            login: None,
        });
        let (cwd, home) = (PathBuf::from(text(&ctx, "cwd")), PathBuf::from(text(&ctx, "home")));
        let context = service::Context {
            platform: Platform::Mac,
            running: ctx.get("running").and_then(Value::as_bool).unwrap_or(false),
            config,
            presets: saved,
            cwd: &cwd,
            home: &home,
            status,
        };
        let (o, effects) = service::run(name, &list, &context);
        let mut r = output(o);
        if let Some(c) = effects.commit {
            r["commit"] = json!({ "config": c.config, "fade": c.fade, "style": c.style.raw() });
        }
        if let Some(list) = effects.presets {
            r["presets"] = json!(list);
        }
        if let Some(e) = effects.event {
            r["event"] = json!({ "id": e.id, "note": e.note });
        }
        out(Some(r.to_string()))
    })
}

#[cfg(test)]
mod tests {
    use std::ffi::{CStr, CString};

    use super::*;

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

        let ctx = text(&json!({ "running": false, "config": config, "presets": [], "cwd": "/tmp", "home": "/tmp" }).to_string());
        let (set, args) = (text("set"), text(r#"["bloom=0.5","--fade","1","--style","pan"]"#));
        let r = call(|| unsafe { df_cli_service(set.as_ptr(), args.as_ptr(), ctx.as_ptr()) }).unwrap();
        assert_eq!((r["code"].as_i64(), r["commit"]["fade"].as_f64(), r["commit"]["style"].as_str()), (Some(0), Some(1.0), Some("pan")));
        assert_eq!(r["commit"]["config"]["bloom"], 0.5);
        let (preset, save) = (text("preset"), text(r#"["save","Mine"]"#));
        let r = call(|| unsafe { df_cli_service(preset.as_ptr(), save.as_ptr(), ctx.as_ptr()) }).unwrap();
        assert_eq!(r["presets"][0]["name"], "Mine");
        assert!(r.get("commit").is_none());

        // the event to start, with the note for one from another scene, once the app is running
        let running = text(&json!({ "running": true, "config": config, "presets": [], "cwd": "/tmp", "home": "/tmp" }).to_string());
        let (event, comet) = (text("event"), text(r#"["cometOutburst"]"#));
        let r = call(|| unsafe { df_cli_service(event.as_ptr(), comet.as_ptr(), running.as_ptr()) }).unwrap();
        assert_eq!(r["code"], 0);
        assert!(r["event"]["id"].as_u64().is_some());
        assert!(r["event"]["note"].as_str().unwrap().starts_with("note: cometOutburst happens in Comet"));
        let r = call(|| unsafe { df_cli_service(event.as_ptr(), comet.as_ptr(), ctx.as_ptr()) }).unwrap();
        assert!(r.get("event").is_none() && r["code"] == 1);
    }

    #[test]
    fn an_unreadable_preset_fails_the_call_rather_than_being_dropped() {
        // a list handed back after `preset save` replaces the app's, so a preset skipped on the way
        // in would be deleted
        let text = |a: &str| CString::new(a).unwrap();
        let config = serde_json::to_value(WallpaperConfig::default()).unwrap();
        let good = json!({ "id": "A", "name": "Good", "config": config, "includesPlace": false });
        let bad = json!({ "id": "B", "name": "Bad", "config": { "bloom": "lots" } });
        let ctx = text(&json!({ "running": false, "config": config, "presets": [good, bad], "cwd": "/tmp", "home": "/tmp" }).to_string());
        let (preset, save) = (text("preset"), text(r#"["save","New"]"#));
        assert!(call(|| unsafe { df_cli_service(preset.as_ptr(), save.as_ptr(), ctx.as_ptr()) }).is_none());
        let plan_ctx = text(&json!({ "cwd": "/tmp", "home": "/tmp", "display": [8, 8], "presets": [bad] }).to_string());
        let argv = text(r#"["a.png","--defaults"]"#);
        assert!(call(|| unsafe { df_cli_render_plan(argv.as_ptr(), plan_ctx.as_ptr()) }).is_none());
    }
}
