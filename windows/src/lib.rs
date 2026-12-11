//! Deep Field for Windows: animated, pixel-dithered space scenes as the desktop wallpaper.
//! Two executables share this library: `deepfield` (a console program: the command line) and
//! `deepfield-wallpaper` (a windowed program: the live wallpaper and its tray icon), the way the
//! macOS app pairs DeepField.app with its `deepfield` command.

// the core's log_warn! and the other log macros, everywhere in this crate
#[macro_use]
extern crate deepfield_core;

// The scene logic (deepfield-core) and the renderer (deepfield-render) are crates of their own;
// their modules are re-exported here, so `deepfield::config` and `crate::config` read as before.
// Where this crate adds Windows' side to one (app_state, schedule, lock_screen, mobile_export,
// capture, location, tray), its module re-exports the shared part first. The desktop shell's
// platform-free half (control protocol, frame loop pieces, schedule runner, lock screen still,
// tray menu, render command, location provider) is deepfield-desktop.
pub use deepfield_core::{
    astronomy, camera, catalog, color_presets, config, config_store, customization, demo, diagnostics, events, frame, gpu_types, log, math,
    palette,
    planets, presets, scene_params, scenes, sky_cover, sky_planets, sliders, star_system, store, transition, tweaks,
};
pub use deepfield_render::{blue_noise, earth_maps, export_file, historical_clouds, live_earth_feeds, recovery, renderer, shader, uniform_tap, view};

pub mod app_state;
pub mod capture;
#[cfg(windows)]
pub mod cli;
/// Off Windows: only the config keys, which the dev flags' `--preset` reads files with.
#[cfg(not(windows))]
pub mod cli {
    #[path = "keys.rs"]
    pub mod keys;
}
#[cfg(windows)]
pub mod control;
/// The requests and their framing, under the name the Customize window knows them by.
pub use deepfield_desktop::control as control_wire;
#[cfg(windows)]
pub mod crash;
#[cfg(windows)]
pub mod desktop_picture;
/// The Linux shell: the wallpaper's desktop windows, the tray icon, and the socket the command
/// line and the Customize window reach it through.
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(windows)]
pub mod location;
pub mod lock_screen;
#[cfg(windows)]
pub mod login;
pub mod mobile_export;
pub mod schedule;
#[cfg(windows)]
pub mod screens;
#[cfg(windows)]
pub mod tray;
#[cfg(windows)]
pub mod tray_theme;
#[cfg(windows)]
pub mod troubleshooting;
#[cfg(windows)]
pub mod updater;
#[cfg(windows)]
pub mod visibility;
#[cfg(windows)]
pub mod wallpaper;

const DEV_USAGE: &str = "\
Deep Field for Windows: developer flags (`deepfield help` lists the commands)

  deepfield --snapshot OUT.png   render one frame to a PNG
      [--scene KIND] [--size WxH] [--time SECONDS] [--defaults | --config FILE]
      [--preset NAME|FILE]       a saved preset, palette, scene color preset or .deepfield file
      [--transition-from SCENE:PROGRESS[:STYLE]]
                                 a frame partway (0 to 1) through a schedule transition from SCENE
      [--no-events] [--demo NAME:START,...]
      [--lock-screen | --lock-screen-smooth]
                                 the lock screen still as it would be set (smooth style with the second)
      [--uniforms OUT.json]      also the buffers the frame bound, for scripts/parity/compare.py
      [--live-earth-cache]       Live Earth: the last fetched clouds and aurora, not the bundled ones
      [--earth-timelapse N]      Live Earth: its clock runs N times as fast from its moment
  deepfield --mobile-export OUTDIR
                                 the Phone section's exports: the portrait still as a PNG
      [--device KEY|WxH] [--live] [--smooth] [--phone-pixel N] [--zoom Z] [--shift S] [--speed X]
                                 --live also writes the loop and its preview as MP4
  deepfield --fetch-live-earth   fetch Live Earth's cloud map and aurora forecast into the cache
  deepfield --prefetch-history SECONDS --config FILE
                                 fetch real past clouds for a frozen Live Earth moment and after it
  deepfield --benchmark          time frames of a scene  [--scene KIND] [--size WxH] [--time SECONDS]
      [--frames N] [--warmup N] [--no-events] [--demo NAME:START,...]
      [--bench-out FILE.json]    every timed frame, for scripts/bench/ab.py (compare two builds)
  deepfield --list-scenes        scene kinds and titles
  deepfield --check-shaders      validate the WGSL
  deepfield --quit               stop the running wallpaper (the older spelling of `deepfield quit`)
";

/// The developer flags (`deepfield help dev`).
pub fn dev_usage() -> &'static str {
    DEV_USAGE
}

