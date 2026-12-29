//! `Linux`: what the app crate and the Customize window ask of Linux, through
//! `deepfield_desktop::host::Host`. Most of it forwards to this crate's modules; the Customize
//! window's own needs (its single instance, the Save dialog, the user's folders and first weekday)
//! are here, through the desktop's own helpers (zenity or kdialog, xdg-user-dir, locale).

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use deepfield_core::cli::{ParsedArgs, Platform};
use deepfield_core::schedule::LocalCalendar;
use deepfield_desktop::control::{Request, Sending, Sent};
use deepfield_desktop::host::{Host, CUSTOMIZE_TITLES};
use deepfield_desktop::mp4::{Codec, Mp4Writer};

use crate::{backend, control, x11, InstanceLock};

/// Deep Field's Linux side.
pub struct Linux;

impl Host for Linux {
    fn platform(&self) -> Platform {
        Platform::Linux
    }

    fn send(&self, req: &Request) -> Sent {
        control::send(req)
    }

    fn send_in_background(&self, req: Request, limit: Duration) -> Sending {
        control::send_in_background(req, limit)
    }

    /// The wallpaper's lock file, which it holds from its first moment.
    fn wallpaper_running(&self) -> bool {
        crate::wallpaper_running()
    }

    fn start_wallpaper(&self) -> Result<(), String> {
        crate::start_wallpaper()
    }

    fn start_customize(&self) -> Result<(), String> {
        crate::start_customize()
    }

    /// The XDG autostart entry's command.
    fn login_item(&self) -> Option<String> {
        crate::login_item()
    }

    fn set_login_item(&self, on: bool) -> Result<(), String> {
        crate::set_login_item(on)
    }

    fn run_command(&self, name: &str, args: &[String]) -> Option<Result<(), String>> {
        (name == "install").then(|| install(args))
    }

    fn no_gpu_hint(&self) -> Option<String> {
        Some(no_gpu_hint())
    }

    fn open(&self, path: &Path) {
        crate::open(path);
    }

    fn reveal(&self, path: &Path) {
        crate::reveal(path);
    }

    /// A dialog of its own process (zenity, kdialog or xmessage), which outlives this one.
    fn error_box(&self, msg: &str) {
        crate::error_box(msg);
    }

    /// The desktop portal's Save dialog, else zenity's (or kdialog's). Each asks before
    /// replacing a file.
    fn save_dialog(&self, _owner: isize, dir: &Path, suggested: &str, label: &str, ext: &str)
                   -> Result<Option<PathBuf>, String> {
        match crate::portal::file_dialog(label, dir, label, &[ext], crate::portal::Ask::Save { suggested }) {
            Ok(picked) => {
                return Ok(picked.and_then(|p| p.into_iter().next()).map(|mut path| {
                    if path.extension().is_none() {
                        path.set_extension(ext);
                    }
                    path
                }))
            }
            Err(e) => log_info!("no portal Save dialog ({e}); trying zenity and kdialog"),
        }
        let start = dir.join(suggested);
        let zenity = std::process::Command::new("zenity")
            .args(["--file-selection", "--save", "--confirm-overwrite", "--title=Save"])
            .arg(format!("--filename={}", start.display()))
            .arg(format!("--file-filter={label} | *.{ext}"))
            .output();
        let out = match zenity {
            Ok(out) => out,
            Err(_) => std::process::Command::new("kdialog")
                .args(["--getsavefilename"])
                .arg(&start)
                .arg(format!("*.{ext}|{label}"))
                .output()
                .map_err(|_| deepfield_core::text::text("host-linux-no-save-dialog").to_string())?,
        };
        // both exit 1 when cancelled
        if !out.status.success() {
            return Ok(None);
        }
        let picked = String::from_utf8_lossy(&out.stdout).trim_end_matches('\n').to_string();
        if picked.is_empty() {
            return Ok(None);
        }
        let mut path = PathBuf::from(picked);
        if path.extension().is_none() {
            path.set_extension(ext);
        }
        Ok(Some(path))
    }

