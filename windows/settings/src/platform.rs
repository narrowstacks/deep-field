//! Everything the Customize window asks of the operating system, and the parts of the deepfield
//! library that exist only on Windows: the rest of the crate calls this module, never `windows`
//! or those parts directly. Windows' side is `imp` below. Elsewhere the stand-ins keep the window
//! building and running with nothing to talk to (no wallpaper process, no login item), which is
//! where a Linux port starts.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use deepfield::control_wire::{Request, Sending};
use deepfield::mobile_export::Plan;
use deepfield::renderer::Renderer;

pub const WINDOW_TITLE: &str = "Customize Deep Field";
/// The same window's title while it shows the welcome guide.
pub const WELCOME_TITLE: &str = "Welcome to Deep Field";

/// The window's text, its small monospaced headers, and the symbols the welcome guide's looks use.
#[cfg(windows)]
pub mod fonts {
    pub const UI: &str = "Segoe UI";
    pub const MONO: &str = "Cascadia Mono";
    pub const SYMBOLS: &str = "Segoe UI Symbol";
}

#[cfg(not(windows))]
pub mod fonts {
    pub const UI: &str = "Noto Sans";
    pub const MONO: &str = "Noto Sans Mono";
    pub const SYMBOLS: &str = "Noto Sans Symbols 2";
}

/// The user's locale's weekday names, for the schedule's day buttons: (shortest, full) for each
/// day as the schedule counts them, index 0 = Sunday ... 6 = Saturday. Asked once: a locale
/// changed while the window is open shows after it opens again.
pub fn weekday_names() -> &'static [(String, String)] {
    static NAMES: OnceLock<Vec<(String, String)>> = OnceLock::new();
    NAMES.get_or_init(|| {
        const FALLBACK: [(&str, &str); 7] = [("S", "Sunday"), ("M", "Monday"), ("T", "Tuesday"), ("W", "Wednesday"),
                                             ("T", "Thursday"), ("F", "Friday"), ("S", "Saturday")];
        (0..7)
            .map(|i| {
                let (short, full) = imp::weekday_name(i);
                (short.unwrap_or_else(|| FALLBACK[i].0.into()), full.unwrap_or_else(|| FALLBACK[i].1.into()))
            })
            .collect()
    })
}

/// The first day of the week in the user's locale, as the schedule counts days (1 = Sunday).
pub fn first_weekday() -> i64 {
    static FIRST: OnceLock<i64> = OnceLock::new();
    *FIRST.get_or_init(imp::first_weekday)
}

pub use imp::*;