/// Runs `f` on a thread with a 64 MB stack and exits with its code. Shader translation recurses
/// deeply on big shaders, past the 1 MB main-thread stack Windows gives.
///
/// Every panic is logged where it happens (`install_panic_hook`). Most are caught on the way (the
/// wallpaper's frame and screen guards turn one into a GPU recovery); one that ends the thread
/// isn't, and `crashed` gets its message before the process exits.
pub fn run_with_big_stack(f: fn() -> i32, crashed: fn(&str)) -> ! {
    install_panic_hook();
    let code = match std::thread::Builder::new().stack_size(64 << 20).spawn(f).expect("main thread").join() {
        Ok(code) => code,
        Err(payload) => {
            let what = panic_text(payload.as_ref());
            log_error!("Deep Field stopped after an internal error: {what}");
            crashed(&what);
            1
        }
    };
    std::process::exit(code);
}

fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(no message)".into())
}

/// Logs each panic with the file and line it happened at, the rate limit keyed by that place, so
/// one repeating every frame can't fill the log. In the windowed processes there's no stderr for
/// Rust's own hook to print to. With RUST_BACKTRACE set, the log line carries the backtrace and
/// Rust's hook prints it as usual. The Customize window installs it too, first thing in `main`.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let at = info.location().map_or_else(|| "?".to_string(), |l| format!("{}:{}", l.file(), l.line()));
        let mut line = format!("panic at {at}: {}", panic_text(info.payload()));
        let backtrace = std::env::var_os("RUST_BACKTRACE").is_some_and(|v| v != "0");
        if backtrace {
            line += &format!("
{}", std::backtrace::Backtrace::force_capture());
            previous(info);
            log::write_file_only(log::Level::Error, &at, &line);
        } else {
            log::write_str(log::Level::Error, &at, &line);
        }
    }));
}

/// Starts this process's log file, with Verbose Logging as the tray menu last left it.
pub fn start_log(process: &str) {
    log::set_verbose(app_state::AppState::load().verbose_logging);
    match log::start(process, true) {
        Ok(_) => log_info!("Deep Field {} started ({process}, {})", env!("DEEPFIELD_VERSION"), std::env::consts::ARCH),
        Err(e) => log_warn!("no log file: {e}"),
    }
}

/// The command line; returns the exit code.
#[cfg(windows)]
pub fn run_cli(args: &[String]) -> i32 {
    cli::run(args)
}

/// Off Windows and Linux only the developer flags build.
#[cfg(not(any(windows, target_os = "linux")))]
pub fn run_cli(args: &[String]) -> i32 {
    if args.is_empty() || args.iter().any(|a| a == "help" || a == "--help") {
        eprint!("{DEV_USAGE}");
        return 0;
    }
    run_dev(args)
}

#[cfg(target_os = "linux")]
const LINUX_USAGE: &str = "\
Deep Field for Linux

  deepfield launch      start the wallpaper (and its tray icon)
  deepfield quit        stop the running wallpaper
  deepfield status      whether it runs, and whether it's paused
  deepfield customize   open the Customize window
  deepfield help dev    the developer flags (--snapshot, --benchmark and the rest)
";

/// On Linux the commands that drive the wallpaper so far, and the developer flags.
#[cfg(target_os = "linux")]
pub fn run_cli(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        None | Some("help" | "--help" | "-h") if args.get(1).is_some_and(|a| a == "dev") => {
            eprint!("{DEV_USAGE}");
            0
        }
        None | Some("help" | "--help" | "-h") => {
            eprint!("{LINUX_USAGE}");
            0
        }
        Some("launch") => {
            if linux::wallpaper_running() {
                println!("Deep Field is already running");
                return 0;
            }
            match linux::start_wallpaper() {
                Ok(()) => {
                    // up once its socket answers, a moment after it starts
                    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
                    while std::time::Instant::now() < deadline {
                        if linux::control::send(&linux::control::Request::Status).is_some() {
                            println!("Deep Field is running");
                            return 0;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                    eprintln!("deepfield: the wallpaper started but doesn't answer yet; see its log");
                    1
                }
                Err(e) => {
                    eprintln!("deepfield: {e}");
                    1
                }
            }
        }
        Some("quit") | Some("--quit") => {
            if linux::wallpaper::quit_running() {
                println!("Deep Field quit");
            } else {
                println!("Deep Field isn't running");
            }
            0
        }
        Some("status") => match linux::control::send(&linux::control::Request::Status) {
            Some(Ok(v)) => {
                println!("running{}{}", if v["paused"] == true { ", paused" } else { "" },
                         if v["onDesktop"] == false { ", not on the desktop" } else { "" });
                0
            }
            Some(Err(e)) => {
                eprintln!("deepfield: {e}");
                1
            }
            None => {
                println!("not running");
                0
            }
        },
        Some("customize") => match linux::start_customize() {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("deepfield: {e}");
                1
            }
        },
        Some(_) => run_dev(args),
    }
}

/// The developer flags (`--snapshot`, `--benchmark` and the rest); returns the exit code.
pub fn run_dev(args: &[String]) -> i32 {
    match capture::run_cli(args) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("deepfield: {e}");
            if e.starts_with("usage") {
                eprint!("{DEV_USAGE}");
            }
            1
        }
    }
}