    /// The desktop portal's Open dialog with a file type filter, which GPUI's can't set, else
    /// zenity's (or kdialog's). Err with none of them, and Customize uses GPUI's.
    fn open_dialog(&self, _owner: isize, dir: &Path, label: &str, exts: &[&str], multiple: bool)
                   -> Result<Option<Vec<PathBuf>>, String> {
        match crate::portal::file_dialog(label, dir, label, exts, crate::portal::Ask::Open { multiple }) {
            Ok(picked) => return Ok(picked),
            Err(e) => log_info!("no portal Open dialog ({e}); trying zenity and kdialog"),
        }
        let globs: Vec<String> = exts.iter().map(|e| format!("*.{e}")).collect();
        // zenity takes a trailing slash as "start in this folder"
        let start = format!("{}/", dir.display());
        let mut zenity = std::process::Command::new("zenity");
        zenity.args(["--file-selection", "--separator=\n"]).arg(format!("--filename={start}"))
            .arg(format!("--file-filter={label} | {}", globs.join(" ")));
        if multiple {
            zenity.arg("--multiple");
        }
        let out = match zenity.output() {
            Ok(out) => out,
            Err(_) => {
                let mut kdialog = std::process::Command::new("kdialog");
                kdialog.arg("--getopenfilename").arg(dir).arg(format!("{}|{label}", globs.join(" ")));
                if multiple {
                    kdialog.args(["--multiple", "--separate-output"]);
                }
                kdialog.output().map_err(|_| "neither zenity nor kdialog is installed".to_string())?
            }
        };
        // both exit 1 when cancelled
        if !out.status.success() {
            return Ok(None);
        }
        let paths: Vec<PathBuf> =
            String::from_utf8_lossy(&out.stdout).lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect();
        Ok((!paths.is_empty()).then_some(paths))
    }

    fn documents_dir(&self) -> PathBuf {
        user_dir("DOCUMENTS", "Documents")
    }

    fn pictures_dir(&self) -> PathBuf {
        user_dir("PICTURES", "Pictures")
    }

    fn calendar(&self) -> &dyn LocalCalendar {
        &crate::schedule::SystemCalendar
    }

    fn local_time_string(&self, t: f64) -> String {
        crate::schedule::local_time_string(t)
    }

    fn time_of_day(&self, minute: i64) -> String {
        crate::schedule::time_of_day(minute)
    }

    /// The locale's first day of the week, as glibc's `locale first_weekday` gives it: counted
    /// from 1 = Sunday (its usual week-1stday), as the schedule counts too.
    fn first_weekday(&self) -> i64 {
        std::process::Command::new("locale").arg("first_weekday").output().ok()
            .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<i64>().ok())
            .filter(|d| (1..=7).contains(d))
            .unwrap_or(1)
    }

    fn display_size(&self) -> Option<(u32, u32)> {
        backend::primary_size()
    }

    fn display_rates(&self) -> Vec<i64> {
        backend::display_rates()
    }

    fn monitor_aspects(&self) -> Vec<f64> {
        let a = backend::monitor_aspects();
        if a.is_empty() { vec![16.0 / 9.0] } else { a }
    }

    fn reduce_motion(&self) -> bool {
        reduce_motion()
    }

    fn open_mp4(&self, path: &Path, width: u32, height: u32, fps: u32, bit_rate: u32, codec: Codec)
                -> Result<Box<dyn Mp4Writer>, String> {
        crate::ffmpeg::open_mp4(path, width, height, fps, bit_rate, codec)
    }

    fn write_image(&self, path: &Path, ext: &str, size: (u32, u32), rgba: &[u8]) -> Result<(), String> {
        crate::ffmpeg::write_image(path, ext, size, rgba)
    }

    /// A lock file held for the life of the process; another copy's window is brought forward.
    fn claim_customize(&self) -> bool {
        static LOCK: OnceLock<InstanceLock> = OnceLock::new();
        match InstanceLock::claim(crate::SETTINGS_LOCK) {
            Some(lock) => {
                let _ = LOCK.set(lock);
                true
            }
            None => {
                x11::activate_titled(&CUSTOMIZE_TITLES);
                false
            }
        }
    }

    /// Asked of the window manager, at most a few times a second, since it is a round trip to it.
    fn customize_minimized(&self) -> bool {
        static LAST: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, hidden)) = *last {
            if at.elapsed() < Duration::from_millis(250) {
                return hidden;
            }
        }
        let hidden = x11::titled_hidden(&CUSTOMIZE_TITLES);
        *last = Some((Instant::now(), hidden));
        hidden
    }

    /// Without the libraries' exit handlers: NVIDIA's libGLX can wait forever in its own, and the
    /// process, with no window left, would keep the instance lock, so Customize couldn't open again.
    fn end_customize(&self) -> ! {
        unsafe { libc::_exit(0) }
    }

    fn run_wallpaper(&self) -> Result<(), String> {
        // off the wallpaper's own start: it may run the desktop's cache tools
        std::thread::spawn(crate::file_type::register);
        crate::wallpaper::run()
    }

    /// Its windows go with the process, and the desktop's own background shows again.
    fn wallpaper_crashed(&self, what: &str) {
        crate::error_box(&format!("{}\n\n{what}{}", deepfield_core::text::text("host-crashed"), deepfield_desktop::host::log_note()));
    }
}

