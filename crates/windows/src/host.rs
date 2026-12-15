//! `Windows`: what the app crate and the Customize window ask of Windows, through
//! `deepfield_desktop::host::Host`. Most of it forwards to this crate's modules; the Customize
//! window's own needs (its single instance and title bar, the Save dialog, the locale's day names
//! and date) are here.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::Duration;

use deepfield_core::cli::{ParsedArgs, Platform};
use deepfield_core::schedule::LocalCalendar;
use deepfield_desktop::control::{Request, Sending, Sent};
use deepfield_desktop::host::{Fonts, Host, CUSTOMIZE_TITLES};
use deepfield_desktop::mp4::{Codec, Mp4Writer};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::HWND;

use crate::{app_state, control, login, tray, wallpaper};

/// Deep Field's Windows side.
pub struct Windows;

impl Host for Windows {
    fn platform(&self) -> Platform {
        Platform::Windows
    }

    fn home(&self) -> PathBuf {
        profile("")
    }

    fn system_proxy(&self) -> Option<String> {
        crate::proxy::system_proxy()
    }

    fn send(&self, req: &Request) -> Sent {
        control::send(req)
    }

    fn send_in_background(&self, req: Request, limit: Duration) -> Sending {
        control::send_in_background(req, limit)
    }

    /// The wallpaper's mutex, which is there from its first moment.
    fn wallpaper_running(&self) -> bool {
        app_state::wallpaper_running()
    }

    /// A copy from before the pipe still has its windows to ask.
    fn quit_unanswering(&self) -> bool {
        wallpaper::quit_running()
    }

    /// Starts deepfield-wallpaper.exe: beside this program in a packaged build, or in the
    /// workspace's target folder while developing.
    fn start_wallpaper(&self) -> Result<(), String> {
        let exe = login::wallpaper_exe().ok_or(deepfield_core::text::text("host-windows-wallpaper-missing"))?;
        login::spawn_detached(&exe, &[]).map_err(|e| deepfield_core::tr!("host-couldnt-start", program = &exe.display().to_string(), error = &e.to_string()))
    }

    fn start_customize(&self) -> Result<(), String> {
        tray::start_customize()
    }

    fn close_customize(&self) {
        tray::close_customize()
    }

    /// The HKCU Run entry's command.
    fn login_item(&self) -> Option<String> {
        login::login_item()
    }

    fn set_login_item(&self, on: bool) -> Result<(), String> {
        login::set_login_item(on)
    }

    fn run_command(&self, name: &str, args: &[String]) -> Option<Result<(), String>> {
        match name {
            "install" => Some(install(args)),
            "lock-screen" => Some(lock_screen(args)),
            _ => None,
        }
    }

    /// Through the shell, so no console window flashes up and a type with no app asks for one.
    fn open(&self, path: &Path) {
        tray::open(path.as_os_str());
    }

    fn reveal(&self, path: &Path) {
        tray::show_in_folder(path.to_path_buf());
    }

    fn edit_text(&self, path: &Path) {
        let _ = std::process::Command::new("notepad").arg(path).spawn();
    }

    /// A message box, waited on: for what must be seen before the window goes away.
    fn error_box(&self, msg: &str) {
        crate::error_box(msg);
    }

    /// Windows' own Save dialog: it appends the extension when none is typed and asks before
    /// replacing a file, which GPUI's doesn't. It needs a single-threaded COM apartment.
    fn save_dialog(&self, owner: isize, dir: &Path, suggested: &str, label: &str, ext: &str)
                   -> Result<Option<PathBuf>, String> {
        save_dialog(owner, dir, suggested, label, ext)
    }

    /// Windows' own Open dialog, which GPUI's can't limit to a file type.
    fn open_dialog(&self, owner: isize, dir: &Path, label: &str, exts: &[&str], multiple: bool)
                   -> Result<Option<Vec<PathBuf>>, String> {
        open_dialog(owner, dir, label, exts, multiple)
    }

    fn documents_dir(&self) -> PathBuf {
        profile("Documents")
    }