/// Asks where to save, in Windows' own Save dialog for one file type (`ext` without the dot,
/// `label` its name in the type list), shown over the window `owner` (from `window_owner`). The
/// dialog runs on a thread of its own, as GPUI runs its dialogs, since it needs a single-threaded
/// COM apartment and blocks; the answer arrives on the channel: Ok(None) when the user cancels.
pub fn save_dialog(owner: isize, dir: PathBuf, suggested: String, label: &'static str, ext: &'static str)
                   -> futures::channel::oneshot::Receiver<Result<Option<PathBuf>, String>> {
    let (tx, rx) = futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let _ = tx.send(imp::show_save_dialog(owner, &dir, &suggested, label, ext));
    });
    rx
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::sync::atomic::{AtomicIsize, Ordering};

    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND};
    use windows::Win32::Globalization::GetLocaleInfoEx;
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };

    pub use deepfield::location::LocationState;

    /// Holds a named mutex for the life of the process. When another copy already holds it,
    /// brings that copy's window forward and returns false.
    pub fn claim_single_instance() -> bool {
        unsafe {
            let name = HSTRING::from("Local\\DeepFieldSettings");
            let handle = CreateMutexW(None, true, &name);
            if handle.is_ok() && GetLastError() != ERROR_ALREADY_EXISTS {
                // leaked on purpose: the mutex lives until the process exits
                std::mem::forget(handle);
                return true;
            }
            if let Some(hwnd) = find_window() {
                if IsIconic(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                }
                let _ = SetForegroundWindow(hwnd);
            }
            false
        }
    }

    /// This program's window, found by its title (GPUI doesn't hand out the handle).
    fn find_window() -> Option<HWND> {
        [WINDOW_TITLE, WELCOME_TITLE]
            .into_iter()
            .find_map(|t| unsafe { FindWindowW(PCWSTR::null(), &HSTRING::from(t)).ok() })
    }

    /// The window once found: it keeps its handle for the life of the process, though not its title.
    fn window() -> Option<HWND> {
        static FOUND: AtomicIsize = AtomicIsize::new(0);
        match FOUND.load(Ordering::Relaxed) {
            0 => {
                let h = find_window()?;
                FOUND.store(h.0 as isize, Ordering::Relaxed);
                Some(h)
            }
            h => Some(HWND(h as *mut _)),
        }
    }

    /// Asks for the dark title bar, to match the window's dark contents.
    pub fn dark_title_bar() {
        use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
        if let Some(hwnd) = window() {
            let on: i32 = 1;
            unsafe {
                let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const i32 as *const _, 4);
            }
        }
    }

    /// The window is minimized, so the preview can stop.
    pub fn is_minimized() -> bool {
        window().is_some_and(|h| unsafe { IsIconic(h).as_bool() })
    }

    /// The primary screen in pixels: the preview renders what the wallpaper there would show.
    pub fn screen_size() -> (u32, u32) {
        use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
        let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        if w > 0 && h > 0 { (w as u32, h as u32) } else { (2560, 1440) }
    }

    /// A message box, for what must be seen before the window goes away.
    pub fn error_box(msg: &str) {
        deepfield::error_box(msg)
    }

    /// The native handle of `window`, as the owner of a dialog (0 when it has none).
    pub fn window_owner(window: &gpui_kit::Window) -> isize {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        // by the trait's path: Window's own `window_handle` is gpui's, a different thing
        match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
            _ => 0,
        }
    }

    /// The Save dialog itself: it appends the extension when none is typed and asks before
    /// replacing a file, which GPUI's dialog doesn't. Blocks until the dialog closes.
    pub fn show_save_dialog(owner: isize, dir: &Path, suggested: &str, label: &str, ext: &str)
                            -> Result<Option<PathBuf>, String> {
        use windows::core::HRESULT;
        use windows::Win32::Foundation::ERROR_CANCELLED;
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IBindCtx, CLSCTX_ALL,
            COINIT_APARTMENTTHREADED,
        };
        use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
        use windows::Win32::UI::Shell::{
            FileSaveDialog, IFileSaveDialog, IShellItem, SHCreateItemFromParsingName, FOS_FORCEFILESYSTEM,
            FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, SIGDN_FILESYSPATH,
        };

        unsafe {
            let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let shown = (|| -> windows::core::Result<Option<PathBuf>> {
                let dialog: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_ALL)?;
                let options = dialog.GetOptions()?;
                dialog.SetOptions(options | FOS_OVERWRITEPROMPT | FOS_PATHMUSTEXIST | FOS_FORCEFILESYSTEM)?;
                let name = HSTRING::from(label);
                let spec = HSTRING::from(format!("*.{ext}"));
                dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) }])?;
                dialog.SetFileTypeIndex(1)?;
                dialog.SetDefaultExtension(&HSTRING::from(ext))?;
                dialog.SetFileName(&HSTRING::from(suggested))?;
                // a folder that can't be opened just leaves the dialog where Windows puts it
                if let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(dir.as_os_str()), None::<&IBindCtx>) {
                    let _ = dialog.SetFolder(&folder);
                }
                if let Err(e) = dialog.Show(HWND(owner as *mut core::ffi::c_void)) {
                    return if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) { Ok(None) } else { Err(e) };
                }
                let item = dialog.GetResult()?;
                let picked = item.GetDisplayName(SIGDN_FILESYSPATH)?;
                let path = picked.to_string();
                CoTaskMemFree(Some(picked.0 as _));
                Ok(path.ok().map(PathBuf::from))
            })();
            if initialized {
                CoUninitialize();
            }
            shown.map_err(|e| e.message().to_string())
        }
    }

    /// Opens a folder or file with its default app.
    pub fn open(path: &Path) {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    }

    /// Shows a file selected in its folder.
    pub fn reveal(path: &Path) {
        let _ = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn();
    }

    /// Opens a text file for editing.
    pub fn edit_text(path: &Path) {
        let _ = std::process::Command::new("notepad").arg(path).spawn();
    }

    fn profile(folder: &str) -> PathBuf {
        std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(folder)).unwrap_or_default()
    }

    /// Where an exported preset is offered to go.
    pub fn documents_dir() -> PathBuf {
        profile("Documents")
    }

    /// Where a phone still or loop is offered to go.
    pub fn pictures_dir() -> PathBuf {
        profile("Pictures")
    }

    fn locale_info(lctype: u32) -> Option<String> {
        let mut buf = [0u16; 80];
        let n = unsafe { GetLocaleInfoEx(PCWSTR::null(), lctype, Some(&mut buf)) };
        (n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
    }

    /// Day `i` (0 = Sunday)'s shortest and full names, when the locale has them.
    pub(super) fn weekday_name(i: usize) -> (Option<String>, Option<String>) {
        use windows::Win32::Globalization::{LOCALE_SDAYNAME1, LOCALE_SSHORTESTDAYNAME1};
        // Windows numbers its day names from Monday (1) to Sunday (7)
        let win = (i as u32 + 6) % 7;
        (locale_info(LOCALE_SSHORTESTDAYNAME1 + win), locale_info(LOCALE_SDAYNAME1 + win))
    }

    pub(super) fn first_weekday() -> i64 {
        use windows::Win32::Globalization::LOCALE_IFIRSTDAYOFWEEK;
        // "0" is Monday ... "6" is Sunday
        let monday_based = locale_info(LOCALE_IFIRSTDAYOFWEEK)
            .and_then(|s| s.chars().next())
            .and_then(|c| c.to_digit(10))
            .map_or(6, |d| (d as i64).clamp(0, 6));
        (monday_based + 1) % 7 + 1
    }

    /// Today as a phone's Lock Screen writes it above the time, "Thursday, November 26", in the
    /// user's language.
    pub fn lock_screen_date() -> String {
        use windows::Win32::Globalization::{GetDateFormatEx, ENUM_DATE_FORMATS_FLAGS};
        let mut buf = [0u16; 80];
        let format = HSTRING::from("dddd, MMMM d");
        let n = unsafe {
            GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), None, &format, Some(&mut buf), PCWSTR::null())
        };
        if n > 1 { String::from_utf16_lossy(&buf[..n as usize - 1]) } else { String::new() }
    }

    // MARK: the wallpaper process and the parts of deepfield only Windows has

    /// The tray's requests for this window (a dialog, a section, the guide).
    pub fn customize_request_path() -> PathBuf {
        deepfield::tray::customize_request_path()
    }

    /// Written to ask the wallpaper for this PC's location again.
    pub fn location_request_path() -> PathBuf {
        deepfield::location::request_path()
    }

    pub fn wallpaper_running() -> bool {
        deepfield::app_state::wallpaper_running()
    }

    /// Starts deepfield-wallpaper.exe: beside this program in a packaged build, or in the main
    /// crate's target folder while developing.
    pub fn start_wallpaper() -> Result<(), String> {
        let exe = deepfield::login::wallpaper_exe()
            .ok_or("deepfield-wallpaper.exe wasn't found next to this program.")?;
        std::process::Command::new(&exe).spawn().map(|_| ()).map_err(|e| format!("Could not start {}: {e}", exe.display()))
    }

    /// The command the Run entry holds, if there is one.
    pub fn login_item() -> Option<String> {
        deepfield::login::login_item()
    }

    /// Adds or removes the HKCU Run entry that starts the wallpaper at login.
    pub fn set_login_item(on: bool) -> Result<(), String> {
        deepfield::login::set_login_item(on)
    }

    /// Each display's refresh rate, for the frame rates offered.
    pub fn display_rates() -> Vec<i64> {
        deepfield::wallpaper::display_rates()
    }

    pub fn frame_rate_choices(displays: &[i64], current: i64) -> Vec<i64> {
        deepfield::wallpaper::frame_rate_choices(displays, current)
    }

    /// Each monitor's width over height, for where a sky event would show.
    pub fn monitor_aspects() -> Vec<f64> {
        deepfield::wallpaper::monitor_aspects()
    }

    /// Hands a settings change to the running wallpaper from a thread of its own, answered within
    /// `deepfield::control::PATCH_DEADLINE` (None when it isn't running).
    pub fn send_to_wallpaper(req: Request) -> Sending {
        deepfield::control::send_in_background(req, deepfield::control::PATCH_DEADLINE)
    }

    /// The phone loop as an MP4, through Media Foundation.
    pub fn write_movie(r: &Renderer, plan: &Plan, path: &Path, progress: impl FnMut(f64)) -> Result<(), String> {
        deepfield::mobile_export::write_movie(r, plan, path, 1, progress).map(|_| ())
    }
}

