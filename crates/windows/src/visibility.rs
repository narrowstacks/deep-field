//! Whether anyone can see the wallpaper, so it draws only when they can (the Mac's
//! `occlusionState` check and its screensDidSleep and sessionDidResignActive pauses in
//! AppDelegate.swift and WallpaperView.swift).
//!
//! Windows has no occlusion state for a window behind the desktop icons, so each monitor's
//! visibility is worked out from the windows above it: subtract every visible, opaque top-level
//! window from the monitor's rectangle and see whether anything is left. The displays going to
//! sleep, the session locking and another user taking the console come from a hidden top-level
//! window registered for power and session notifications.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use windows::core::w;
use windows::core::BOOL;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{RegisterPowerSettingNotification, POWERBROADCAST_SETTING};
use windows::Win32::System::RemoteDesktop::{
    WTSFreeMemory, WTSQuerySessionInformationW, WTSRegisterSessionNotification, WTSSessionInfoEx, NOTIFY_FOR_THIS_SESSION,
    WTSINFOEXW, WTS_CONNECTSTATE_CLASS, WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSDisconnected,
    WTS_SESSIONSTATE_LOCK,
};
use windows::Win32::System::SystemServices::GUID_SESSION_DISPLAY_STATUS;
use windows::Win32::UI::WindowsAndMessaging::*;

static DISPLAYS_OFF: AtomicBool = AtomicBool::new(false);
static LOCKED: AtomicBool = AtomicBool::new(false);
static SESSION_AWAY: AtomicBool = AtomicBool::new(false);

/// The displays are asleep, the lock screen is up, or another user has the console: nothing of
/// the desktop shows anywhere.
pub fn desktop_hidden() -> bool {
    DISPLAYS_OFF.load(Ordering::Relaxed) || LOCKED.load(Ordering::Relaxed) || SESSION_AWAY.load(Ordering::Relaxed)
}

/// Troubleshooting's Draw When Windows Cover the Desktop: 0 until read from the app state, then 1 off
/// or 2 on.
static IGNORE_SETTING: AtomicU8 = AtomicU8::new(0);

/// Every screen keeps drawing under other windows, like the Mac's `ignoreOcclusion` default:
/// with the tray's Draw When Windows Cover the Desktop on (for a see-through overlay that counts as
/// covering the screen), or `DEEPFIELD_IGNORE_OCCLUSION=1` (for measuring or recording).
pub fn ignore_occlusion() -> bool {
    let setting = match IGNORE_SETTING.load(Ordering::Relaxed) {
        0 => {
            let on = crate::app_state::AppState::load().ignore_occlusion;
            IGNORE_SETTING.store(if on { 2 } else { 1 }, Ordering::Relaxed);
            on
        }
        n => n == 2,
    };
    setting || std::env::var_os("DEEPFIELD_IGNORE_OCCLUSION").is_some_and(|v| v != "0")
}

/// Turns Draw When Windows Cover the Desktop on or off, for this run and the next. The environment
/// variable, when set, still keeps every screen drawing.
pub fn set_ignore_occlusion(on: bool) {
    IGNORE_SETTING.store(if on { 2 } else { 1 }, Ordering::Relaxed);
    crate::app_state::AppState::update(|s| s.ignore_occlusion = on);
    log_info!("drawing under covering windows {}", if on { "on" } else { "off" });
}

/// The setting alone, without the environment variable, for the tray's toggle.
pub fn ignore_occlusion_setting() -> bool {
    ignore_occlusion();
    IGNORE_SETTING.load(Ordering::Relaxed) == 2
}

/// Handles the notifications `watch_system` asks for. Returns true when the message was one.
pub fn handle_message(msg: u32, wp: WPARAM, lp: LPARAM) -> bool {
    match msg {
        WM_POWERBROADCAST if wp.0 as u32 == PBT_POWERSETTINGCHANGE && lp.0 != 0 => {
            let setting = unsafe { &*(lp.0 as *const POWERBROADCAST_SETTING) };
            // this session's displays, not the console's: over Remote Desktop the host's monitor
            // sleeping says nothing about the screen the remote user sees
            if setting.PowerSetting == GUID_SESSION_DISPLAY_STATUS && setting.DataLength >= 1 {
                // 0 off, 1 on, 2 dimmed (still showing)
                DISPLAYS_OFF.store(setting.Data[0] == 0, Ordering::Relaxed);
            }
            true
        }
        WM_WTSSESSION_CHANGE => {
            match wp.0 as u32 {
                WTS_SESSION_LOCK => LOCKED.store(true, Ordering::Relaxed),
                WTS_SESSION_UNLOCK => LOCKED.store(false, Ordering::Relaxed),
                // fast user switching: this session leaves the screen, and comes back to it
                // locally or over Remote Desktop
                WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT => SESSION_AWAY.store(true, Ordering::Relaxed),
                WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT => SESSION_AWAY.store(false, Ordering::Relaxed),
                _ => {}
            }
            true
        }
        _ => false,
    }
}

