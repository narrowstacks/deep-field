//! The desktop shell's platform-free half, shared by the Windows host (`windows/`) and the Linux
//! one to come: the command line's line to the running wallpaper, the `render` command's frames
//! and encoders, the location provider and the login and PATH helpers. Each platform supplies
//! what only it can do through a small trait or function (the pipe or socket, the MP4 encoder, the
//! location service), so this crate builds and tests on every platform.

// the core's log_warn! and the other log macros
#[macro_use]
extern crate deepfield_core;

pub mod control;
pub mod location;
pub mod login;
pub mod mp4;
pub mod path_list;
pub mod render;