/// Off Windows: no wallpaper process to talk to, no login item, and the generic answers.
#[cfg(not(windows))]
mod imp {
    use super::*;

    /// What the Windows wallpaper reports about finding this computer's location.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct LocationState {
        pub updating: bool,
        pub problem: Option<String>,
    }

    impl LocationState {
        pub fn load() -> LocationState {
            LocationState::default()
        }
    }

    pub fn claim_single_instance() -> bool {
        true
    }

    pub fn dark_title_bar() {}

    pub fn is_minimized() -> bool {
        false
    }

    pub fn screen_size() -> (u32, u32) {
        (2560, 1440)
    }

    pub fn error_box(msg: &str) {
        eprintln!("Deep Field: {msg}");
    }

    pub fn window_owner(_window: &gpui_kit::Window) -> isize {
        0
    }

    pub fn show_save_dialog(_owner: isize, _dir: &Path, _suggested: &str, _label: &str, _ext: &str)
                            -> Result<Option<PathBuf>, String> {
        Err("there is no Save dialog on this system".into())
    }

    pub fn open(_path: &Path) {}

    pub fn reveal(_path: &Path) {}

    pub fn edit_text(_path: &Path) {}

    fn home(folder: &str) -> PathBuf {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(folder)).unwrap_or_default()
    }

    pub fn documents_dir() -> PathBuf {
        home("Documents")
    }

    pub fn pictures_dir() -> PathBuf {
        home("Pictures")
    }

    pub(super) fn weekday_name(_i: usize) -> (Option<String>, Option<String>) {
        (None, None)
    }

    pub(super) fn first_weekday() -> i64 {
        1
    }

    pub fn lock_screen_date() -> String {
        String::new()
    }

    pub fn customize_request_path() -> PathBuf {
        deepfield::config_store::dir().join("customize-request")
    }

    pub fn location_request_path() -> PathBuf {
        deepfield::config_store::dir().join("location-request")
    }

    pub fn wallpaper_running() -> bool {
        false
    }

    pub fn start_wallpaper() -> Result<(), String> {
        Err("the wallpaper only runs on Windows so far".into())
    }

    pub fn login_item() -> Option<String> {
        None
    }

    pub fn set_login_item(_on: bool) -> Result<(), String> {
        Err("starting at login isn't supported here yet".into())
    }

    pub fn display_rates() -> Vec<i64> {
        Vec::new()
    }

    pub fn frame_rate_choices(_displays: &[i64], current: i64) -> Vec<i64> {
        let mut v = deepfield::config::STANDARD_FPS.to_vec();
        v.push(current);
        v.sort();
        v.dedup();
        v
    }

    pub fn monitor_aspects() -> Vec<f64> {
        vec![16.0 / 9.0]
    }

    pub fn send_to_wallpaper(_req: Request) -> Sending {
        Sending::answered(None)
    }

    pub fn write_movie(_r: &Renderer, _plan: &Plan, _path: &Path, _progress: impl FnMut(f64)) -> Result<(), String> {
        Err("saving the loop needs Windows' Media Foundation".into())
    }
}
