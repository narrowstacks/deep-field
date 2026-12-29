//! What each desktop platform supplies, in one place: the app crate (`crates/app/`, the command line,
//! the developer flags and the programs' entry points) and the Customize window (`crates/customize/`)
//! reach Windows or Linux only through `Host`, and each host crate (`crates/windows/`, `crates/linux/`)
//! implements it and nothing else they call. The defaults are the answers of a platform with no
//! wallpaper to run (the developer flags on a Mac), so a host leaves out only what it can't do.

use std::path::{Path, PathBuf};
use std::time::Duration;

use deepfield_core::cli::Platform;
use deepfield_core::config::WallpaperConfig;
use deepfield_core::schedule::{FixedOffset, LocalCalendar};

use crate::control::{Request, Sending, Sent};
use crate::mp4::{Codec, Mp4Writer};

/// The Customize window's title, which the hosts find it by (GPUI doesn't hand out its handle).
pub const CUSTOMIZE_TITLE: &str = "Customize Deep Field";
/// The same window's title while it shows the welcome guide.
pub const WELCOME_TITLE: &str = "Welcome to Deep Field";
/// Either of them.
pub const CUSTOMIZE_TITLES: [&str; 2] = [CUSTOMIZE_TITLE, WELCOME_TITLE];

/// The Customize window's text, its small monospaced headers, and the symbols the welcome guide's
/// looks use.
#[derive(Clone, Copy, Debug)]
pub struct Fonts {
    pub ui: &'static str,
    pub mono: &'static str,
    pub symbols: &'static str,
}

pub trait Host: Sync {
    /// Which platform's commands, help and paths the command line uses.
    fn platform(&self) -> Platform;

    /// The home folder, for `~` in paths.
    fn home(&self) -> PathBuf {
        std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
    }

    // MARK: the running wallpaper

    /// The wallpaper's reply to `req` over the platform's pipe or socket, or None when it isn't
    /// running.
    fn send(&self, _req: &Request) -> Sent {
        None
    }

    /// `send` from a thread of its own, answered within `limit`.
    fn send_in_background(&self, _req: Request, _limit: Duration) -> Sending {
        Sending::answered(None)
    }

    /// Whether the wallpaper process is running, even before it answers or with nothing on the
    /// desktop (its mutex or lock file, there from its first moment).
    fn wallpaper_running(&self) -> bool {
        false
    }

    /// Whether the wallpaper answers. `launch` asks `wallpaper_running` instead.
    fn is_answering(&self) -> bool {
        matches!(self.send(&Request::Status), Some(Ok(_)))
    }

    /// The running wallpaper's settings (they may not be saved yet), or None when it isn't running.
    fn live_config(&self) -> Option<WallpaperConfig> {
        let v = self.send(&Request::Config)?.ok()?;
        serde_json::from_value(v.get("config")?.clone()).ok()
    }

    /// Asks a copy that doesn't answer the control line to quit (an older version, from before
    /// it had one); whether there was one.
    fn quit_unanswering(&self) -> bool {
        false
    }

    // MARK: the other programs

    /// Starts the wallpaper (it puts the tray icon up) without waiting for it.
    fn start_wallpaper(&self) -> Result<(), String> {
        Err("the live wallpaper runs on Windows and Linux only".into())
    }

    /// Opens the Customize window, a program of its own; a second launch only brings the open
    /// one forward.
    fn start_customize(&self) -> Result<(), String> {
        Err("the Customize window here is the app's own".into())
    }

    /// Closes the Customize window, as quitting closes it on the Mac.
    fn close_customize(&self) {}

    /// The command that starts the wallpaper at login, if there is one.
    fn login_item(&self) -> Option<String> {
        None
    }

    /// Adds or removes what starts the wallpaper at login.
    fn set_login_item(&self, _on: bool) -> Result<(), String> {
        Err("starting at login isn't supported here yet".into())
    }

    /// A command only this platform has, or one it runs its own way (`install`, `lock-screen`):
    /// None when it leaves `name` to the shared commands.
    fn run_command(&self, _name: &str, _args: &[String]) -> Option<Result<(), String>> {
        None
    }

    /// What to tell someone whose machine has no GPU driver the renderer can use: what to install
    /// and where the docs are. Added to the renderer's "no GPU adapter" error.
    fn no_gpu_hint(&self) -> Option<String> {
        None
    }

    // MARK: files, dialogs and the user's locale

    /// Opens a file with its default app, or a folder in the file manager.
    fn open(&self, _path: &Path) {}

    /// Shows a file selected in its folder.
    fn reveal(&self, path: &Path) {
        self.open(path.parent().unwrap_or(path));
    }

    /// Opens a text file for editing.
    fn edit_text(&self, path: &Path) {
        self.open(path);
    }

    /// Shows an error that must be seen, in a dialog where there's no terminal.
    fn error_box(&self, msg: &str) {
        eprintln!("Deep Field: {msg}");
    }

    /// Asks where to save one file type (`ext` without the dot, `label` its name in the type
    /// list), over the window `owner` (its native handle, 0 for none); Ok(None) when the user
    /// cancels. Blocks until the dialog closes, so it runs on a thread of its own.
    fn save_dialog(&self, _owner: isize, _dir: &Path, _suggested: &str, _label: &str, _ext: &str)
                   -> Result<Option<PathBuf>, String> {
        Err("there is no Save dialog on this system".into())
    }

