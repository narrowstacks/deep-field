//! The desktop shell's platform-free half, shared by the Windows host (`windows/`) and the Linux
//! one to come: the command line's line to the running wallpaper, the frame loop's pieces and the
//! schedule runner, when the wallpaper's windows and renderer are made again (`recovery`), the
//! lock screen still, the tray menu, the `render` command's frames and encoders, the location
//! provider, the login and PATH helpers, restarting worker threads after a panic and the record
//! that tells a crash at the next launch. Each platform supplies what only it can do through a
//! small trait or function (the pipe or socket, the windows and their surfaces, the lock screen
//! picture, the MP4 encoder, the location service), so this crate builds and tests on every
//! platform.

// the core's log_warn! and the other log macros
#[macro_use]
extern crate deepfield_core;

pub mod control;
pub mod frame_loop;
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
