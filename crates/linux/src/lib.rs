//! Deep Field's Linux host, after the Windows one: the wallpaper's surfaces behind every window
//! (`backend`, with `wayland` and `x11` under it, and `screens`), its loop (`wallpaper`), the tray icon (`tray`), the socket the
//! command line and the Customize window reach it through (`control`), the lock screen picture
//! (`lock_screen`), and ffmpeg for video (`ffmpeg`). What it shares with Windows is
//! `deepfield_desktop`'s; `Linux` hands the rest to the app crate (`crates/app/`) and the Customize
//! window (`crates/customize/`) through `deepfield_desktop::host::Host`.
//!
//! On Wayland it draws through the compositor's wlr-layer-shell protocol (KDE, Sway, Hyprland,
//! niri, COSMIC and the rest); on X11 (Xfce, MATE, Cinnamon and others on Xorg) and on GNOME's
//! Wayland, which has no layer-shell, through a desktop-type X11 window.
//!
//! The three programs share `$XDG_RUNTIME_DIR/DeepField` (`runtime_dir`): the control socket and
//! the lock files that keep one copy of each running.
#![cfg(target_os = "linux")]

// the core's log_warn! and the other log macros, everywhere in this crate
#[macro_use]
extern crate deepfield_core;

// The scene logic and the renderer's modules under the names this crate's modules use them by;
// where this crate adds Linux's side to one (schedule, lock_screen), its module re-exports the
// shared part first.
pub use deepfield_core::{app_state, config, config_store, demo, events, log, presets, transition};
pub use deepfield_render::{renderer, view};

pub mod backend;
pub mod control;
mod kwin;
mod portal;
mod power;
pub mod plasma;
mod ffmpeg;
mod file_type;
mod homebrew;
mod host;
pub mod lock_screen;
pub mod rect;
pub mod schedule;
pub mod screens;
pub mod tray;
mod update;
pub mod visibility;
pub mod wallpaper;
pub mod wayland;
pub mod x11;

use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use deepfield_desktop::frame_loop::frame_rate_choices;
pub use host::Linux;
pub use deepfield_desktop::tray_menu::customize_request_path;

/// Per user and session, open to its owner only: `$XDG_RUNTIME_DIR/DeepField`, or a folder of the
/// user's own under /tmp where the session has no runtime folder.
pub fn runtime_dir() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| std::env::temp_dir().join(format!("deepfield-{}", unsafe { libc::getuid() })));
    let dir = base.join("DeepField");
    if let Err(e) = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir) {
        log_warn!("couldn't make {}: {e}", dir.display());
    }
    // a folder made earlier with looser access, under /tmp, is tightened
    let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    dir
}

/// An advisory lock held for the life of the process (closing the file, however the process ends,
/// lets it go), so a crashed copy never leaves a stale lock behind as a pid file would.
pub struct InstanceLock(#[allow(dead_code)] File);

impl InstanceLock {
    /// The lock named `name`, or None when another process holds it.
    pub fn claim(name: &str) -> Option<InstanceLock> {
        let file = open_lock(name)?;
        (unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0).then_some(InstanceLock(file))
    }

    /// Whether another process holds the lock `name`.
    pub fn held(name: &str) -> bool {
        let Some(file) = open_lock(name) else { return false };
        // a shared lock is refused only while someone holds it exclusively; ours goes with the file
        unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_SH | libc::LOCK_NB) != 0 }
    }
}

fn open_lock(name: &str) -> Option<File> {
    let path = runtime_dir().join(name);
    std::fs::OpenOptions::new().create(true).truncate(false).read(true).write(true).open(&path)
        .map_err(|e| log_warn!("couldn't open {}: {e}", path.display()))
        .ok()
}

/// The wallpaper's lock file.
pub const WALLPAPER_LOCK: &str = "wallpaper.lock";
/// The Customize window's.
pub const SETTINGS_LOCK: &str = "settings.lock";

/// Whether the wallpaper process is running, even with nothing on the desktop.
pub fn wallpaper_running() -> bool {
    InstanceLock::held(WALLPAPER_LOCK)
}

/// Rouses the wallpaper's loop from its wait, from any thread: a byte on a socket pair whose other
/// end the loop polls along with the X connection.
#[derive(Clone)]
pub struct Waker(Arc<UnixStream>);

/// The loop's end of a `Waker`.
pub struct WakeReceiver(UnixStream);

pub fn waker() -> std::io::Result<(Waker, WakeReceiver)> {
    let (tx, rx) = UnixStream::pair()?;
    tx.set_nonblocking(true)?;
    rx.set_nonblocking(true)?;
    Ok((Waker(Arc::new(tx)), WakeReceiver(rx)))
}

impl Waker {
    /// The socket's descriptor, for a signal handler, which can only write to it.
    pub fn raw_fd(&self) -> i32 {
        self.0.as_raw_fd()
    }

    pub fn wake(&self) {
        // a full buffer already holds a wake the loop hasn't read
        let _ = (&*self.0).write(&[1]);
    }
}

impl WakeReceiver {
    pub fn fd(&self) -> i32 {
        self.0.as_raw_fd()
    }

    /// Reads every wake sent so far; whether there were any.
    pub fn drain(&self) -> bool {
        let mut buf = [0u8; 64];
        let mut any = false;
        while let Ok(n) = (&self.0).read(&mut buf) {
            if n == 0 {
                break;
            }
            any = true;
        }
        any
    }
}

/// One of the app's programs: beside this one, or in the other workspace's target folder while
/// developing (`deepfield_desktop::login::sibling_exe`).
pub fn program(name: &str) -> Option<PathBuf> {
    deepfield_desktop::login::sibling_exe(name)
}

