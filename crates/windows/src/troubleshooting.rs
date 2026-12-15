//! The tray menu's Troubleshooting: Show Logs, Detailed Logs and Copy Diagnostics (the
//! Mac's menu bar has the same three). The log itself is the core's (`deepfield_core::log`).

use deepfield_core::config::WallpaperConfig;
use deepfield_core::diagnostics::{self, Report};
use deepfield_core::log;
use windows::core::HSTRING;
use windows::Win32::Foundation::{GlobalFree, HANDLE};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};

/// Opens the log folder in Explorer with the current file selected.
pub fn show_logs() {
    match deepfield_core::config_store::try_log_dir() {
        Ok(dir) => {
            let _ = std::fs::create_dir_all(&dir);
            let file = dir.join(log::FILE);
            if file.exists() {
                crate::tray::show_in_folder(file);
            } else {
                crate::tray::open_in_background(dir.into_os_string());
            }
        }
        Err(e) => crate::error_box_aside(&deepfield_core::tr!("host-no-log-folder", error = &e.to_string())),
    }
}

/// Turns Detailed Logs on or off, for this run and the next.
pub fn set_verbose(on: bool) {
    log::set_verbose(on);
    crate::app_state::AppState::update(|s| s.verbose_logging = on);
    log_info!("verbose logging {}", if on { "on" } else { "off" });
}

/// What the wallpaper knows that the report needs.
pub struct State<'a> {
    pub config: &'a WallpaperConfig,
    pub gpu: String,
    pub on_desktop: bool,
    pub paused: bool,
    pub schedule: bool,
    pub screens: usize,
}

/// Puts the diagnostics report on the clipboard, or says why it couldn't.
pub fn copy_diagnostics(s: &State) {
    let dir = deepfield_core::config_store::try_log_dir().ok();
    let yes = |b: bool| if b { "yes" } else { "no" }.to_string();
    let report = Report {
        app: format!("Deep Field {} for Windows", deepfield_desktop::version()),
        system: system(),
        gpu: s.gpu.clone(),
        facts: vec![
            ("Show on Desktop".into(), yes(s.on_desktop)),
            ("Paused".into(), yes(s.paused)),
            ("Change on Schedule".into(), yes(s.schedule)),
            ("Screens drawn".into(), s.screens.to_string()),
            ("Verbose logging".into(), yes(log::verbose())),
        ],
        config: Some(s.config),
        log_dir: dir.as_deref(),
    };
    let text = diagnostics::report(&report, log::home().as_deref());
    if let Err(e) = copy(&text) {
        log_warn!("couldn't copy the diagnostics: {e}");
        crate::error_box_aside(&deepfield_core::tr!("host-windows-diagnostics-not-copied", error = &e.to_string()));
    }
}

/// A string from the registry key Windows' own About page reads.
fn current_version(name: &str) -> Option<String> {
    let key = HSTRING::from(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let mut buf = [0u16; 256];
    let mut size = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, &key, &HSTRING::from(name), RRF_RT_REG_SZ, None,
                     Some(buf.as_mut_ptr().cast()), Some(&mut size))
    };
    r.is_ok().then(|| String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]))
}

/// Windows' build number (26100 for Windows 11 24H2), or 0 when it can't be read.
pub(crate) fn windows_build() -> u32 {
    current_version("CurrentBuildNumber").and_then(|b| b.parse().ok()).unwrap_or(0)
}

/// "Windows 11 Pro 24H2 (build 26100)".
fn system() -> String {
    let read = current_version;
    let mut product = read("ProductName").unwrap_or_else(|| "Windows".into());
    let build = windows_build();
    // Windows 11 kept Windows 10's product name in the registry
    if build >= 22000 {
        product = product.replace("Windows 10", "Windows 11");
    }
    match read("DisplayVersion") {
        Some(v) => format!("{product} {v} (build {build})"),
        None => format!("{product} (build {build})"),
    }
}

/// `text` as the clipboard's Unicode text.
fn copy(text: &str) -> Result<(), String> {
    const CF_UNICODETEXT: u32 = 13;
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).map_err(|e| e.to_string())?;
        let p = GlobalLock(mem) as *mut u16;
        if p.is_null() {
            let _ = GlobalFree(Some(mem));
            return Err("no memory for the text".into());
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
        let _ = GlobalUnlock(mem);
        if let Err(e) = OpenClipboard(None) {
            let _ = GlobalFree(Some(mem));
            return Err(e.to_string());
        }
        let _ = EmptyClipboard();
        // the clipboard owns the memory once this works
        let set = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(mem.0)));
        let _ = CloseClipboard();
        if let Err(e) = set {
            let _ = GlobalFree(Some(mem));
            return Err(e.to_string());
        }
    }
    Ok(())
}