/// The live wallpaper; errors show in a message box, since it has no console.
#[cfg(windows)]
pub fn run_wallpaper() -> i32 {
    // started by a copy that crashed (`crash`) or stopped on an error (`error_box_and_go`): no
    // log, no single instance
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [flag, arg] = &args[..] {
        if flag == crash::RESTORE_FLAG {
            crash::restore_after(arg.parse().unwrap_or(0));
            return 0;
        }
        if flag == SHOW_ERROR_FLAG {
            error_box(arg);
            return 0;
        }
    }
    start_log("wallpaper");
    if let Err(e) = wallpaper::run() {
        log_error!("{e}");
        app_state::release_wallpaper();
        error_box_and_go(&e);
        return 1;
    }
    0
}

/// `deepfield-wallpaper --show-error TEXT`: the message box of a copy that stopped
/// (`error_box_and_go`).
pub const SHOW_ERROR_FLAG: &str = "--show-error";

/// The most of a message passed to the `SHOW_ERROR_FLAG` helper, in characters: a panic's text
/// can be long, and a command line holds 32,767.
#[cfg(any(windows, test))]
const SHOW_ERROR_MAX: usize = 8_000;

/// `msg` cut to what the helper's command line carries.
#[cfg(any(windows, test))]
fn show_error_text(msg: &str) -> String {
    match msg.char_indices().nth(SHOW_ERROR_MAX) {
        Some((at, _)) => format!("{}...", &msg[..at]),
        None => msg.to_string(),
    }
}

/// Shows `msg` in a message box from a short-lived process of its own, so this one can end at
/// once rather than wait, maybe for hours, on the box. A process waiting there keeps all it
/// holds: the command line's pipe (whose accept thread would answer every request "Deep Field is
/// quitting", so the Customize window's edits pile up unsaved and a copy started meanwhile can't
/// take the pipe), a thread stuck in a driver, the GPU device. Ending the process frees them all
/// at once, which closing each one here couldn't promise. Shown here if the helper can't start.
#[cfg(windows)]
fn error_box_and_go(msg: &str) {
    error_box_aside(msg);
}

/// Shows `msg` in a message box from the wallpaper's `SHOW_ERROR_FLAG` helper and returns at
/// once. For the wallpaper's loop, which draws every frame and answers the command line's pipe:
/// a box of its own would stop both until someone presses OK, so `deepfield launch` and the
/// Customize window would find it not answering. Shown here, waiting, if the helper can't start.
#[cfg(windows)]
pub fn error_box_aside(msg: &str) {
    let helper = std::env::current_exe()
        .and_then(|exe| std::process::Command::new(exe).arg(SHOW_ERROR_FLAG).arg(show_error_text(msg)).spawn());
    if let Err(e) = helper {
        log_warn!("the error message couldn't be shown from a process of its own ({e}); Deep Field waits for it");
        error_box(msg);
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn run_wallpaper() -> i32 {
    eprintln!("deepfield-wallpaper: the live wallpaper runs on Windows and Linux only");
    1
}

/// The live wallpaper on Linux; an error shows in a dialog, since it may have no terminal.
#[cfg(target_os = "linux")]
pub fn run_wallpaper() -> i32 {
    start_log("wallpaper");
    if let Err(e) = linux::wallpaper::run() {
        log_error!("{e}");
        linux::error_box(&e);
        return 1;
    }
    0
}

/// The wallpaper stopped on a panic nothing caught: the desktop picture comes back if a frame was
/// left behind the icons (Explorer would otherwise keep it), and a message says where the log is.
/// The message comes from a helper process and this one ends, so Deep Field can be started again
/// while the message is up.
#[cfg(windows)]
pub fn wallpaper_crashed(what: &str) {
    let restored = wallpaper::take_restore_owed();
    if restored {
        wallpaper::restore_desktop();
    }
    app_state::release_wallpaper();
    let at = log::path().map_or_else(String::new, |p| format!("\n\nThe log, for a bug report, is {}", p.display()));
    let back = if restored { " and put your desktop picture back" } else { "" };
    error_box_and_go(&format!("Deep Field stopped after an internal error{back}.\n\n{what}{at}"));
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn wallpaper_crashed(_what: &str) {}

/// The wallpaper stopped on a panic nothing caught: a message says where the log is. Its windows
/// go with the process, and the desktop's own background shows again.
#[cfg(target_os = "linux")]
pub fn wallpaper_crashed(what: &str) {
    let at = log::path().map_or_else(String::new, |p| format!("\n\nThe log, for a bug report, is {}", p.display()));
    linux::error_box(&format!("Deep Field stopped after an internal error.\n\n{what}{at}"));
}

#[cfg(windows)]
pub fn error_box(msg: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    unsafe {
        MessageBoxW(None, &HSTRING::from(msg), &HSTRING::from("Deep Field"), MB_OK | MB_ICONERROR);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_error_helper_gets_the_message_cut_to_fit_its_command_line() {
        assert_eq!(show_error_text("short"), "short");
        let long = "\u{e9}".repeat(SHOW_ERROR_MAX + 10);
        let cut = show_error_text(&long);
        assert_eq!(cut.chars().count(), SHOW_ERROR_MAX + 3);
        assert!(cut.ends_with("\u{e9}..."));
    }
}
