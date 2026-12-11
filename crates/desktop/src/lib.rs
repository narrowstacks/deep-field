//! The desktop shell's platform-free half, shared by the Windows host (`crates/windows/`) and the Linux
//! one (`crates/linux/`): what each of them supplies (`host`), the command line's line to the running
//! wallpaper, the frame loop's pieces, what the wallpaper's loop does about a tray click, a request
//! or a settings file changing (`wallpaper_loop`), when the wallpaper's windows and renderer are
//! made again (`recovery`), the lock screen still, the tray menu, the `render` command's frames and
//! encoders, the location provider, the login and PATH helpers, restarting worker threads after a
//! panic and the record that tells a crash at the next launch. Inside its own wallpaper a host
//! supplies the rest through small traits of these modules (the windows and their surfaces, the
//! lock screen picture, the location service), so this crate builds and tests on every platform.

// the core's log_warn! and the other log macros
#[macro_use]
extern crate deepfield_core;

pub mod appcast;
pub mod control;
pub mod frame_loop;
pub mod host;
pub mod location;
pub mod lock_screen;
pub mod login;
pub mod mp4;
pub mod path_list;
pub mod recovery;
pub mod render;
pub mod supervise;
pub mod tray_menu;
pub mod unclean_exit;
pub mod update_check;
pub mod wallpaper_loop;

/// The app's version (the repo's VERSION file).
pub fn version() -> &'static str {
    env!("DEEPFIELD_VERSION")
}