/// An XDG user folder (`xdg-user-dir`), else the usual name under HOME.
fn user_dir(key: &str, fallback: &str) -> PathBuf {
    let asked = std::process::Command::new("xdg-user-dir").arg(key).output().ok()
        .filter(|o| o.status.success())
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
        .filter(|p| p.is_absolute());
    asked.unwrap_or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(fallback)).unwrap_or_default())
}

/// `deepfield install`: a link to this program in ~/.local/bin, the folder the XDG base directory
/// spec names for a user's own programs, which most distributions put on the PATH once it exists.
fn install(args: &[String]) -> Result<(), String> {
    let a = ParsedArgs::new(args, &["--dir"], &["--remove"])?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = match a.value("--dir") {
        Some(d) => PathBuf::from(d),
        None => std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/bin")).ok_or("HOME isn't set")?,
    };
    let link = dir.join("deepfield");
    let ours = |p: &Path| std::fs::read_link(p).is_ok_and(|to| to == exe);
    if a.has("--remove") {
        if !ours(&link) {
            println!("{} isn't a link to this copy", link.display());
            return Ok(());
        }
        std::fs::remove_file(&link).map_err(|e| format!("couldn't remove {}: {e}", link.display()))?;
        println!("Removed {}", link.display());
        return Ok(());
    }
    if ours(&link) {
        println!("{} already links to this copy", link.display());
    } else {
        // a link of ours to another copy is replaced; anything else is left alone
        if link.symlink_metadata().is_ok() {
            let theirs = std::fs::read_link(&link).is_ok_and(|to| to.file_name().is_some_and(|n| n == "deepfield"));
            if !theirs {
                return Err(format!("{} is already there and isn't a link to Deep Field; move it, or pick another --dir",
                                   link.display()));
            }
            std::fs::remove_file(&link).map_err(|e| format!("couldn't replace {}: {e}", link.display()))?;
        }
        std::fs::create_dir_all(&dir).map_err(|e| format!("couldn't make {}: {e}", dir.display()))?;
        std::os::unix::fs::symlink(&exe, &link).map_err(|e| format!("couldn't link {}: {e}", link.display()))?;
        println!("Linked {} to {}", link.display(), exe.display());
    }
    let on_path = std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d == dir));
    if !on_path {
        println!("note: {} isn't on your PATH yet; log out and in again, or add it in your shell's profile", dir.display());
    }
    println!("Shell completion: `deepfield completion --help`");
    Ok(())
}

/// GNOME's Reduce Animation (Settings > Accessibility), which GNOME and the desktops built on its
/// settings (Budgie, Cinnamon, Pantheon) keep as `org.gnome.desktop.interface enable-animations`.
/// Another desktop, or no `gsettings`, reads as off. `gsettings` is a process start, so the answer
/// is kept for a few seconds: the wallpaper asks each second.
pub(crate) fn reduce_motion() -> bool {
    static LAST: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, on)) = *last {
        if at.elapsed() < Duration::from_secs(5) {
            return on;
        }
    }
    let on = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "enable-animations"])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .is_some_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "false");
    *last = Some((Instant::now(), on));
    on
}

/// Linux draws through Vulkan, so a machine without a Vulkan driver has no GPU for it. The OpenGL
/// line is true because wgpu's `gles` feature is on (its default); OpenGL isn't tested, so it is
/// offered as a last resort.
fn no_gpu_hint() -> String {
    deepfield_core::tr!("host-linux-no-gpu", docs = "https://github.com/narrowstacks/deep-field/blob/main/crates/linux/README.md")
}

#[cfg(test)]
mod no_gpu_tests {
    use super::no_gpu_hint;

    #[test]
    fn the_hint_names_the_packages_and_the_docs() {
        for want in ["mesa-vulkan-drivers", "vulkan-radeon", "vulkan-intel", "NVIDIA", "WGPU_BACKEND=gl", "crates/linux/README.md"] {
            assert!(no_gpu_hint().contains(want), "{want}");
        }
        assert!(!no_gpu_hint().contains('\u{2014}'));
    }
}
