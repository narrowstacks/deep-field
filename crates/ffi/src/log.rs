//! The core's log (deepfield_core::log) for the Mac: the app writes its own messages to the same
//! file the core's panics go to, and reads it back for Copy Diagnostics and `deepfield logs`.

use std::ffi::c_char;
use std::io::Write;
use std::time::Duration;

use deepfield_core::cli::logs;
use deepfield_core::config::WallpaperConfig;
use deepfield_core::config_store::try_log_dir;
use deepfield_core::diagnostics::{self, Report};
use deepfield_core::log::{self, Level};
use serde_json::Value;

use crate::guard::guard;
use crate::{arg, out};

/// Starts writing the log file (~/Library/Logs/DeepField/deepfield.log), naming the process
/// `process` in each line, with verbose logging on or off. Returns the file's path, or NULL when
/// there's no log folder. Until this is called, messages go to stderr only.
///
/// # Safety
/// `process` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_log_start(process: *const c_char, verbose: bool) -> *mut c_char {
    guard("df_log_start", || {
        log::set_verbose(verbose);
        // stderr goes nowhere in the app; Swift keeps writing its own lines to the system log
        out(log::start(arg(process).unwrap_or("app"), false).ok().map(|p| p.to_string_lossy().into_owned()))
    })
}

/// Logs `message` at `level` (1 error, 2 warning, 3 a notable event, 4 detail) from call site
/// `site` (`File.swift:12`, which rate limits a message repeated too often).
///
/// # Safety
/// Both are NULL or NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_log(level: i32, site: *const c_char, message: *const c_char) {
    guard("df_log", || {
        if let (Some(level), Some(message)) = (Level::from_raw(level), arg(message)) {
            log::write_str(level, arg(site).unwrap_or("?"), message);
        }
    })
}

/// Turns verbose logging on or off.
#[no_mangle]
pub extern "C" fn df_log_set_verbose(on: bool) {
    guard("df_log_set_verbose", || log::set_verbose(on))
}

/// Whether messages at `level` are kept, so the app can skip making one that isn't.
#[no_mangle]
pub extern "C" fn df_log_enabled(level: i32) -> bool {
    guard("df_log_enabled", || Level::from_raw(level).is_some_and(log::enabled))
}

/// The log folder, made if it isn't there yet (for Show Logs), or NULL when there's none.
#[no_mangle]
pub extern "C" fn df_log_dir() -> *mut c_char {
    guard("df_log_dir", || {
        out(try_log_dir().ok().filter(|d| std::fs::create_dir_all(d).is_ok()).map(|d| d.to_string_lossy().into_owned()))
    })
}

/// Copy Diagnostics' text. `info_json` is {"app", "system", "gpu", "facts": [[name, value]...],
/// "config": the current config}. NULL for bad JSON.
///
/// # Safety
/// `info_json` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_log_diagnostics(info_json: *const c_char) -> *mut c_char {
    guard("df_log_diagnostics", || {
        let Some(info) = arg(info_json).and_then(|t| serde_json::from_str::<Value>(t).ok()) else { return std::ptr::null_mut() };
        let text = |k: &str| info.get(k).and_then(Value::as_str).unwrap_or("unknown").to_string();
        let facts = info.get("facts").and_then(Value::as_array).map_or(Vec::new(), |list| {
            list.iter()
                .filter_map(|f| Some((f.get(0)?.as_str()?.to_string(), f.get(1)?.as_str()?.to_string())))
                .collect()
        });
        let config = info.get("config").and_then(|c| serde_json::from_value::<WallpaperConfig>(c.clone()).ok());
        let dir = try_log_dir().ok();
        let report = Report { app: text("app"), system: text("system"), gpu: text("gpu"), facts, config: config.as_ref(),
                              log_dir: dir.as_deref() };
        out(Some(diagnostics::report(&report, log::home().as_deref())))
    })
}

/// `deepfield logs ARGS`, printing to stdout and stderr itself (--follow runs until the command
/// is stopped). `config_json` is the saved config, for --with-settings, or NULL. Returns the exit
/// status.
///
/// # Safety
/// `args_json` is a NUL-terminated JSON list of strings; `config_json` is NULL or a NUL-terminated
/// string.
#[no_mangle]
pub unsafe extern "C" fn df_cli_logs(args_json: *const c_char, config_json: *const c_char) -> i32 {
    guard("df_cli_logs", || {
        let Some(list) = arg(args_json).and_then(|t| serde_json::from_str::<Vec<String>>(t).ok()) else { return 1 };
        let config_text = arg(config_json).map(str::to_string);
        let config = move || config_text.as_deref().and_then(|t| serde_json::from_str::<WallpaperConfig>(t).ok());
        let home = log::home();
        let host = logs::Host { dir: try_log_dir(), home: home.as_deref(), config: &config };
        let (mut stdout, mut stderr) = (std::io::stdout(), std::io::stderr());
        match logs::run(&list, &host, &mut stdout, &mut stderr, &mut || true, Duration::from_millis(500)) {
            Ok(()) => 0,
            Err(e) => {
                let _ = writeln!(stderr, "deepfield: {e}");
                1
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use std::ffi::{CStr, CString};

    use super::*;

    #[test]
    fn levels_and_diagnostics() {
        assert!(df_log_enabled(1) && !df_log_enabled(0) && !df_log_enabled(5));
        // a message without a file to go to is fine
        let (site, message) = (CString::new("Test.swift:1").unwrap(), CString::new("hello").unwrap());
        unsafe { df_log(2, site.as_ptr(), message.as_ptr()) };
        unsafe { df_log(7, site.as_ptr(), std::ptr::null()) };

        let info = CString::new(serde_json::json!({
            "app": "Deep Field 1.0", "system": "macOS 26", "gpu": "Apple M4", "facts": [["Paused", "no"]],
            "config": { "scene": "galaxy", "homeLatitude": 51.5 },
        }).to_string()).unwrap();
        let s = unsafe { df_log_diagnostics(info.as_ptr()) };
        assert!(!s.is_null());
        let text = unsafe { CStr::from_ptr(s) }.to_str().unwrap().to_string();
        unsafe { crate::df_string_free(s) };
        assert!(text.contains("GPU: Apple M4\nPaused: no\nSettings: galaxy,"), "{text}");
        assert!(!text.contains("51.5"));
        let bad = CString::new("nope").unwrap();
        assert!(unsafe { df_log_diagnostics(bad.as_ptr()) }.is_null());
        assert_eq!(unsafe { df_cli_logs(bad.as_ptr(), std::ptr::null()) }, 1);
    }
}