    /// Asks for files of some types (`exts` without the dot, `label` their name in the type
    /// list) to open, over the window `owner`; one, or several with `multiple`. Ok(None) when the
    /// user cancels. Blocks until the dialog closes, so it runs on a thread of its own. Err when
    /// the system has no such dialog, and the caller falls back to GPUI's, which shows every file.
    fn open_dialog(&self, _owner: isize, _dir: &Path, _label: &str, _exts: &[&str], _multiple: bool)
                   -> Result<Option<Vec<PathBuf>>, String> {
        Err("there is no Open dialog on this system".into())
    }

    /// Where an exported preset is offered to go.
    fn documents_dir(&self) -> PathBuf {
        self.home().join("Documents")
    }

    /// Where a phone still or loop is offered to go.
    fn pictures_dir(&self) -> PathBuf {
        self.home().join("Pictures")
    }

    /// The system's time zone and the user's time and date formats, which the schedule runs on.
    fn calendar(&self) -> &dyn LocalCalendar {
        &UTC
    }

    /// A moment (Swift reference seconds) as a time of day in the user's own format, "9:41 PM".
    fn local_time_string(&self, t: f64) -> String {
        self.calendar().describe(t, t)
    }

    /// `minute` after midnight in the user's own time format ("9:05 AM", "09:05").
    fn time_of_day(&self, minute: i64) -> String {
        format!("{}:{:02}", minute / 60, minute % 60)
    }

    /// Day `i` (0 = Sunday)'s shortest and full names in the user's locale, when it has them.
    fn weekday_name(&self, _i: usize) -> (Option<String>, Option<String>) {
        (None, None)
    }

    /// The first day of the week in the user's locale, as the schedule counts days (1 = Sunday).
    fn first_weekday(&self) -> i64 {
        1
    }

    /// Today as a phone's Lock Screen writes it above the time, "Thursday, November 26", in the
    /// user's language; None leaves it to the Customize window's own English.
    fn lock_screen_date(&self) -> Option<String> {
        None
    }

    fn fonts(&self) -> Fonts {
        Fonts { ui: "Noto Sans", mono: "Noto Sans Mono", symbols: "Noto Sans Symbols2" }
    }

    // MARK: displays

    /// The main display's size in pixels, which DPI scaling doesn't touch.
    fn display_size(&self) -> Option<(u32, u32)> {
        None
    }

    /// Each display's refresh rate, for the frame rates offered.
    fn display_rates(&self) -> Vec<i64> {
        Vec::new()
    }

    /// Each monitor's width over its height, for whether a sky event would show on any of them.
    fn monitor_aspects(&self) -> Vec<f64> {
        vec![16.0 / 9.0]
    }

    // MARK: accessibility

    /// Whether the system asks apps to reduce motion (Windows' Animation effects off, GNOME's
    /// animations off). The wallpaper asks about once a second, so it must be cheap.
    fn reduce_motion(&self) -> bool {
        false
    }

    // MARK: encoders

    /// Starts a movie (see `mp4::OpenMp4`).
    fn open_mp4(&self, _path: &Path, _width: u32, _height: u32, _fps: u32, _bit_rate: u32, _codec: Codec)
                -> Result<Box<dyn Mp4Writer>, String> {
        Err("there's no MP4 encoder here".into())
    }

    /// Writes a still in one of the formats the platform encodes (JPEG, TIFF and BMP), by the
    /// output's extension.
    fn write_image(&self, _path: &Path, ext: &str, _size: (u32, u32), _rgba: &[u8]) -> Result<(), String> {
        Err(format!("can't write .{ext} here; use .png"))
    }

    // MARK: the Customize window

    /// Claims the Customize window's single instance for the life of the process. When another
    /// copy holds it, brings that copy's window forward and returns false.
    fn claim_customize(&self) -> bool {
        true
    }

    /// The Customize window is minimized, so its preview can stop.
    fn customize_minimized(&self) -> bool {
        false
    }

    /// Asks for a dark title bar on the Customize window, to match its contents.
    fn customize_dark_title_bar(&self) {}

    /// Ends the Customize process once its window is gone and its changes are saved.
    fn end_customize(&self) -> ! {
        std::process::exit(0)
    }

    // MARK: the network

    /// The proxy the system names for HTTPS ("host:port"), for Live Earth's downloads when no
    /// proxy environment variable is set. None when there is none, or on a platform whose
    /// downloads are covered by those variables.
    fn system_proxy(&self) -> Option<String> {
        None
    }

    // MARK: the wallpaper process

    /// A helper the wallpaper program starts a copy of itself as (`deepfield-wallpaper FLAG ARG`):
    /// its exit code, or None for the wallpaper itself. A helper keeps no log and claims nothing.
    fn wallpaper_helper(&self, _args: &[String]) -> Option<i32> {
        None
    }

    /// The live wallpaper and its tray icon, until it quits.
    fn run_wallpaper(&self) -> Result<(), String> {
        Err("the live wallpaper runs on Windows and Linux only".into())
    }

    /// The wallpaper stopped on an error, logged already: shown, after what the platform must put
    /// back first.
    fn wallpaper_failed(&self, msg: &str) {
        self.error_box(msg);
    }

    /// The wallpaper stopped on a panic nothing caught (`what`, logged already): the desktop put
    /// back as it was, and a message that says where the log is.
    fn wallpaper_crashed(&self, _what: &str) {}
}

static UTC: FixedOffset = FixedOffset(0.0);

/// The log's path as the end of a crash message, for a bug report.
pub fn log_note() -> String {
    deepfield_core::log::path().map_or_else(String::new, |p| format!("\n\nThe log, for a bug report, is {}", p.display()))
}