    fn pictures_dir(&self) -> PathBuf {
        profile("Pictures")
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

    fn weekday_name(&self, i: usize) -> (Option<String>, Option<String>) {
        use windows::Win32::Globalization::{LOCALE_SDAYNAME1, LOCALE_SSHORTESTDAYNAME1};
        // Windows numbers its day names from Monday (1) to Sunday (7)
        let win = (i as u32 + 6) % 7;
        (locale_info(LOCALE_SSHORTESTDAYNAME1 + win), locale_info(LOCALE_SDAYNAME1 + win))
    }

    fn first_weekday(&self) -> i64 {
        use windows::Win32::Globalization::LOCALE_IFIRSTDAYOFWEEK;
        // "0" is Monday ... "6" is Sunday
        let monday_based = locale_info(LOCALE_IFIRSTDAYOFWEEK)
            .and_then(|s| s.chars().next())
            .and_then(|c| c.to_digit(10))
            .map_or(6, |d| (d as i64).clamp(0, 6));
        (monday_based + 1) % 7 + 1
    }

    fn lock_screen_date(&self) -> Option<String> {
        use windows::Win32::Globalization::{GetDateFormatEx, ENUM_DATE_FORMATS_FLAGS};
        let mut buf = [0u16; 80];
        let format = HSTRING::from("dddd, MMMM d");
        let n = unsafe {
            GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), None, &format, Some(&mut buf), PCWSTR::null())
        };
        (n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
    }

    fn fonts(&self) -> Fonts {
        Fonts { ui: "Segoe UI", mono: "Cascadia Mono", symbols: "Segoe UI Symbol" }
    }

    /// The main display's mode, which DPI scaling doesn't touch.
    fn display_size(&self) -> Option<(u32, u32)> {
        use windows::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS};
        let mut mode = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
        let ok = unsafe { EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut mode).as_bool() };
        (ok && mode.dmPelsWidth > 0 && mode.dmPelsHeight > 0).then_some((mode.dmPelsWidth, mode.dmPelsHeight))
    }

    fn display_rates(&self) -> Vec<i64> {
        wallpaper::display_rates()
    }

    fn monitor_aspects(&self) -> Vec<f64> {
        crate::screens::monitor_aspects()
    }

    fn reduce_motion(&self) -> bool {
        wallpaper::reduce_motion()
    }

    /// Media Foundation's.
    fn open_mp4(&self, path: &Path, width: u32, height: u32, fps: u32, bit_rate: u32, codec: Codec)
                -> Result<Box<dyn Mp4Writer>, String> {
        crate::mobile_export::mp4::open(path, width, height, fps, bit_rate, codec)
    }

    /// JPEG, TIFF and BMP through WIC.
    fn write_image(&self, path: &Path, ext: &str, size: (u32, u32), rgba: &[u8]) -> Result<(), String> {
        use windows::Win32::Graphics::Imaging::{GUID_ContainerFormatBmp, GUID_ContainerFormatJpeg, GUID_ContainerFormatTiff};
        let container = match ext {
            "jpg" | "jpeg" => GUID_ContainerFormatJpeg,
            "tif" | "tiff" => GUID_ContainerFormatTiff,
            "bmp" => GUID_ContainerFormatBmp,
            _ => return Err(format!("can't write .{ext} here")),
        };
        crate::wic::write(path, container, size, rgba)
    }

    /// A named mutex held for the life of the process.
    fn claim_customize(&self) -> bool {
        use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
        use windows::Win32::System::Threading::CreateMutexW;
        use windows::Win32::UI::WindowsAndMessaging::{IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE};
        unsafe {
            let handle = CreateMutexW(None, true, &HSTRING::from("Local\\DeepFieldSettings"));
            if handle.is_ok() && GetLastError() != ERROR_ALREADY_EXISTS {
                // leaked on purpose: the mutex lives until the process exits
                std::mem::forget(handle);
                return true;
            }
            if let Some(hwnd) = find_customize() {
                if IsIconic(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                }
                let _ = SetForegroundWindow(hwnd);
            }
            false
        }
    }

    fn customize_minimized(&self) -> bool {
        use windows::Win32::UI::WindowsAndMessaging::IsIconic;
        customize_window().is_some_and(|h| unsafe { IsIconic(h).as_bool() })
    }

    fn customize_dark_title_bar(&self) {
        use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
        if let Some(hwnd) = customize_window() {
            let on: i32 = 1;
            unsafe {
                let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const i32 as *const _, 4);
            }
        }
    }

    /// Started by a copy that crashed (`crash`) or stopped on an error (`error_box_and_go`).
    fn wallpaper_helper(&self, args: &[String]) -> Option<i32> {
        let [flag, arg] = args else { return None };
        if flag == crate::crash::RESTORE_FLAG {
            crate::crash::restore_after(arg.parse().unwrap_or(0));
            return Some(0);
        }
        if flag == crate::SHOW_ERROR_FLAG {
            crate::error_box(arg);
            return Some(0);
        }
        None
    }

    fn run_wallpaper(&self) -> Result<(), String> {
        wallpaper::run()
    }

    /// The mutex goes first, so a copy can start while the message is up, and the message comes
    /// from a helper process (`error_box_and_go`).
    fn wallpaper_failed(&self, msg: &str) {
        app_state::release_wallpaper();
        crate::error_box_and_go(msg);
    }

    /// The desktop picture comes back if a frame was left behind the icons (Explorer would
    /// otherwise keep it), and the message comes from a helper process, so Deep Field can be
    /// started again while it is up.
    fn wallpaper_crashed(&self, what: &str) {
        let restored = wallpaper::take_restore_owed();
        if restored {
            wallpaper::restore_desktop();
        }
        app_state::release_wallpaper();
        let headline = if restored { deepfield_core::text::text("host-crashed-restored") } else { deepfield_core::text::text("host-crashed") };
        crate::error_box_and_go(&format!("{headline}\n\n{what}{}", deepfield_desktop::host::log_note()));
    }
}