/// Starts a long-lived program on its own: no terminal handles, and in a session of its own, so
/// closing the terminal that ran `deepfield launch` doesn't take it down.
pub fn spawn_detached(exe: &Path, args: &[&str]) -> std::io::Result<()> {
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    let mut cmd = std::process::Command::new(exe);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    // reaped by a thread, so no zombie is left behind while this process runs on
    let mut child = cmd.spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Opens a file or folder with the desktop's default app.
pub fn open(path: &Path) {
    if let Err(e) = spawn_detached(Path::new("xdg-open"), &[&path.to_string_lossy()]) {
        log_warn!("couldn't open {}: {e}", path.display());
    }
}

/// Shows a file selected in its folder, through the file manager's D-Bus interface where there is
/// one (Nautilus, Dolphin, Nemo and the rest take it), else just the folder.
pub fn reveal(path: &Path) {
    let uri = file_uri(path);
    let shown = std::process::Command::new("dbus-send")
        .args(["--session", "--print-reply", "--dest=org.freedesktop.FileManager1", "/org/freedesktop/FileManager1",
               "org.freedesktop.FileManager1.ShowItems"])
        .arg(format!("array:string:{uri}"))
        .arg("string:")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !shown {
        open(path.parent().unwrap_or(path));
    }
}

/// A local path as a file:// URI, with the characters a URI can't hold percent-encoded.
pub fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for b in path.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            uri.push(b as char);
        } else {
            uri.push_str(&format!("%{b:02X}"));
        }
    }
    uri
}

/// Shows an error in a dialog of its own (zenity, kdialog or xmessage, whichever the desktop has),
/// from a process of its own, so the caller isn't held up while it is open. Logged either way.
pub fn error_box(msg: &str) {
    let tries: [(&str, Vec<String>); 3] = [
        ("zenity", vec!["--error".into(), "--title=Deep Field".into(), "--no-markup".into(), format!("--text={msg}")]),
        ("kdialog", vec!["--title".into(), "Deep Field".into(), "--error".into(), msg.into()]),
        ("xmessage", vec!["-center".into(), msg.into()]),
    ];
    for (program, args) in tries {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        if spawn_detached(Path::new(program), &args).is_ok() {
            return;
        }
    }
    eprintln!("Deep Field: {msg}");
}

/// Starts the wallpaper (`deepfield-wallpaper`, beside this program or in the dev target folder).
pub fn start_wallpaper() -> Result<(), String> {
    let exe = program("deepfield-wallpaper").ok_or(deepfield_core::text::text("host-linux-wallpaper-missing"))?;
    spawn_detached(&exe, &[]).map_err(|e| deepfield_core::tr!("host-couldnt-start", program = &exe.display().to_string(), error = &e.to_string()))
}

/// Opens the Customize window (`deepfield-settings`). A second launch only brings the open window
/// forward.
pub fn start_customize() -> Result<(), String> {
    let exe = program("deepfield-settings").ok_or(deepfield_core::text::text("host-linux-customize-missing"))?;
    spawn_detached(&exe, &[]).map_err(|e| deepfield_core::tr!("host-couldnt-open", program = &exe.display().to_string(), error = &e.to_string()))
}

/// `start_customize`, with a failure shown rather than returned.
pub fn open_customize() {
    if let Err(e) = start_customize() {
        log_warn!("{e}");
        error_box(&e);
    }
}

/// Opens the Customize window with one of its dialogs, its Schedule section or the welcome guide.
pub fn request_customize(request: &str) {
    deepfield_desktop::tray_menu::write_customize_request(request);
    open_customize();
}

// MARK: starting at login

/// The XDG autostart entry that starts the wallpaper at login (the Windows Run key).
fn autostart_path() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(config.join("autostart").join("deepfield.desktop"))
}

/// The command the autostart entry runs, if there is one.
pub fn login_item() -> Option<String> {
    let text = std::fs::read_to_string(autostart_path()?).ok()?;
    let hidden = text.lines().any(|l| l.trim() == "Hidden=true");
    if hidden {
        return None;
    }
    text.lines().find_map(|l| l.strip_prefix("Exec=")).map(str::to_string)
}

/// Adds or removes the autostart entry that starts the wallpaper at login.
pub fn set_login_item(on: bool) -> Result<(), String> {
    let path = autostart_path().ok_or(deepfield_core::text::text("host-linux-no-autostart-folder"))?;
    if !on {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("couldn't remove {}: {e}", path.display())),
            _ => Ok(()),
        };
    }
    let exe = program("deepfield-wallpaper").ok_or(deepfield_core::text::text("host-linux-wallpaper-missing"))?;
    // a Homebrew copy's own folder goes with the next upgrade; its link in Homebrew's bin stays
    let exe = homebrew::lasting_path(&exe);
    // the Exec key quotes a path with spaces; backslashes and quotes inside are escaped
    let quoted = format!("\"{}\"", exe.display().to_string().replace('\\', "\\\\").replace('"', "\\\""));
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=Deep Field\nComment=Animated space scenes as the desktop wallpaper\n\
         Exec={quoted}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
    );
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("couldn't make {}: {e}", dir.display()))?;
    }
    std::fs::write(&path, entry).map_err(|e| format!("couldn't write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_becomes_a_file_uri_with_its_odd_characters_encoded() {
        assert_eq!(file_uri(Path::new("/home/a/My Pictures/x#1.png")), "file:///home/a/My%20Pictures/x%231.png");
    }
}
