//! Windows plumbing: start at login, the wallpaper process, and one settings window at a time.

use std::path::PathBuf;

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE,
};

pub const WINDOW_TITLE: &str = "Customize Deep Field";
/// The same window's title while it shows the welcome guide.
pub const WELCOME_TITLE: &str = "Welcome to Deep Field";

/// Holds a named mutex for the life of the process. When another copy already holds it, brings
/// that copy's window forward and returns false.
pub fn claim_single_instance() -> bool {
    unsafe {
        let name = HSTRING::from("Local\\DeepFieldSettings");
        let handle = CreateMutexW(None, true, &name);
        if handle.is_ok() && GetLastError() != ERROR_ALREADY_EXISTS {
            // leaked on purpose: the mutex lives until the process exits
            std::mem::forget(handle);
            return true;
        }
        if let Some(hwnd) = window() {
            focus(hwnd);
        }
        false
    }
}

fn focus(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

/// deepfield-wallpaper.exe: beside this program in a packaged build, or in the main crate's
/// target folder while developing.
pub fn wallpaper_exe() -> Option<PathBuf> {
    deepfield::login::wallpaper_exe()
}

/// The command the Run entry holds, if there is one.
pub fn login_item() -> Option<String> {
    deepfield::login::login_item()
}

/// Adds or removes the HKCU Run entry that starts the wallpaper at login.
pub fn set_login_item(on: bool) -> Result<(), String> {
    deepfield::login::set_login_item(on)
}

/// Opens a folder or file with its default app.
pub fn open(path: &std::path::Path) {
    let _ = std::process::Command::new("explorer").arg(path).spawn();
}

/// This program's window, found by its title (GPUI doesn't hand out the handle).
pub fn window() -> Option<HWND> {
    [WINDOW_TITLE, WELCOME_TITLE]
        .into_iter()
        .find_map(|t| unsafe { FindWindowW(PCWSTR::null(), &HSTRING::from(t)).ok() })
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

/// Gives the window the app icon (resource 1, `assets/icon.rs`) at the system's small and large
/// icon sizes, for the title bar and the taskbar. GPUI sets only its window class's large icon
/// and gives no sign if it can't load one, so the window gets both sizes from us.
pub fn window_icon() {
    use windows::Win32::Foundation::{HINSTANCE, LPARAM, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, LoadImageW, SendMessageW, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_SHARED, SM_CXICON,
        SM_CXSMICON, WM_SETICON,
    };
    let warn = |what: &str| {
        deepfield::log::write(deepfield::log::Level::Warn, concat!(file!(), ":", line!()), format_args!("no window icon: {what}"))
    };
    let Some(hwnd) = window() else { return warn("the window wasn't found by its title") };
    let module = match unsafe { GetModuleHandleW(PCWSTR::null()) } {
        Ok(m) => HINSTANCE(m.0),
        Err(e) => return warn(&e.to_string()),
    };
    for (which, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
        let n = unsafe { GetSystemMetrics(metric) };
        // LR_SHARED: the system owns the icon, so it is never destroyed while the window shows it
        match unsafe { LoadImageW(module, PCWSTR(1 as _), IMAGE_ICON, n, n, LR_SHARED) } {
            Ok(icon) => unsafe {
                SendMessageW(hwnd, WM_SETICON, WPARAM(which as usize), LPARAM(icon.0 as isize));
            },
            Err(e) => warn(&format!("{n} px: {e}")),
        }
    }
}

pub fn is_minimized(hwnd: HWND) -> bool {
    unsafe { IsIconic(hwnd).as_bool() }
}

/// The primary screen in pixels: the preview renders what the wallpaper there would show.
pub fn screen_size() -> (u32, u32) {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    if w > 0 && h > 0 { (w as u32, h as u32) } else { (2560, 1440) }
}

/// The user's locale's weekday names, for the schedule's day buttons: (shortest, full) for each
/// day as the schedule counts them, index 0 = Sunday ... 6 = Saturday.
pub fn weekday_names() -> Vec<(String, String)> {
    use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_SDAYNAME1, LOCALE_SSHORTESTDAYNAME1};
    const FALLBACK: [(&str, &str); 7] = [("S", "Sunday"), ("M", "Monday"), ("T", "Tuesday"), ("W", "Wednesday"),
                                         ("T", "Thursday"), ("F", "Friday"), ("S", "Saturday")];
    let info = |lctype: u32| -> Option<String> {
        let mut buf = [0u16; 80];
        let n = unsafe { GetLocaleInfoEx(PCWSTR::null(), lctype, Some(&mut buf)) };
        (n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
    };
    (0..7)
        .map(|i| {
            // Windows numbers its day names from Monday (1) to Sunday (7)
            let win = (i + 6) % 7;
            let short = info(LOCALE_SSHORTESTDAYNAME1 + win).unwrap_or_else(|| FALLBACK[i as usize].0.into());
            let full = info(LOCALE_SDAYNAME1 + win).unwrap_or_else(|| FALLBACK[i as usize].1.into());
            (short, full)
        })
        .collect()
}

/// The first day of the week in the user's locale, as the schedule counts days (1 = Sunday).
pub fn first_weekday() -> i64 {
    use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_IFIRSTDAYOFWEEK};
    let mut buf = [0u16; 4];
    let n = unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_IFIRSTDAYOFWEEK, Some(&mut buf)) };
    // "0" is Monday ... "6" is Sunday
    let monday_based = if n > 1 { (buf[0] as i64 - '0' as i64).clamp(0, 6) } else { 6 };
    (monday_based + 1) % 7 + 1
}

/// Today as a phone's Lock Screen writes it above the time, "Thursday, November 26", in the
/// user's language.
pub fn lock_screen_date() -> String {
    use windows::Win32::Globalization::{GetDateFormatEx, ENUM_DATE_FORMATS_FLAGS};
    let mut buf = [0u16; 80];
    let format = windows::core::HSTRING::from("dddd, MMMM d");
    let n = unsafe {
        GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), None, &format, Some(&mut buf), PCWSTR::null())
    };
    if n > 1 { String::from_utf16_lossy(&buf[..n as usize - 1]) } else { String::new() }
}