fn profile(folder: &str) -> PathBuf {
    std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(folder)).unwrap_or_default()
}

fn locale_info(lctype: u32) -> Option<String> {
    use windows::Win32::Globalization::GetLocaleInfoEx;
    let mut buf = [0u16; 80];
    let n = unsafe { GetLocaleInfoEx(PCWSTR::null(), lctype, Some(&mut buf)) };
    (n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
}

/// The Customize window, found by its title (GPUI doesn't hand out the handle).
fn find_customize() -> Option<HWND> {
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    CUSTOMIZE_TITLES.into_iter().find_map(|t| unsafe { FindWindowW(PCWSTR::null(), &HSTRING::from(t)).ok() })
}

/// This process's Customize window once found: it keeps its handle for the life of the process,
/// though not its title.
fn customize_window() -> Option<HWND> {
    static FOUND: AtomicIsize = AtomicIsize::new(0);
    match FOUND.load(Ordering::Relaxed) {
        0 => {
            let h = find_customize()?;
            FOUND.store(h.0 as isize, Ordering::Relaxed);
            Some(h)
        }
        h => Some(HWND(h as *mut _)),
    }
}

fn save_dialog(owner: isize, dir: &Path, suggested: &str, label: &str, ext: &str) -> Result<Option<PathBuf>, String> {
    use windows::Win32::Foundation::ERROR_CANCELLED;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IBindCtx, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FileSaveDialog, IFileSaveDialog, IShellItem, SHCreateItemFromParsingName, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT,
        FOS_PATHMUSTEXIST, SIGDN_FILESYSPATH,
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
            if let Err(e) = dialog.Show(Some(HWND(owner as *mut core::ffi::c_void))) {
                return if e.code() == ERROR_CANCELLED.to_hresult() { Ok(None) } else { Err(e) };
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

fn open_dialog(owner: isize, dir: &Path, label: &str, exts: &[&str], multiple: bool) -> Result<Option<Vec<PathBuf>>, String> {
    use windows::Win32::Foundation::ERROR_CANCELLED;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IBindCtx, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST,
        FOS_FORCEFILESYSTEM, SIGDN_FILESYSPATH,
    };

    unsafe {
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let shown = (|| -> windows::core::Result<Option<Vec<PathBuf>>> {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)?;
            let mut options = dialog.GetOptions()? | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM;
            if multiple {
                options |= FOS_ALLOWMULTISELECT;
            }
            dialog.SetOptions(options)?;
            let name = HSTRING::from(label);
            let spec = HSTRING::from(exts.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";"));
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) }])?;
            dialog.SetFileTypeIndex(1)?;
            // a folder that can't be opened just leaves the dialog where Windows puts it
            if let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(dir.as_os_str()), None::<&IBindCtx>) {
                let _ = dialog.SetFolder(&folder);
            }
            if let Err(e) = dialog.Show(Some(HWND(owner as *mut core::ffi::c_void))) {
                return if e.code() == ERROR_CANCELLED.to_hresult() { Ok(None) } else { Err(e) };
            }
            let items = dialog.GetResults()?;
            let mut paths = Vec::new();
            for i in 0..items.GetCount()? {
                let picked = items.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
                let path = picked.to_string();
                CoTaskMemFree(Some(picked.0 as _));
                if let Ok(path) = path {
                    paths.push(PathBuf::from(path));
                }
            }
            Ok(Some(paths))
        })();
        if initialized {
            CoUninitialize();
        }
        shown.map_err(|e| e.message().to_string())
    }
}