/// A hidden top-level window of the wallpaper's class, for the notifications only top-level
/// windows get: the display power state (sent once at registration, so the flag starts right),
/// session changes, and display changes. Lives as long as the process.
pub fn watch_system() -> Option<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("DeepFieldWallpaper"),
            w!("Deep Field"),
            WS_POPUP,
            0, 0, 0, 0,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .ok()?;
        let _ = RegisterPowerSettingNotification(HANDLE(hwnd.0), &GUID_SESSION_DISPLAY_STATUS, DEVICE_NOTIFY_WINDOW_HANDLE);
        let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        // session changes come only as they happen, so a copy started while the session is
        // locked or disconnected reads how it is now (after registering, so none is missed)
        if let Some((state, flags)) = session_now() {
            let (locked, away) = session_start(state, flags);
            LOCKED.store(locked, Ordering::Relaxed);
            SESSION_AWAY.store(away, Ordering::Relaxed);
        }
        Some(hwnd)
    }
}

/// This session's connect state and lock flags (`WTSINFOEX_LEVEL1_W`).
fn session_now() -> Option<(WTS_CONNECTSTATE_CLASS, i32)> {
    unsafe {
        let mut buf = windows::core::PWSTR::null();
        let mut bytes = 0u32;
        WTSQuerySessionInformationW(Some(WTS_CURRENT_SERVER_HANDLE), WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut buf, &mut bytes)
            .map_err(|e| log_warn!("couldn't read whether the session is locked: {e}"))
            .ok()?;
        let info = (bytes as usize >= std::mem::size_of::<WTSINFOEXW>())
            .then(|| *(buf.0 as *const WTSINFOEXW))
            .filter(|i| i.Level == 1)
            .map(|i| (i.Data.WTSInfoExLevel1.SessionState, i.Data.WTSInfoExLevel1.SessionFlags));
        WTSFreeMemory(buf.0 as *mut _);
        info
    }
}

/// Whether the session starts locked and away from the screen. The lock flag can also be
/// unknown, which counts as unlocked, as before; only a disconnected session is away.
fn session_start(state: WTS_CONNECTSTATE_CLASS, flags: i32) -> (bool, bool) {
    (flags == WTS_SESSIONSTATE_LOCK as i32, state == WTSDisconnected)
}

/// Whether a top-level window hides what's behind it. Layered windows are see-through unless
/// they're set fully opaque; windows drawn with `UpdateLayeredWindow` (overlays, tooltips,
/// drop shadows) have no attributes to read and count as see-through.
unsafe fn is_opaque(hwnd: HWND) -> bool {
    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if ex & WS_EX_TRANSPARENT.0 != 0 {
        return false;
    }
    if ex & WS_EX_LAYERED.0 != 0 {
        let mut key = COLORREF(0);
        let mut alpha = 0u8;
        let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
        if GetLayeredWindowAttributes(hwnd, Some(&mut key), Some(&mut alpha), Some(&mut flags)).is_err() {
            return false;
        }
        return flags.0 & LWA_COLORKEY.0 == 0 && (flags.0 & LWA_ALPHA.0 == 0 || alpha == 255);
    }
    true
}

struct Coverage {
    region: HRGN,
}

unsafe extern "system" fn subtract_window(hwnd: HWND, data: LPARAM) -> BOOL {
    let c = &mut *(data.0 as *mut Coverage);
    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
        return TRUE;
    }
    let mut class = [0u16; 32];
    let n = GetClassNameW(hwnd, &mut class) as usize;
    let name = String::from_utf16_lossy(&class[..n]);
    // the desktop itself, which holds the wallpaper
    if name == "Progman" || name == "WorkerW" {
        return TRUE;
    }
    // windows on other virtual desktops, and suspended or hidden store apps, are cloaked
    let mut cloaked = 0u32;
    if DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut _, 4).is_ok() && cloaked != 0 {
        return TRUE;
    }
    if !is_opaque(hwnd) {
        return TRUE;
    }
    // the frame as drawn, without the invisible resize borders, so two windows snapped side by
    // side meet edge to edge and one beside the desktop doesn't claim a strip of it
    let mut r = RECT::default();
    if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut RECT as *mut _,
                             std::mem::size_of::<RECT>() as u32).is_err()
        && GetWindowRect(hwnd, &mut r).is_err()
    {
        return TRUE;
    }
    if r.right <= r.left || r.bottom <= r.top {
        return TRUE;
    }
    let w = CreateRectRgn(r.left, r.top, r.right, r.bottom);
    let left = CombineRgn(Some(c.region), Some(c.region), Some(w), RGN_DIFF);
    let _ = DeleteObject(w.into());
    // nothing left of the monitor: no need to look further down
    if left == NULLREGION { FALSE } else { TRUE }
}

fn area(r: &RECT) -> u64 {
    u64::from(r.right.abs_diff(r.left)) * u64::from(r.bottom.abs_diff(r.top))
}

