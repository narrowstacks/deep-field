//! Everything the Customize window asks of the operating system and the running wallpaper, through
//! the platform's host (`deepfield::host()`, Windows' or Linux's): the rest of the crate calls this
//! module, never the host directly, so it reads as before and one place lists what it needs.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use deepfield::control_wire::{Request, Sending, PATCH_DEADLINE};
use deepfield::mobile_export::Plan;
use deepfield::renderer::Renderer;
use deepfield::Fonts;

pub use deepfield::location::LocationState;
pub use deepfield::{CUSTOMIZE_TITLE as WINDOW_TITLE, WELCOME_TITLE};

fn host() -> &'static dyn deepfield::Host {
    deepfield::host()
}

/// The window's text, its small monospaced headers, and the symbols the welcome guide's looks use.
pub fn fonts() -> Fonts {
    host().fonts()
}

/// The user's locale's weekday names, for the schedule's day buttons: (shortest, full) for each
/// day as the schedule counts them, index 0 = Sunday ... 6 = Saturday. Asked once: a locale
/// changed while the window is open shows after it opens again.
pub fn weekday_names() -> &'static [(String, String)] {
    static NAMES: OnceLock<Vec<(String, String)>> = OnceLock::new();
    NAMES.get_or_init(|| {
        // the English names stand in where the system has none
        const FALLBACK: [(&str, &str); 7] = [
            ("day-sunday.short", "day-sunday"), ("day-monday.short", "day-monday"), ("day-tuesday.short", "day-tuesday"),
            ("day-wednesday.short", "day-wednesday"), ("day-thursday.short", "day-thursday"),
            ("day-friday.short", "day-friday"), ("day-saturday.short", "day-saturday"),
        ];
        (0..7)
            .map(|i| {
                let (short, full) = host().weekday_name(i);
                (short.unwrap_or_else(|| deepfield::text::text(FALLBACK[i].0).into()),
                 full.unwrap_or_else(|| deepfield::text::text(FALLBACK[i].1).into()))
            })
            .collect()
    })
}

/// The first day of the week in the user's locale, as the schedule counts days (1 = Sunday).
pub fn first_weekday() -> i64 {
    static FIRST: OnceLock<i64> = OnceLock::new();
    *FIRST.get_or_init(|| host().first_weekday())
}

/// The system's calendar, which the schedule runs on.
pub fn calendar() -> &'static dyn deepfield::schedule::LocalCalendar {
    host().calendar()
}

/// `minute` after midnight in the user's own time format.
pub fn time_of_day(minute: i64) -> String {
    host().time_of_day(minute)
}

/// Today as a phone's Lock Screen writes it above the time, "Thursday, November 26": in the
/// user's language where the system says it, else in English.
pub fn lock_screen_date() -> String {
    host().lock_screen_date().unwrap_or_else(|| jiff::ZonedDateTime::now().strftime("%A, %B %-d").to_string())
}

/// Holds the window's single instance for the life of the process. When another copy already
/// holds it, brings that copy's window forward and returns false.
pub fn claim_single_instance() -> bool {
    host().claim_customize()
}

/// Asks for the dark title bar, to match the window's dark contents.
pub fn dark_title_bar() {
    host().customize_dark_title_bar()
}

/// Ends the process once the window is gone and its changes are saved.
pub fn end_process() -> ! {
    host().end_customize()
}

/// The window is minimized, so the preview can stop.
pub fn is_minimized() -> bool {
    host().customize_minimized()
}

/// The primary screen in pixels: the preview renders what the wallpaper there would show.
pub fn screen_size() -> (u32, u32) {
    host().display_size().unwrap_or((2560, 1440))
}

/// A message box, for what must be seen before the window goes away.
pub fn error_box(msg: &str) {
    host().error_box(msg)
}

/// The native handle of `window`, as the owner of a dialog (0 when it has none or the platform's
/// dialogs take none).
pub fn window_owner(window: &gpui_kit::Window) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    // by the trait's path: Window's own `window_handle` is gpui's, a different thing
    match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

