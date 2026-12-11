//! Deep Field's Windows host: the wallpaper's windows behind Explorer's icons, the tray icon, the
//! named pipe the command line and the Customize window reach the wallpaper through, the registry
//! login item, WinSparkle, and what else only Windows has (the lock screen picture through WinRT,
//! the location service, Media Foundation and WIC). `Windows` hands it to the app crate
//! (`crates/app/`, the command line and the programs' entry points) and the Customize window
//! (`crates/customize/`) through `deepfield_desktop::host::Host`; neither calls this crate otherwise.
#![cfg(windows)]

// the core's log_warn! and the other log macros, everywhere in this crate
#[macro_use]
extern crate deepfield_core;

// The scene logic (deepfield-core) and the renderer (deepfield-render) are crates of their own;
// their modules are re-exported here, so `crate::config` reads as before. Where this crate adds
// Windows' side to one (app_state, schedule, lock_screen, mobile_export, location, tray), its
// module re-exports the shared part first.
pub use deepfield_core::{
    astronomy, camera, catalog, color_presets, config, config_store, customization, demo, diagnostics, events, frame, gpu_types, log, math,
    palette,
    planets, presets, scene_params, scenes, sky_cover, sky_planets, sliders, star_system, store, transition, tweaks,
};
pub use deepfield_render::{blue_noise, earth_maps, export_file, historical_clouds, live_earth_feeds, recovery, renderer, shader, uniform_tap, view};

pub mod app_state;
pub mod control;
pub mod crash;
pub mod desktop_picture;
mod host;
pub mod location;
pub mod lock_screen;
pub mod login;
pub mod mobile_export;
mod proxy;
pub mod schedule;
pub mod screens;
pub mod tray;
pub mod tray_theme;
pub mod troubleshooting;
pub mod updater;
pub mod visibility;
pub mod wallpaper;
mod wic;

pub use host::Windows;

/// `deepfield-wallpaper --show-error TEXT`: the message box of a copy that stopped
/// (`error_box_and_go`).
pub const SHOW_ERROR_FLAG: &str = "--show-error";

/// The most of a message passed to the `SHOW_ERROR_FLAG` helper, in characters: a panic's text
/// can be long, and a command line holds 32,767.
const SHOW_ERROR_MAX: usize = 8_000;

/// `msg` cut to what the helper's command line carries.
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
fn error_box_and_go(msg: &str) {
    error_box_aside(msg);
}

/// Shows `msg` in a message box from the wallpaper's `SHOW_ERROR_FLAG` helper and returns at
/// once. For the wallpaper's loop, which draws every frame and answers the command line's pipe:
/// a box of its own would stop both until someone presses OK, so `deepfield launch` and the
/// Customize window would find it not answering. Shown here, waiting, if the helper can't start.
pub fn error_box_aside(msg: &str) {
    let helper = std::env::current_exe()
        .and_then(|exe| std::process::Command::new(exe).arg(SHOW_ERROR_FLAG).arg(show_error_text(msg)).spawn());
    if let Err(e) = helper {
        log_warn!("the error message couldn't be shown from a process of its own ({e}); Deep Field waits for it");
        error_box(msg);
    }
}

/// A message box, waited on.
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