/// GDI lists disjoint rectangles, so a window covering the middle of a display
/// leaves two strips whose areas add up even when their bounding box fills the screen.
fn visible_limit(monitor: &RECT, rects: &[RECT]) -> i64 {
    let total = area(monitor);
    if total == 0 { return i64::MAX; }
    let visible: u64 = rects.iter().map(area).sum();
    match visible {
        0 => 0,
        n if n <= total / 10 => 3,
        n if n <= total / 4 => 6,
        n if n <= total / 2 => 15,
        _ => i64::MAX,
    }
}

#[test]
fn disjoint_strips_and_thresholds() {
    let strip = |x, width| RECT { left: x, top: -50, right: x + width, bottom: 50 };
    let m = strip(-100, 100);
    assert_eq!(visible_limit(&m, &[]), 0);
    assert_eq!(visible_limit(&m, &[strip(-100, 5), strip(-5, 5)]), 3);
    for (width, fps) in [(11, 6), (25, 6), (26, 15), (50, 15), (51, i64::MAX), (100, i64::MAX)] {
        assert_eq!(visible_limit(&m, &[strip(-100, width)]), fps);
    }
}

/// A fixed buffer bounds the work per monitor. Fall back to normal speed if the
/// region is too complex or GDI cannot describe it.
fn region_limit(m: &RECT, region: HRGN) -> i64 {
    #[repr(C)]
    struct Data {
        header: RGNDATAHEADER,
        rects: [RECT; 256],
    }
    let mut data = Data { header: RGNDATAHEADER::default(), rects: [RECT::default(); 256] };
    let size = std::mem::size_of::<Data>() as u32;
    // RGNDATA's variable buffer starts immediately after RGNDATAHEADER.
    let bytes = unsafe { GetRegionData(region, size, Some(std::ptr::addr_of_mut!(data).cast())) };
    let count = data.header.nCount as usize;
    if count == 0 || count > data.rects.len() || (bytes as usize) < std::mem::size_of::<RGNDATAHEADER>() + count * std::mem::size_of::<RECT>() {
        return i64::MAX;
    }
    visible_limit(m, &data.rects[..count])
}

/// Per-monitor fps ceilings. Zero means fully covered, i64::MAX means unrestricted.
pub fn frame_limits(monitors: &[RECT]) -> Vec<i64> {
    monitors
        .iter()
        .map(|m| unsafe {
            let mut c = Coverage { region: CreateRectRgn(m.left, m.top, m.right, m.bottom) };
            let _ = EnumWindows(Some(subtract_window), LPARAM(&mut c as *mut Coverage as isize));
            let mut b = RECT::default();
            let kind = GetRgnBox(c.region, &mut b);
            let limit = if kind == NULLREGION { 0 } else { region_limit(m, c.region) };
            let _ = DeleteObject(c.region.into());
            limit
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::RemoteDesktop::{WTSActive, WTS_SESSIONSTATE_UNKNOWN, WTS_SESSIONSTATE_UNLOCK};

    #[test]
    fn a_copy_started_on_the_lock_screen_starts_locked() {
        assert_eq!(session_start(WTSActive, WTS_SESSIONSTATE_LOCK as i32), (true, false));
        assert_eq!(session_start(WTSActive, WTS_SESSIONSTATE_UNLOCK as i32), (false, false));
        assert_eq!(session_start(WTSActive, WTS_SESSIONSTATE_UNKNOWN as i32), (false, false));
    }

    #[test]
    fn a_disconnected_session_starts_away() {
        assert_eq!(session_start(WTSDisconnected, WTS_SESSIONSTATE_UNLOCK as i32), (false, true));
    }

    #[test]
    fn gdi_counts_both_sides_of_a_centered_window() {
        let m = RECT { left: -100, top: 0, right: 0, bottom: 100 };
        unsafe {
            let region = CreateRectRgn(-100, 0, 0, 100);
            let center = CreateRectRgn(-95, 0, -5, 100);
            let _ = CombineRgn(Some(region), Some(region), Some(center), RGN_DIFF);
            let limit = region_limit(&m, region);
            let _ = DeleteObject(center.into());
            let _ = DeleteObject(region.into());
            assert_eq!(limit, 3);
        }
    }

    /// Prints whether each monitor shows any desktop right now; run it with windows maximized
    /// and not: `cargo test --lib -- --ignored --nocapture desktop_coverage`
    #[test]
    #[ignore]
    fn desktop_coverage() {
        let mut rects: Vec<RECT> = Vec::new();
        unsafe extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
            let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetMonitorInfoW(m, &mut info).as_bool() {
                (*(out.0 as *mut Vec<RECT>)).push(info.rcMonitor);
            }
            TRUE
        }
        unsafe {
            let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut rects as *mut Vec<RECT> as isize));
        }
        let t = std::time::Instant::now();
        let shows = frame_limits(&rects);
        println!("checked in {:?}", t.elapsed());
        for (r, s) in rects.iter().zip(shows) {
            println!("{}x{} at {},{}: {}", r.right - r.left, r.bottom - r.top, r.left, r.top, s);
        }
    }
}