/// Asks where to save, in the platform's Save dialog for one file type (`ext` without the dot,
/// `label` its name in the type list), shown over the window `owner` (from `window_owner`). The
/// dialog runs on a thread of its own, as GPUI runs its dialogs, since it blocks (and on Windows
/// needs a single-threaded COM apartment); the answer arrives on the channel: Ok(None) when the
/// user cancels.
pub fn save_dialog(owner: isize, dir: PathBuf, suggested: String, label: &'static str, ext: &'static str)
                   -> futures::channel::oneshot::Receiver<Result<Option<PathBuf>, String>> {
    let (tx, rx) = futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let _ = tx.send(host().save_dialog(owner, &dir, &suggested, label, ext));
    });
    rx
}

/// Asks for files to open, in the platform's Open dialog for some file types (`exts` without the
/// dot, `label` their name in the type list), on a thread of its own as `save_dialog` does: one,
/// or several with `multiple`. Ok(None) when the user cancels, Err when the system has no such
/// dialog.
pub fn open_dialog(owner: isize, dir: PathBuf, label: &'static str, exts: &'static [&'static str], multiple: bool)
                   -> futures::channel::oneshot::Receiver<Result<Option<Vec<PathBuf>>, String>> {
    let (tx, rx) = futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let _ = tx.send(host().open_dialog(owner, &dir, label, exts, multiple));
    });
    rx
}

/// Opens a folder or file with its default app.
pub fn open(path: &Path) {
    host().open(path)
}

/// Shows a file selected in its folder.
pub fn reveal(path: &Path) {
    host().reveal(path)
}

/// Opens a text file for editing.
pub fn edit_text(path: &Path) {
    host().edit_text(path)
}

/// Where an exported preset is offered to go.
pub fn documents_dir() -> PathBuf {
    host().documents_dir()
}

/// Where a phone still or loop is offered to go.
pub fn pictures_dir() -> PathBuf {
    host().pictures_dir()
}

// MARK: the wallpaper process

/// The tray's requests for this window (a dialog, a section, the guide).
pub fn customize_request_path() -> PathBuf {
    deepfield::customize_request_path()
}

/// Written to ask the wallpaper for this computer's location again.
pub fn location_request_path() -> PathBuf {
    deepfield::location::request_path()
}

pub fn wallpaper_running() -> bool {
    host().wallpaper_running()
}

/// Starts the wallpaper: beside this program in a packaged build, or in the main workspace's
/// target folder while developing.
pub fn start_wallpaper() -> Result<(), String> {
    host().start_wallpaper()
}

/// The command that starts the wallpaper at login, if there is one.
pub fn login_item() -> Option<String> {
    host().login_item()
}

/// Adds or removes what starts the wallpaper at login.
pub fn set_login_item(on: bool) -> Result<(), String> {
    host().set_login_item(on)
}

/// Each display's refresh rate, for the frame rates offered.
/// Whether the system asks apps to reduce motion, which the wallpaper meets as the config says.
pub fn reduce_motion() -> bool {
    host().reduce_motion()
}

/// Where the user finds the system setting `reduce_motion` reads.
pub fn reduce_motion_setting() -> &'static str {
    deepfield::text::text(if cfg!(windows) { "customize-reduce-motion-windows" } else { "customize-reduce-motion-gnome" })
}

/// The note under the frame rate. Only Windows also slows a display that windows partly cover.
pub fn performance_note() -> &'static str {
    deepfield::text::text(if cfg!(windows) { "customize-performance-note-windows" } else { "customize-performance-note" })
}

pub fn display_rates() -> Vec<i64> {
    host().display_rates()
}

pub fn frame_rate_choices(displays: &[i64], current: i64) -> Vec<i64> {
    deepfield::frame_rate_choices(displays, current)
}

/// Each monitor's width over height, for where a sky event would show.
pub fn monitor_aspects() -> Vec<f64> {
    host().monitor_aspects()
}

/// Hands a settings change to the running wallpaper from a thread of its own, answered within
/// `PATCH_DEADLINE` (None when it isn't running).
pub fn send_to_wallpaper(req: Request) -> Sending {
    host().send_in_background(req, PATCH_DEADLINE)
}

/// The phone loop as an MP4, through the host's encoder.
pub fn write_movie(r: &Renderer, plan: &Plan, path: &Path, progress: impl FnMut(f64)) -> Result<(), String> {
    deepfield::mobile_export::write_movie(r, plan, path, 1, progress)
}
