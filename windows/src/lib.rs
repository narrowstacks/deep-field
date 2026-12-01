//! Deep Field for Windows: animated, pixel-dithered space scenes as the desktop wallpaper.
//! Two executables share this library: `deepfield` (a console program: the command line) and
//! `deepfield-wallpaper` (a windowed program: the live wallpaper and its tray icon), the way the
//! macOS app pairs DeepField.app with its `deepfield` command.

// The scene logic (deepfield-core) and the renderer (deepfield-render) are crates of their own;
// their modules are re-exported here, so `deepfield::config` and `crate::config` read as before.
// Where this crate adds Windows' side to one (app_state, schedule, lock_screen, mobile_export,
// capture), its module re-exports the shared part first.
pub use deepfield_core::{
    astronomy, camera, catalog, color_presets, config, config_store, customization, demo, events, frame, gpu_types, math, palette,
    planets, presets, scene_params, scenes, sky_cover, sky_planets, sliders, star_system, store, transition, tweaks,
};
pub use deepfield_render::{blue_noise, earth_maps, historical_clouds, live_earth_feeds, recovery, renderer, shader, uniform_tap, view};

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
pub mod control_wire;
#[cfg(windows)]
pub mod location;
pub mod lock_screen;
#[cfg(windows)]
pub mod login;
pub mod mobile_export;
pub mod path_list;
pub mod schedule;
#[cfg(windows)]
pub mod tray;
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
      [--uniforms OUT.json]      also the buffers the frame bound, for scripts/parity/compare.py
      [--live-earth-cache]       Live Earth: the last fetched clouds and aurora, not the bundled ones
      [--earth-timelapse N]      Live Earth: its clock runs N times as fast from its moment
  deepfield --fetch-live-earth   fetch Live Earth's cloud map and aurora forecast into the cache
  deepfield --prefetch-history SECONDS --config FILE
                                 fetch real past clouds for a frozen Live Earth moment and after it
  deepfield --benchmark          time frames of a scene  [--scene KIND] [--size WxH] [--frames N]
  deepfield --list-scenes        scene kinds (ported ones marked)
  deepfield --check-shaders      validate the WGSL
";

/// The developer flags (`deepfield help dev`).
pub fn dev_usage() -> &'static str {
    DEV_USAGE
}

/// Runs `f` on a thread with a 64 MB stack and exits with its code. Shader translation recurses
/// deeply on big shaders, past the 1 MB main-thread stack Windows gives.
pub fn run_with_big_stack(f: fn() -> i32) -> ! {
    let code = std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(f)
        .expect("main thread")
        .join()
        .unwrap_or(1);
    std::process::exit(code);
}

/// The command line; returns the exit code.
#[cfg(windows)]
pub fn run_cli(args: &[String]) -> i32 {
    cli::run(args)
}

/// Off Windows only the developer flags build (the commands drive the Windows wallpaper).
#[cfg(not(windows))]
pub fn run_cli(args: &[String]) -> i32 {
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

/// The live wallpaper; errors show in a message box, since it has no console.
#[cfg(windows)]
pub fn run_wallpaper() -> i32 {
    if let Err(e) = wallpaper::run() {
        error_box(&e);
        return 1;
    }
    0
}

#[cfg(not(windows))]
pub fn run_wallpaper() -> i32 {
    eprintln!("deepfield-wallpaper: the live wallpaper runs on Windows only");
    1
}

#[cfg(windows)]
pub fn error_box(msg: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    unsafe {
        MessageBoxW(None, &HSTRING::from(msg), &HSTRING::from("Deep Field"), MB_OK | MB_ICONERROR);
    }
}