/// `deepfield lock-screen restore`: the picture the still replaced, put back. The wallpaper's own
/// worker writes lock-screen.json while it runs, so this waits up to 20 s for one that is quitting
/// (`deepfield quit` stops waiting after 5, and the uninstaller runs this right after it), then
/// refuses. Quitting itself leaves the still, since the setting stays on and the next launch would
/// set it again.
fn lock_screen(args: &[String]) -> Result<(), String> {
    let a = ParsedArgs::new(args, &[], &[])?;
    if a.positional.len() != 1 || a.positional[0] != "restore" {
        return Err("usage: deepfield lock-screen restore".into());
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while app_state::wallpaper_running() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    if app_state::wallpaper_running() {
        return Err("Deep Field is running: turn the lock screen switch off in Customize, which puts your picture \
                    back, or `deepfield quit` first"
            .into());
    }
    println!("{}", crate::lock_screen::restore_now(crate::lock_screen::WinRtLockScreen)?);
    if crate::config_store::ConfigStore::saved().lock_screen_still {
        println!("The lock screen switch is still on, so Deep Field sets the still again when it next starts.");
    }
    Ok(())
}

/// `deepfield install`: the folder this program is in, on the user's PATH.
fn install(args: &[String]) -> Result<(), String> {
    let a = ParsedArgs::new(args, &[], &["--remove"])?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("can't tell which folder this program is in")?.display().to_string();
    if a.has("--remove") {
        if login::set_on_user_path(&dir, false)? {
            println!("Took {dir} off your PATH");
        } else {
            println!("{dir} wasn't on your PATH");
        }
        return Ok(());
    }
    if login::set_on_user_path(&dir, true)? {
        println!("Added {dir} to your PATH; open a new terminal to use `deepfield` there.");
    } else {
        println!("{dir} is already on your PATH.");
    }
    if let Ok(deepfield_desktop::path_list::PathLength::Long(n)) = login::user_path_length() {
        println!("note: your PATH is {n} characters. Past {} the Environment Variables window can't edit it and \
                  some tools cut it short when they save it; past {} Windows drops it altogether.",
                 deepfield_desktop::path_list::PATH_EDITABLE, deepfield_desktop::path_list::PATH_MAX);
    }
    if login::sibling_exe("deepfield-wallpaper.exe").is_none() {
        println!("note: deepfield-wallpaper.exe isn't beside this program, so `deepfield launch` won't find it");
    }
    println!("Shell completion: `deepfield completion --help`");
    Ok(())
}
