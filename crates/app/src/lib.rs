//! Deep Field on the desktop, without the platform: the command line (`cli`), the developer flags
//! (`capture`), the phone export's movie, logging and panic setup, and the entry points of the two
//! programs this crate builds, `deepfield` (a console program: the command line) and
//! `deepfield-wallpaper` (a windowed program: the live wallpaper and its tray icon), the way the
//! macOS app pairs DeepField.app with its `deepfield` command. The Customize window
//! (`crates/customize/`) builds on it too.
//!
//! What only the platform can do goes through `host()`: the Windows host (`crates/windows/`) or the
//! Linux one (`crates/linux/`), picked by target, and on other platforms (macOS) a stand-in with nothing
//! to run, where only the developer flags work.

// the core's log_warn! and the other log macros, everywhere in this crate
#[macro_use]
extern crate deepfield_core;

// The scene logic (deepfield-core) and the renderer (deepfield-render) are crates of their own;
// their modules are re-exported here, so `deepfield::config` and `crate::config` read as before.
// The desktop shell's platform-free half (control protocol, frame loop pieces, schedule runner,
// lock screen still, tray menu, render command, location provider) is deepfield-desktop.
pub use deepfield_core::{
    app_state, astronomy, camera, catalog, color_presets, config, config_store, customization, demo, diagnostics, events, frame,
    gpu_types, log, math, motion, palette, planets, presets, scene_params, scenes, schedule, sky_cover, sky_planets, sliders, star_system,
    store, transition, tweaks,
};
pub use deepfield_desktop::{location, lock_screen};
pub use deepfield_render::{blue_noise, earth_maps, export_file, historical_clouds, live_earth_feeds, recovery, renderer, shader, uniform_tap, view};

pub mod capture;
pub mod cli;
pub mod mobile_export;
/// The requests and their framing, under the name the Customize window knows them by.
pub use deepfield_desktop::control as control_wire;
pub use deepfield_desktop::frame_loop::frame_rate_choices;
pub use deepfield_desktop::host::{Fonts, Host, CUSTOMIZE_TITLE, WELCOME_TITLE};
pub use deepfield_desktop::tray_menu::customize_request_path;

// MARK: the host

#[cfg(windows)]
static HOST: deepfield_windows::Windows = deepfield_windows::Windows;

#[cfg(target_os = "linux")]
static HOST: deepfield_linux::Linux = deepfield_linux::Linux;

/// Off Windows and Linux: nothing to run, so only the developer flags work.
#[cfg(not(any(windows, target_os = "linux")))]
struct Elsewhere;

#[cfg(not(any(windows, target_os = "linux")))]
impl Host for Elsewhere {
    fn platform(&self) -> deepfield_core::cli::Platform {
        deepfield_core::cli::Platform::Linux
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
static HOST: Elsewhere = Elsewhere;

/// What only the platform can do.
pub fn host() -> &'static dyn Host {
    &HOST
}

/// Whether this platform runs the wallpaper and the command line's commands; elsewhere only the
/// developer flags do.
const COMMANDS: bool = cfg!(any(windows, target_os = "linux"));

const DEV_USAGE: &str = "\
Deep Field: developer flags (`deepfield help` lists the commands)

  deepfield --snapshot OUT.png   render one frame to a PNG
      [--scene KIND] [--size WxH] [--time SECONDS] [--defaults | --config FILE]
      [--preset NAME|FILE]       a saved preset, palette, scene color preset or .deepfield file
      [--transition-from SCENE:PROGRESS[:STYLE]]
                                 a frame partway (0 to 1) through a schedule transition from SCENE
      [--no-events] [--demo NAME:START,...]
      [--reduce-motion]          as drawn with the system's reduce motion on (no flashes or twinkles)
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
    if let Some(hint) = host().no_gpu_hint() {
        deepfield_render::no_gpu::set_hint(hint);
    }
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
        Ok(_) => log_info!("Deep Field {} started ({process}, {})", deepfield_desktop::version(), std::env::consts::ARCH),
        Err(e) => log_warn!("no log file: {e}"),
    }
}

/// Lets Live Earth's downloads follow the system's proxy. Every entry point that can download
/// (the command line and its dev flags, the wallpaper, Customize's previews) calls it first.
pub fn use_system_proxy() {
    deepfield_render::http::set_system_proxy_resolver(|| host().system_proxy());
}

/// The command line; returns the exit code.
pub fn run_cli(args: &[String]) -> i32 {
    use_system_proxy();
    if COMMANDS {
        return cli::run(args);
    }
    if args.is_empty() || args.iter().any(|a| a == "help" || a == "--help") {
        eprint!("{DEV_USAGE}");
        return 0;
    }
    run_dev(args)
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

/// The live wallpaper; an error shows in a dialog, since it may have no console.
pub fn run_wallpaper() -> i32 {
    use_system_proxy();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = host().wallpaper_helper(&args) {
        return code;
    }
    if !COMMANDS {
        eprintln!("deepfield-wallpaper: the live wallpaper runs on Windows and Linux only");
        return 1;
    }
    start_log("wallpaper");
    if let Err(e) = host().run_wallpaper() {
        log_error!("{e}");
        host().wallpaper_failed(&e);
        return 1;
    }
    0
}

/// The wallpaper stopped on a panic nothing caught.
pub fn wallpaper_crashed(what: &str) {
    host().wallpaper_crashed(what);
}
