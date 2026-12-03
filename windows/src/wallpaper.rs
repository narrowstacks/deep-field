//! The live wallpaper: one borderless child window per monitor behind the desktop icons, each
//! rendering the scene at (screen pixels / pixelSize) and scaling it up with nearest-neighbor
//! filtering (after App/WallpaperWindow.swift and DeepFieldKit/Rendering/SceneLayerDriver.swift).
//!
//! Windows draws the desktop icons in a SHELLDLL_DefView window. Sending Progman the
//! undocumented 0x052C message makes Explorer split a WorkerW window off behind the icons; a
//! window parented to it shows between the wallpaper and the icons. On Windows 11 24H2 and
//! later that WorkerW is a child of Progman instead of a top-level window, and our window goes
//! into Progman just below the icon view.
//!
//! Explorer restarting takes those windows, and ours inside them, with it; it says so by
//! broadcasting TaskbarCreated when it's back, and the screens are made again then (or, if that
//! is missed, when a screen's window is found gone). A display change is acted on once the
//! displays have settled, and a periodic check makes the windows again if the monitors or a
//! window's place no longer match what was built. A lost swap chain is configured again, and a
//! lost GPU device (driver update or reset) gets a new renderer, with backoff.
//!
//! What each screen draws and when, transitions, pacing, the pause policy and the schedule runner
//! are `deepfield_desktop::frame_loop`'s; this is the windows, the messages and the loop.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use raw_window_handle::{RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Threading::{
    CancelWaitableTimer, CreateWaitableTimerExW, SetWaitableTimer, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, INFINITE,
    TIMER_ALL_ACCESS,
};
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::*;

use deepfield_desktop::frame_loop::{
    desktop_clock, frame_interval, gpu_name, idle_wait, loop_sleep, next_frame, remake_renderer, schedule_changed,
    software_note, start_transition, FrameGaps, FramePanics, Pane, PausedLook, Rebuild, COVER_CHECK, IDLE_TICK,
};
use deepfield_desktop::supervise::{bug_note, last_run_note};
use deepfield_desktop::tray_menu::{no_gpu_note, wallpaper_note};
use deepfield_desktop::unclean_exit;
pub use deepfield_desktop::frame_loop::frame_rate_choices;

use crate::config::WallpaperConfig;
use crate::config_store::{ConfigStore, PatchError};
use crate::events::EventSchedule;
use crate::recovery::{
    check_placement, plan_screens, renderer_backoff, Backoff, DisplaySettle, Placement, PlacementFixes, Recovery,
    RestoreOwed, Step, PLACEMENT_ATTEMPTS, RENDERER_ATTEMPTS,
};
use crate::renderer::{Purpose, Renderer};
use crate::transition::TransitionStyle;
use crate::presets::PresetStore;
use crate::schedule::{self, ScheduleState, ScheduleStore, SystemCalendar};
use crate::tray::{Problem, Tray, TrayAction};
use crate::view::View;

/// Where wallpaper windows go: the window to parent to, and (24H2+) the icon view to stay below.
struct DesktopHost {
    parent: HWND,
    below: Option<HWND>,
}

unsafe extern "system" fn find_worker(top: HWND, out: LPARAM) -> BOOL {
    // the WorkerW that matters is the one right after the top-level window holding the icons
    if let Ok(_view) = FindWindowExW(top, HWND::default(), w!("SHELLDLL_DefView"), PCWSTR::null()) {
        if let Ok(worker) = FindWindowExW(HWND::default(), top, w!("WorkerW"), PCWSTR::null()) {
            *(out.0 as *mut HWND) = worker;
        }
    }
    TRUE
}

fn find_desktop_host() -> Option<DesktopHost> {
    unsafe {
        let progman = FindWindowW(w!("Progman"), PCWSTR::null()).ok()?;
        // ask Explorer to create the WorkerW behind the icons (harmless if it already exists)
        let mut result = 0usize;
        SendMessageTimeoutW(progman, 0x052C, WPARAM(0xD), LPARAM(0x1), SMTO_NORMAL, 1000, Some(&mut result));
        // Windows 11 24H2+: the icon view and the WorkerW are both children of Progman
        if let Ok(view) = FindWindowExW(progman, HWND::default(), w!("SHELLDLL_DefView"), PCWSTR::null()) {
            if FindWindowExW(progman, HWND::default(), w!("WorkerW"), PCWSTR::null()).is_ok() {
                return Some(DesktopHost { parent: progman, below: Some(view) });
            }
        }
        let mut worker = HWND::default();
        let _ = EnumWindows(Some(find_worker), LPARAM(&mut worker as *mut HWND as isize));
        if !worker.is_invalid() {
            return Some(DesktopHost { parent: worker, below: None });
        }
        None
    }
}

unsafe extern "system" fn collect_monitor(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    if GetMonitorInfoW(m, &mut info).as_bool() {
        (*(out.0 as *mut Vec<RECT>)).push(info.rcMonitor);
    }
    TRUE
}

/// Each display's refresh rate in Hz (NSScreen.maximumFramesPerSecond on the Mac). Windows
/// reports 0 or 1 for a display left at its hardware default; those are left out.
pub fn display_rates() -> Vec<i64> {
    let mut rates = Vec::new();
    for i in 0.. {
        let mut dd = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        if !unsafe { EnumDisplayDevicesW(PCWSTR::null(), i, &mut dd, 0) }.as_bool() {
            break;
        }
        if dd.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP == 0 {
            continue;
        }
        let mut dm = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
        if unsafe { EnumDisplaySettingsW(PCWSTR(dd.DeviceName.as_ptr()), ENUM_CURRENT_SETTINGS, &mut dm) }.as_bool()
            && dm.dmDisplayFrequency > 1
        {
            rates.push(dm.dmDisplayFrequency as i64);
        }
    }
    rates
}

/// Every monitor's rectangle in virtual-screen pixels.
fn monitors() -> Vec<RECT> {
    let mut rects: Vec<RECT> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(HDC::default(), None, Some(collect_monitor), LPARAM(&mut rects as *mut Vec<RECT> as isize));
    }
    rects
}

/// A rectangle as a comparable value, for `plan_screens` and `check_placement`.
type RectKey = (i32, i32, i32, i32);

fn rect_key(r: &RECT) -> RectKey {
    (r.left, r.top, r.right, r.bottom)
}

/// Every monitor's rectangle, each once.
fn monitor_keys() -> Vec<RectKey> {
    let mut keys: Vec<RectKey> = Vec::new();
    for k in monitors().iter().map(rect_key) {
        if !keys.contains(&k) {
            keys.push(k);
        }
    }
    keys
}

/// Sent by `deepfield --quit` to a running copy.
const WM_DEEPFIELD_QUIT: u32 = WM_APP + 2;
/// The registered TaskbarCreated message, which Explorer broadcasts to top-level windows (the
/// hidden system window here) when it starts again. 0 until registered.
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
/// Set by `wndproc` when the displays change or Explorer restarts, and read by the loop. A flag
/// rather than a thread message: a modal loop (a message box) running at the time
/// would take a thread message off the queue and drop it, and the change would be missed.
static REBUILD_REQUESTED: AtomicBool = AtomicBool::new(false);
/// Set once the session's end has put the desktop back and logged the quit, so the loop's own
/// exit doesn't do either again.
static SESSION_ENDED: AtomicBool = AtomicBool::new(false);

/// Whether a frame drawn is still behind the desktop icons (`Recovery::restore_owed`), the one
/// flag every path that puts the desktop back consults, so it is done once and only when owed:
/// setting the picture again re-sets the background and moves a slideshow on. Set once the loop's
/// recovery is made; nothing is drawn before that.
static RESTORE_OWED: OnceLock<RestoreOwed> = OnceLock::new();

/// Whether a restore is owed now, without settling it (the crash handler's record line).
pub fn restore_owed() -> bool {
    RESTORE_OWED.get().is_some_and(RestoreOwed::get)
}

/// Whether a restore is owed, settling it, so no other path does it again.
pub fn take_restore_owed() -> bool {
    RESTORE_OWED.get().is_some_and(RestoreOwed::take)
}

/// Set once the loop has stopped taking requests and begun quitting, so the tray's thread, after
/// Quit, gives it longer before deciding it's stuck (`tray_menu::quit_is_stuck`).
static LOOP_QUITTING: AtomicBool = AtomicBool::new(false);

/// Whether the loop has begun quitting.
pub fn loop_quitting() -> bool {
    LOOP_QUITTING.load(Ordering::SeqCst)
}

fn begin_quit() {
    LOOP_QUITTING.store(true, Ordering::SeqCst);
}

/// Set while the loop's own quit is setting the desktop picture again, after it took the owed
/// flag. A restore cut off by `quit_stuck_loop` (Explorer stalling it past the limit) is still
/// owed, so the helper does it.
static RESTORING: AtomicBool = AtomicBool::new(false);

/// Who finishes the quit: the loop, once its teardown is done (`loop_finished_quit`), or the
/// tray's thread (`quit_stuck_loop`). Only the first touches the record, so the loop can't remove
/// the record the tray just wrote, nor the tray end one the loop has settled.
static QUIT_OWNER: AtomicU8 = AtomicU8::new(QUIT_OWNER_NONE);
const QUIT_OWNER_NONE: u8 = 0;
const QUIT_OWNER_LOOP: u8 = 1;
const QUIT_OWNER_TRAY: u8 = 2;

/// The loop's quit ends with `running`: its record is removed as it drops, unless the tray's
/// thread has already claimed the quit and written the record for its helper, which is then kept.
/// False then: the tray's thread is ending the process and has logged the quit.
fn loop_finished_quit(running: unclean_exit::Running) -> bool {
    let ours = QUIT_OWNER.compare_exchange(QUIT_OWNER_NONE, QUIT_OWNER_LOOP, Ordering::SeqCst, Ordering::SeqCst).is_ok();
    if ours {
        drop(running);
    } else {
        std::mem::forget(running);
    }
    ours
}

/// Quit from the tray when the loop didn't act on it within `waited` (stuck in a driver call, say):
/// called on the tray's thread once its icon is gone, it ends the process. The desktop picture is
/// owed back only if a frame is behind the icons (or the loop's own restore was under way), and is
/// set by the crash filter's helper once this process has ended: our windows belong to the loop's
/// thread and can't be hidden from here, and setting it while they cover the desktop would leave
/// the last frame behind them. The record says what happened, for the next launch's log (not the
/// tray: it isn't a crash). TerminateProcess rather than an exit that runs DLL teardown, which a
/// thread stuck in a driver may hold a lock for.
pub fn quit_stuck_loop(waited: Duration) -> ! {
    use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
    let ours = QUIT_OWNER.compare_exchange(QUIT_OWNER_NONE, QUIT_OWNER_TRAY, Ordering::SeqCst, Ordering::SeqCst).is_ok();
    // the loop finished its quit just now: its record and restore are settled, and the process is ending
    if ours {
        let record = unclean_exit::path();
        let secs = waited.as_secs();
        if take_restore_owed() || RESTORING.load(Ordering::SeqCst) {
            log_error!("Quit: the wallpaper's loop didn't quit within {secs} s; ending the process, then setting the \
                        desktop picture again");
            unclean_exit::append(&record, unclean_exit::HUNG_QUIT);
            // the state line last, which the helper reads
            unclean_exit::append(&record, unclean_exit::SHOWING);
            if !crate::crash::start_restore_helper() {
                // the last frame may stay behind the icons until the desktop repaints, but the next
                // launch sets the picture again, since the record says so
                log_error!("the desktop picture helper couldn't start; the next launch puts the desktop picture back");
            }
        } else {
            log_error!("Quit: the wallpaper's loop didn't quit within {secs} s; ending the process");
            unclean_exit::end(&record);
        }
        log_info!("quit");
    }
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), 0);
    }
    std::process::exit(0)
}

/// What quitting does, done inside `WM_ENDSESSION` while the process still has the time. The
/// record and the log line go first: the desktop picture's COM calls can stall at shutdown, and a
/// process ended then must not leave a record that reads as a crash. The wallpaper windows are
/// hidden before restoring, as the loop's exit drops them first, so the repainted desktop isn't
/// left under our last frame.
fn end_session() {
    if !SESSION_ENDED.swap(true, Ordering::SeqCst) {
        log_info!("the session is ending");
        unclean_exit::end(&unclean_exit::path());
        log_info!("quit");
        hide_screens();
        if take_restore_owed() {
            restore_desktop();
        }
    }
}

unsafe extern "system" fn hide_screen(hwnd: HWND, _: LPARAM) -> BOOL {
    let mut class = [0u16; 64];
    let n = GetClassNameW(hwnd, &mut class) as usize;
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    let child = GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CHILD.0 != 0;
    if child && pid == std::process::id() && String::from_utf16_lossy(&class[..n]) == "DeepFieldWallpaper" {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
    TRUE
}

/// Hides this process's wallpaper windows, which live inside Explorer's desktop windows. Hidden
/// rather than destroyed: their GPU surfaces still point at them until the loop drops the screens.
fn hide_screens() {
    unsafe {
        let _ = EnumChildWindows(GetDesktopWindow(), Some(hide_screen), LPARAM(0));
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // displays added, removed or rearranged: the windows are rebuilt from the main loop
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            REBUILD_REQUESTED.store(true, Ordering::Relaxed);
            LRESULT(0)
        }
        // Explorer restarted, with a new desktop window to put ours in
        _ if msg != 0 && msg == TASKBAR_CREATED.load(Ordering::Relaxed) => {
            REBUILD_REQUESTED.store(true, Ordering::Relaxed);
            LRESULT(0)
        }
        // `taskkill` without /F, and Restart Manager when an install finds the tray menu open,
        // close the hidden system window; left to DefWindowProcW that destroys it and the process
        // runs on without its notifications, so it quits instead
        WM_DEEPFIELD_QUIT | WM_CLOSE => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        // Restart Manager (an install or update): Explorer stays and the process is asked to
        // go, so the loop's own exit tears down and restores as for any quit
        WM_ENDSESSION if wp.0 != 0 && lp.0 as u32 & ENDSESSION_CLOSEAPP != 0 => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        // sign-out or shutdown: the process may be ended as soon as this returns, so the desktop
        // goes back and the last log line is written now, not when the loop gets the quit message
        WM_ENDSESSION if wp.0 != 0 => {
            end_session();
            PostQuitMessage(0);
            LRESULT(0)
        }
        // nothing to save, so the session may always end
        WM_QUERYENDSESSION => LRESULT(1),
        WM_ERASEBKGND => LRESULT(1),
        // the displays sleeping, the session locking or switching users (crate::visibility)
        _ if crate::visibility::handle_message(msg, wp, lp) => LRESULT(1),
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// One monitor's wallpaper: its window, and the pane that draws to it (its view, and whether a
/// frame is due).
pub struct Screen {
    /// the monitor's rectangle in virtual-screen pixels, for whether windows cover it
    monitor: RECT,
    pane: Pane,
    /// It presented a frame since it was made (`Recovery::screens_shown`).
    shown: bool,
    /// After `pane`, so its surface is dropped before the window it draws to is destroyed.
    window: OwnedWindow,
}

impl Screen {
    fn new(r: &Renderer, host: &DesktopHost, rect: RECT) -> Option<Screen> {
        unsafe {
            let instance = GetModuleHandleW(None).ok()?;
            // the host's client coordinates start at the virtual screen's top left
            let mut pts = [POINT { x: rect.left, y: rect.top }];
            MapWindowPoints(HWND::default(), host.parent, &mut pts);
            let (w, h) = ((rect.right - rect.left) as u32, (rect.bottom - rect.top) as u32);
            let hwnd = CreateWindowExW(
                WS_EX_NOACTIVATE,
                w!("DeepFieldWallpaper"),
                w!("Deep Field"),
                WS_CHILD | WS_CLIPSIBLINGS,
                pts[0].x, pts[0].y, w as i32, h as i32,
                host.parent,
                HMENU::default(),
                instance,
                None,
            )
            .map_err(|e| log_warn!("no wallpaper window for the display at {},{}: {e}", rect.left, rect.top))
            .ok()?;
            // destroyed if anything below fails or panics, rather than left over the monitor
            let window = OwnedWindow(hwnd);
            if let Some(view) = host.below {
                // just below the icons, above Explorer's own wallpaper layer
                let _ = SetWindowPos(hwnd, view, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
            let mut handle = Win32WindowHandle::new(std::num::NonZeroIsize::new(hwnd.0 as isize)?);
            handle.hinstance = std::num::NonZeroIsize::new(instance.0 as isize);
            let surface = r
                .instance
                .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                    raw_display_handle: Some(RawDisplayHandle::Windows(WindowsDisplayHandle::new())),
                    raw_window_handle: RawWindowHandle::Win32(handle),
                })
                .map_err(|e| log_warn!("no GPU surface for the display at {},{}: {e}", rect.left, rect.top))
                .ok()?;
            let view = View::new(r, surface, (w, h))
                .map_err(|e| log_warn!("the display at {},{} can't show the wallpaper: {e}", rect.left, rect.top))
                .ok()?;
            // shown only now that it can draw, so a display that can't isn't given a window that
            // flashes up and goes at every attempt
            let _ = ShowWindow(hwnd, SW_SHOWNA);
            Some(Screen { monitor: rect, pane: Pane::new(view), shown: false, window })
        }
    }

    /// False once its window is gone: Explorer took it down with the desktop window it was in.
    fn alive(&self) -> bool {
        unsafe { IsWindow(self.window.0).as_bool() }
    }

    /// Where its window is now, in virtual-screen pixels; None when that can't be read.
    fn window_rect(&self) -> Option<RECT> {
        let mut r = RECT::default();
        unsafe { GetWindowRect(self.window.0, &mut r) }.ok().map(|_| r)
    }
}

/// What MsgWaitForMultipleObjects returns when its time ran out (WAIT_TIMEOUT).
const WAIT_TIMEOUT_CODE: u32 = 0x102;

/// A high-resolution waitable timer that ends the loop's wait at the next frame's time. A plain
/// wait timeout lands on the system's 15.6 ms tick, so frames would come unevenly and high frame
/// rates would never be reached; nothing else paces frames under Mailbox present.
struct FrameTimer(HANDLE);

impl FrameTimer {
    /// None before Windows 10 1803, which lacks high-resolution timers; the wait's millisecond
    /// timeout paces frames then, as it did before.
    fn new() -> Option<FrameTimer> {
        let flags = CREATE_WAITABLE_TIMER_HIGH_RESOLUTION;
        match unsafe { CreateWaitableTimerExW(None, PCWSTR::null(), flags, TIMER_ALL_ACCESS.0) } {
            Ok(h) => Some(FrameTimer(h)),
            Err(e) => {
                log_info!("no high-resolution timer ({e}); frames are paced by the system timer");
                None
            }
        }
    }

    /// Sets it to signal `due_100ns` from now. Setting it again also clears a signal the last
    /// wait didn't take (a message woke it first).
    fn set(&self, due_100ns: i64) -> bool {
        // a negative due time is relative to now
        let due = -due_100ns;
        unsafe { SetWaitableTimer(self.0, &due, 0, None, None, false) }.is_ok()
    }

    /// Stops a pending due time. While one is pending Windows runs its clock at the fastest
    /// rate, which costs battery, so an idle wait must not leave the last frame's set behind.
    fn cancel(&self) {
        unsafe {
            let _ = CancelWaitableTimer(self.0);
        }
    }
}

impl Drop for FrameTimer {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// A window destroyed when dropped, including on an early return or a panic partway through
/// making a screen, so no black window is left over a monitor.
struct OwnedWindow(HWND);

impl Drop for OwnedWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

/// Gives each monitor a window and surface: screens whose window lives and whose monitor is
/// still there are kept (`plan_screens`), and the other monitors get new ones. None are made
/// when the desktop window isn't there (Explorer not running or still starting) or the GPU is
/// lost, and a monitor whose surface fails is left without; the main loop tries again later. A
/// panic (wgpu's, configuring a surface on a device lost meanwhile, or any other) is reported to
/// `recovery` as a GPU failure, so it goes through the renderer's attempt limit. Returns the
/// monitors it built for, for whether every one has its screen and for `check_placement`.
fn build_screens(r: &Renderer, recovery: &mut Recovery, screens: &mut Vec<Screen>) -> Vec<RectKey> {
    let keys = monitor_keys();
    let have: Vec<_> = screens.iter().map(|s| (rect_key(&s.monitor), s.alive())).collect();
    let plan = plan_screens(&keys, &have);
    let mut keep = plan.keep.iter();
    screens.retain(|_| keep.next().copied().unwrap_or(false));
    let count = screens.len() + plan.make.len();
    if r.is_lost() {
        screens.clear();
        return keys;
    }
    if plan.make.is_empty() {
        return keys;
    }
    let Some(host) = find_desktop_host() else {
        log_warn!("could not find the desktop window behind the icons");
        return keys;
    };
    let missing: Vec<RECT> =
        plan.make.iter().map(|&(left, top, right, bottom)| RECT { left, top, right, bottom }).collect();
    // screens made before a panic drop as it unwinds, and each destroys its window
    match catch_unwind(AssertUnwindSafe(|| missing.iter().filter_map(|m| Screen::new(r, &host, *m)).collect::<Vec<_>>())) {
        Ok(made) => {
            if made.len() < missing.len() {
                log_warn!("{} of {} displays have no wallpaper; trying again later", missing.len() - made.len(), count);
            }
            screens.extend(made);
        }
        Err(_) => {
            log_error!("making the wallpaper windows failed");
            recovery.gpu_failed();
        }
    }
    keys
}

/// Whether every monitor (`monitor_count`, how many the last `build_screens` found, None before
/// one since the displays changed) has its screen and every screen's window still exists. With no
/// monitors there's nothing to show, which isn't a failure to report.
fn screens_ok(screens: &[Screen], monitor_count: Option<usize>) -> bool {
    match monitor_count {
        None => false,
        Some(0) => screens.is_empty(),
        Some(n) => screens.len() == n && screens.iter().all(|s| s.alive()),
    }
}

/// Compares the monitors and each screen's window with what the screens were built for
/// (`check_placement`).
fn placement(screens: &[Screen], built: &[RectKey]) -> Placement {
    let windows: Vec<_> =
        screens.iter().map(|s| (rect_key(&s.monitor), s.window_rect().map(|r| rect_key(&r)))).collect();
    check_placement(&monitor_keys(), built, &windows)
}

/// Show on Desktop: a window per monitor, or none and the desktop picture back. The process
/// keeps running either way, for the tray icon and the schedule. Either way is a fresh start
/// for the recovery's attempt counts. Turned on, the loop's recovery step makes the windows, so
/// none are made while a GPU failure waits for a new renderer.
fn set_on_desktop(on: bool, screens: &mut Vec<Screen>, recovery: &mut Recovery) {
    recovery.fresh_start();
    if !on {
        take_down(screens, recovery);
    }
}

/// Drops the screens and, if a frame was drawn since it was last done, sets the desktop picture
/// again, which Explorer otherwise keeps covered by that frame. Also when the screens are
/// already gone: a display change drops them without restoring, expecting new ones.
fn take_down(screens: &mut Vec<Screen>, recovery: &mut Recovery) {
    screens.clear();
    if recovery.take_restore() {
        restore_desktop();
    }
}

/// The primary display's size in pixels (the process is per-monitor DPI aware), which the lock
/// screen still is rendered at.
fn primary_size() -> (u32, u32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN).max(1) as u32, GetSystemMetrics(SM_CYSCREEN).max(1) as u32) }
}

/// Explorer keeps the last frame we drew behind the icons; setting the background again as the
/// user has it repaints it (`crate::desktop_picture`).
pub fn restore_desktop() {
    crate::desktop_picture::restore();
}

/// Battery saver on: the frame rate caps at 12, like Low Power Mode on a Mac.
fn power_saving() -> bool {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).is_ok() && s.SystemStatusFlag == 1 }
}

/// Updates which screens show any desktop (the Mac's occlusion state): a screen under a
/// maximized or full-screen window, or a stack of them, stops drawing.
fn update_uncovered(screens: &mut [Screen]) {
    if crate::visibility::ignore_occlusion() {
        screens.iter_mut().for_each(|s| s.pane.uncovered = true);
        return;
    }
    let rects: Vec<RECT> = screens.iter().map(|s| s.monitor).collect();
    for (s, shows) in screens.iter_mut().zip(crate::visibility::uncovered(&rects)) {
        if s.pane.uncovered != shows {
            let m = s.monitor;
            log_debug!("{} drawing on the display at {},{} (covered: {})", if shows { "resume" } else { "stop" }, m.left, m.top,
                       !shows);
        }
        // a paused screen that was covered may have lost its picture, so it draws once more
        s.pane.needs_draw |= shows && !s.pane.uncovered;
        s.pane.uncovered = shows;
    }
}

pub fn run() -> Result<(), String> {
    // Opening it again while it runs opens Customize, as reopening the Mac app does.
    if !crate::app_state::claim_wallpaper() {
        crate::tray::open_customize();
        return Ok(());
    }
    // This run's record, removed however the run ends but a hard crash; one the last run left
    // means it crashed or was killed (or lost power), which the log says, and the tray too for a
    // crash, for a few minutes.
    let launched = Instant::now();
    let record = unclean_exit::path();
    let started = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (mut running, last_run) = unclean_exit::Running::begin(
        record.clone(),
        &format!("Deep Field {} started at {started} (Unix time), process {}", env!("DEEPFIELD_VERSION"), std::process::id()),
    );
    crate::crash::install(&record);
    let crashed_last_time = last_run.as_ref().is_some_and(|l| l.crashed);
    if let Some(last) = &last_run {
        log_warn!("the last run ended without quitting: {}", last.text);
        // its last frame may still be behind the icons, unless the crash filter's helper saw to it
        if last.needs_restore() {
            restore_desktop();
        }
    }
    // The command line's pipe goes up first, so a command sent while the renderer starts waits
    // for its answer instead of finding the wallpaper missing. Requests queue until the loop runs.
    let main_thread = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
    let control = crate::control::Server::start(main_thread);
    // On a first launch the desktop stays as it was until the welcome guide says otherwise.
    // Worked out before the config store writes its defaults.
    if crate::app_state::is_first_launch() {
        if let Err(e) = crate::app_state::AppState::first_launch().save() {
            log_error!("couldn't save the app state: {e}");
        }
    }
    let mut on_desktop = crate::app_state::AppState::load().wallpaper_enabled;
    // DEEPFIELD_TEST_CRASH=av|overflow crashes here, to try the crash filter (`crate::crash`)
    if let Ok(how) = std::env::var("DEEPFIELD_TEST_CRASH") {
        crate::crash::crash_now(&how);
    }
    let mut app_state = crate::app_state::Watcher::new();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: w!("DeepFieldWallpaper"),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            ..Default::default()
        };
        RegisterClassW(&class);
        TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::Relaxed);
    }
    // display power, session and display-change notifications go to top-level windows only
    let _system_window = crate::visibility::watch_system();
    let mut store = ConfigStore::load();
    // WinSparkle, in an installed copy; it can ask this loop to quit so its installer can run
    let updater = crate::updater::Updater::start(main_thread);
    // the tray first, so a GPU that isn't ready yet shows there; None: quit while waiting for it
    let Some(tray) = make_tray(&store.config, updater.is_some(), main_thread, &control)? else {
        drop(updater);
        if !SESSION_ENDED.load(Ordering::SeqCst) {
            log_info!("quit");
        }
        return Ok(());
    };
    tray.set_problem(Problem::LastRun, last_run_note(crashed_last_time, launched.elapsed()));
    if let Some(e) = &store.unreadable {
        tray.set_problem(Problem::Config, Some(&store.unreadable_note(e)));
    }
    let mut presets = crate::presets::PresetStore::load();
    let last_run = || last_run_note(crashed_last_time, launched.elapsed());
    let Some(mut r) = first_renderer(&tray, &mut store, &presets, updater.as_ref(), &control, &mut on_desktop, &last_run)
    else {
        begin_quit();
        drop(updater);
        if loop_finished_quit(running) && !SESSION_ENDED.load(Ordering::SeqCst) {
            log_info!("quit");
        }
        return Ok(());
    };
    log_info!("rendering on {}", gpu_name(&r));
    // every scene ready before it is picked, the current one first
    r.warm(store.config.scene, &Renderer::scene_formats(&store.config), 6);
    // a CPU adapter ray-marches every scene on this thread, so say why the wallpaper is slow
    tray.set_problem(Problem::Gpu, software_note(&r));
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
    let events = EventSchedule::new(seed);
    // making the renderer or the screens again after Explorer restarts or the GPU fails
    let mut recovery = Recovery::default();
    let _ = RESTORE_OWED.set(recovery.restore_owed());
    // frames that panic on a bug, which stop the wallpaper until the look changes
    let mut frame_panics = FramePanics::default();
    let mut screens = Vec::new();
    // the monitors the last `build_screens` found; None since the displays changed
    let mut built: Option<Vec<RectKey>> = None;
    // a display change waiting for the displays to settle, and the backoff on fixing what the
    // periodic placement check finds
    let mut settle = DisplaySettle::default();
    let mut placement_fixes = PlacementFixes::default();
    if on_desktop {
        built = Some(build_screens(&r, &mut recovery, &mut screens));
    }
    tray.update_desktop(on_desktop);
    // the guide again, until it is finished or the desktop turned on another way (the tray's Show
    // on Desktop may have been used while the renderer started)
    if crate::app_state::AppState::load().guide_due() {
        crate::tray::request_customize("welcome");
    }
    let mut lock_screen = crate::lock_screen::LockScreenStill::start(&store.config, crate::lock_screen::WinRtLockScreen);
    let mut location = crate::location::LocationProvider::start(crate::location::locate);
    let mut schedules = ScheduleStore::load();
    let mut sched_state = ScheduleState::load_from(&ScheduleState::path());
    tray.update_schedule(schedules.schedule());
    tray.set_problem(Problem::Schedule, schedules.problem().as_deref());
    // the first switch cuts straight over, since nothing is on screen yet
    if let Some(saved) = run_schedule(&schedules, &mut sched_state, &mut store, &presets, &mut screens, &r, false) {
        report_save(&tray, &store, saved);
    }
    let mut paused = false;
    let mut next = Instant::now();
    let mut last_config_check = Instant::now();
    let mut demos = crate::demo::DemoWatcher::default();
    crate::demo::record_wallpaper_clock(r.elapsed());
    // the display link never ticks faster than its display on the Mac; with Mailbox nothing
    // here holds frames back, so the fastest display's refresh rate caps the frame rate
    let mut fastest_display = display_rates().into_iter().max().unwrap_or(60);
    let mut last_cover_check = Instant::now() - COVER_CHECK;
    let mut desktop_was_hidden = false;
    // DEEPFIELD_TEST_GPU_LOSS=SECONDS destroys the GPU device once, that long after start, to
    // try the recovery without a driver reset
    let mut test_gpu_loss = std::env::var("DEEPFIELD_TEST_GPU_LOSS").ok().and_then(|s| s.parse::<f64>().ok())
        .filter(|s| s.is_finite() && *s >= 0.0)
        .map(|s| Instant::now() + Duration::from_secs_f64(s));

    // whether the last pass drew, the look a paused screen last showed, and what the loop did in
    // the last second
    let mut drawing = true;
    let mut woke_in_wait = false;
    let mut paused_look = PausedLook::new(&store.config);
    let (mut wakeups, mut frames, mut wakeup_log) = (0u32, 0u32, Instant::now());
    let mut frame_gaps = FrameGaps::default();
    let mut frame_timer = FrameTimer::new();
    // whether the next wait is a frame at a full rate, the only one worth the high-resolution
    // timer; idle waits and the 12 fps power-saving rate keep the plain timeout
    let mut fine_pacing = false;

    'run: loop {
        // whether a message arrived: it may have changed what shows
        let mut woke = woke_in_wait;
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
                woke = true;
                if msg.message == WM_QUIT {
                    break 'run;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        // the displays changed or Explorer restarted, also while a menu's modal loop ran
        if REBUILD_REQUESTED.swap(false, Ordering::Relaxed) {
            settle.changed(Instant::now());
        }
        if settle.take_due(Instant::now()) {
            // made again by the recovery step below, unless a GPU failure is pending
            log_info!("the displays changed; making the wallpaper windows again");
            screens.clear();
            built = None;
            recovery.fresh_start();
            placement_fixes.reset();
            fastest_display = display_rates().into_iter().max().unwrap_or(60);
            woke = true;
        }
        // a tray thread that ended on a bug: the icon is made again, with backoff
        tray.supervise();
        while let Some(action) = tray.poll() {
            match action {
                TrayAction::ToggleWallpaper => {
                    on_desktop = !on_desktop;
                    log_info!("Show on Desktop {}", if on_desktop { "on" } else { "off" });
                    crate::app_state::AppState::update(|s| s.set_on_desktop(on_desktop));
                    set_on_desktop(on_desktop, &mut screens, &mut recovery);
                    frame_panics.reset();
                    tray.update_desktop(on_desktop);
                }
                TrayAction::Customize => crate::tray::open_customize(),
                TrayAction::Scene(s) => change_config(&tray, &mut store, |c| c.set_scene(s)),
                TrayAction::ToggleLockScreen => change_config(&tray, &mut store, |c| c.lock_screen_still = !c.lock_screen_still),
                TrayAction::PixelSize(n) => change_config(&tray, &mut store, |c| c.pixel_size = n),
                TrayAction::Preset(id) => {
                    if let Some(p) = presets.by_id(&id) {
                        change_config(&tray, &mut store, |c| *c = p.applied(c));
                    }
                }
                TrayAction::Request(r) => crate::tray::request_customize(r),
                TrayAction::ToggleSchedule => {
                    if schedules.schedule().entries.is_empty() {
                        crate::tray::request_customize("show-schedule");
                    } else {
                        let mut s = schedules.schedule().clone();
                        s.enabled = !s.enabled;
                        if let Some(old) = schedules.set(s) {
                            schedule_changed(&old, &schedules, &mut sched_state);
                            if let Some(saved) = run_schedule(&schedules, &mut sched_state, &mut store, &presets,
                                                              &mut screens, &r, true) {
                                report_save(&tray, &store, saved);
                            }
                        }
                    }
                    tray.update_schedule(schedules.schedule());
                }
                TrayAction::SkipSchedule => {
                    if let Some(s) = schedules.schedule().skipped(schedule::now(), &SystemCalendar) {
                        if let Some(old) = schedules.set(s) {
                            schedule_changed(&old, &schedules, &mut sched_state);
                            if let Some(saved) = run_schedule(&schedules, &mut sched_state, &mut store, &presets,
                                                              &mut screens, &r, true) {
                                report_save(&tray, &store, saved);
                            }
                        }
                    }
                }
                TrayAction::TogglePause => paused = !paused,
                TrayAction::EditSettings => crate::tray::open_in_background(store.path().clone().into_os_string()),
                TrayAction::ShowLogs => crate::troubleshooting::show_logs(),
                TrayAction::ToggleVerbose => {
                    crate::troubleshooting::set_verbose(!crate::log::verbose());
                    tray.update_verbose(crate::log::verbose());
                }
                TrayAction::ToggleIgnoreOcclusion => {
                    crate::visibility::set_ignore_occlusion(!crate::visibility::ignore_occlusion_setting());
                    tray.update_ignore_occlusion();
                    // the screens' covered state is worked out again on the next pass
                    last_cover_check = Instant::now() - COVER_CHECK;
                }
                TrayAction::CopyDiagnostics => crate::troubleshooting::copy_diagnostics(&crate::troubleshooting::State {
                    config: &store.config,
                    gpu: gpu_name(&r),
                    on_desktop,
                    paused,
                    schedule: schedules.schedule().enabled,
                    screens: screens.len(),
                }),
                TrayAction::CheckForUpdates => {
                    if let Some(u) = &updater {
                        u.check_now();
                    }
                }
                TrayAction::Quit => break 'run,
            }
            tray.update(&store.config, paused);
            tray.update_presets(&presets, &store.config);
        }
        // the update is downloaded and its installer is waiting for this process to go
        if crate::updater::Updater::quit_requested() {
            break 'run;
        }
        show_pipe(&tray, &control);
        while let Some((request, reply)) = control.try_next() {
            use crate::control::Request;
            let answer = match request {
                Request::Status => serde_json::json!({ "paused": paused, "onDesktop": on_desktop }),
                Request::Config => serde_json::json!({ "config": store.config }),
                Request::Patch { patch, fade, style } => {
                    let before = store.config.clone();
                    let result = store.patch(&patch);
                    // a patch that doesn't apply is the sender's to report; a failed save is the tray's too
                    if !matches!(result, Err(PatchError::Rejected(_))) {
                        report_save(&tray, &store, result.as_ref().map(|_| ()).map_err(|e| e.reason().to_string()));
                    }
                    match result {
                        Ok(warnings) => {
                            if fade > 0.0 {
                                let style = TransitionStyle::from_raw(&style).unwrap_or(TransitionStyle::Dissolve);
                                start_transition(panes(&mut screens), &r, &before, store.config.scene, fade, style);
                            }
                            serde_json::json!({ "config": store.config, "warnings": warnings })
                        }
                        // the sender says it couldn't save, with this as the reason
                        Err(e) => serde_json::json!({ "error": e.reason() }),
                    }
                }
                Request::Pause { paused: p } => {
                    paused = p;
                    crate::control::ok()
                }
                Request::Quit => {
                    let _ = reply.send(crate::control::ok());
                    // a moment for the reply to reach the command before the process ends
                    std::thread::sleep(Duration::from_millis(150));
                    break 'run;
                }
            };
            let _ = reply.send(answer);
            tray.update(&store.config, paused);
            tray.update_presets(&presets, &store.config);
        }
        if last_config_check.elapsed() >= IDLE_TICK {
            last_config_check = Instant::now();
            match store.reload_if_changed() {
                Ok(true) => {
                    tray.set_problem(Problem::Config, store.kept_note().as_deref());
                    tray.update(&store.config, paused);
                    tray.update_presets(&presets, &store.config);
                }
                Ok(false) => {}
                Err(e) => tray.set_problem(Problem::Config, Some(&store.unreadable_note(&e))),
            }
            // the schedule edited in the Customize window
            if let Some(old) = schedules.reload_if_changed() {
                schedule_changed(&old, &schedules, &mut sched_state);
                tray.update_schedule(schedules.schedule());
            }
            // a schedule.json that doesn't read, or the tray's own edit that couldn't be saved
            tray.set_problem(Problem::Schedule, schedules.problem().as_deref());
            // Each second, rather than only at the next switch's time: that also catches waking
            // from sleep, a new clock time or time zone, and an edit. A slot switches only once.
            if schedules.schedule().enabled {
                if let Some(saved) = run_schedule(&schedules, &mut sched_state, &mut store, &presets, &mut screens, &r,
                                                  true) {
                    report_save(&tray, &store, saved);
                }
                tray.update(&store.config, paused);
                tray.update_presets(&presets, &store.config);
            }
            // presets saved, renamed or deleted in the Customize window
            if presets.reload_if_changed() {
                tray.set_presets(&presets, &store.config);
            }
            // Live Earth's place following this PC's location
            let mut placed = store.config.clone();
            if location.tick(&mut placed) {
                change_config(&tray, &mut store, |c| *c = placed);
            }
            // the lock screen still follows the look, a few seconds after it settles; only a lost
            // GPU, not a failed still, takes the wallpaper down
            lock_screen.config_changed(&store.config);
            if !lock_screen.tick(&r, &store.config, primary_size()) {
                recovery.gpu_failed();
            }
            // the welcome guide's Set as Wallpaper
            if let Some(s) = app_state.poll() {
                if s.wallpaper_enabled != on_desktop {
                    on_desktop = s.wallpaper_enabled;
                    set_on_desktop(on_desktop, &mut screens, &mut recovery);
                    frame_panics.reset();
                    tray.update_desktop(on_desktop);
                }
            }
        }

        if test_gpu_loss.is_some_and(|t| Instant::now() >= t) {
            test_gpu_loss = None;
            log_warn!("destroying the GPU device (DEEPFIELD_TEST_GPU_LOSS)");
            r.device.destroy();
        }
        // Explorer restarted (taking our windows with its own) and TaskbarCreated was missed, the
        // desktop window wasn't there yet when last looked for, the GPU was lost, or a frame
        // failed past fixing. While the GPU is down the desktop picture shows.
        // A monitor without its screen counts as not ok, so it is tried again (only it: the
        // others are kept), with the backoff. Not while the displays settle: the screens are all
        // made again then. Nor while a bug in the look's frames has stopped it (`FramePanics`).
        let bug_stopped = frame_panics.stopped(&store.config);
        // The record says whether a crash may leave a frame behind the icons. Not once the session
        // has ended, which removed the record: writing it again would read as a crash.
        if !SESSION_ENDED.load(Ordering::SeqCst) {
            running.showing(restore_owed());
        }
        let want_screens = on_desktop && !bug_stopped;
        let step = if settle.pending() {
            Step::Idle
        } else {
            recovery.step(Instant::now(), r.is_lost(), want_screens, screens_ok(&screens, built.as_ref().map(Vec::len)))
        };
        match step {
            Step::Idle => {}
            Step::BuildScreens => built = Some(build_screens(&r, &mut recovery, &mut screens)),
            step @ (Step::RemakeRenderer | Step::Wait | Step::GiveUp) => {
                take_down(&mut screens, &mut recovery);
                if step == Step::GiveUp {
                    log_error!("the GPU failed {RENDERER_ATTEMPTS} times in a row; showing the desktop picture until the \
                                displays change, Explorer restarts or Show on Desktop is turned off and on");
                }
                if step == Step::RemakeRenderer {
                    match remake_renderer(&r, &store) {
                        Ok(fresh) => {
                            r = fresh;
                            tray.set_problem(Problem::Gpu, software_note(&r));
                            recovery.remade(on_desktop);
                            if on_desktop {
                                built = Some(build_screens(&r, &mut recovery, &mut screens));
                            }
                        }
                        Err(e) => log_warn!("no GPU yet ({e}); trying again in {:?}", recovery.renderer_delay()),
                    }
                }
            }
        }
        // the desktop window or a display that stays missing, or the GPU given up on, shows on
        // the tray until the wallpaper is back (or Show on Desktop is turned off)
        let trouble = recovery.trouble(want_screens, screens_ok(&screens, built.as_ref().map(Vec::len)));
        tray.set_problem(Problem::Wallpaper, trouble.map(|t| wallpaper_note(t, !screens.is_empty())).as_deref());
        let stopped = deepfield_desktop::supervise::stopped();
        tray.set_problem(Problem::Bug, bug_note(bug_stopped, &stopped).as_deref());
        tray.set_problem(Problem::LastRun, last_run_note(crashed_last_time, launched.elapsed()));

        // Out of frames to draw, the loop slept until a message or the idle tick. A message may
        // have changed what shows (a request, a click, power or display news), so look at once.
        if woke && !drawing {
            next = Instant::now();
        }
        let now = Instant::now();
        if now >= next {
            let hidden = crate::visibility::desktop_hidden();
            if last_cover_check.elapsed() >= COVER_CHECK {
                last_cover_check = Instant::now();
                update_uncovered(&mut screens);
                // A display change whose message was missed, or a window placed before Explorer
                // moved its desktop window: the screens are made again, with backoff in case the
                // mismatch doesn't clear.
                if let Some(b) = built.as_ref().filter(|_| on_desktop && !settle.pending()) {
                    match placement_fixes.found(Instant::now(), placement(&screens, b)) {
                        None | Some(Placement::Fine) => {}
                        Some(Placement::DisplaysChanged) => {
                            log_info!("the displays are not the ones the wallpaper windows were made for");
                            settle.changed(Instant::now());
                        }
                        Some(Placement::Misplaced(off)) => {
                            // only those: the recovery step makes them again at the next pass
                            log_info!("{} wallpaper window(s) not on their display; making them again",
                                      off.iter().filter(|&&o| o).count());
                            let mut off = off.into_iter();
                            screens.retain(|_| !off.next().unwrap_or(false));
                        }
                    }
                    if placement_fixes.take_gave_up() {
                        log_warn!("the wallpaper windows still don't match the displays after {PLACEMENT_ATTEMPTS} \
                                   attempts; leaving them until the displays change");
                    }
                }
                if hidden != desktop_was_hidden {
                    log_debug!("{} drawing (displays asleep, locked or switched user: {hidden})", if hidden { "stop" } else { "resume" });
                }
                desktop_was_hidden = hidden;
            }
            // out of sight (every screen covered, or the displays asleep, the session locked or
            // another user on the console), the shader clock may restart unseen
            let shows = !hidden && screens.iter().any(|s| s.pane.uncovered);
            desktop_clock(|k| k.seen(r.elapsed(), shows, hidden));
            // A paused wallpaper still shows a change once. Frames are only drawn for that, so
            // it's checked here.
            if paused_look.changed(paused, &store.config) {
                screens.iter_mut().for_each(|s| s.pane.needs_draw = true);
            }
            // nothing is drawn that nobody can see: not on a covered screen, and nowhere while
            // the displays sleep, the session is locked or another user has the console
            drawing = !hidden && screens.iter().any(|s| s.pane.wants_frame(paused));
            if !drawing {
                frame_gaps.stopped();
                fine_pacing = false;
                next = now + idle_wait(hidden, paused, screens.len());
            } else {
                // a CPU adapter draws on this thread, which also answers the system's messages, the
                // command line and what's clicked in the tray menu (the menu itself runs on the
                // tray's thread), so it gets the power-saving rate to leave time for them
                let slow = power_saving() || r.software();
                fine_pacing = !slow;
                next = next_frame(next, now, frame_interval(store.config.fps, fastest_display, slow));
                // Show Me in the Customize window: a stat of demo.json a frame is cheap next to a frame
                demos.poll(r.elapsed());
                let demo = demos.demo(r.elapsed());
                let elapsed = r.elapsed();
                let mut rebuild = None;
                let mut presented = false;
                // a frame panicked on a bug, not the GPU: skipped, and counted
                let mut bug = false;
                // the screens to make again: their window or their surface is gone
                let mut lost = Vec::new();
                // A frame may be presented from here on, so the restore it will need is owed, and
                // the record says so, first: a crash or a kill partway through errs toward one
                // restore too many, never a frame left behind the icons. Not once the session has
                // ended, which did its restore and removed the record.
                if !SESSION_ENDED.load(Ordering::SeqCst) {
                    recovery.drawing();
                    running.showing(restore_owed());
                }
                for (i, s) in screens.iter_mut().enumerate().filter(|(_, s)| s.pane.uncovered) {
                    // its window went with Explorer: the screens are made again at the next pass
                    if !s.alive() {
                        rebuild = Some(Rebuild::Screens);
                        lost.push(i);
                        continue;
                    }
                    // Paused partway through a transition: end on the new look. A covered screen
                    // waits until it shows again.
                    if !paused || s.pane.end_fade() || s.pane.needs_draw {
                        match s.pane.draw_guarded(&r, &store, &events, elapsed, &demo) {
                            Ok(true) => {
                                presented = true;
                                frames += 1;
                                s.pane.needs_draw = false;
                                s.shown = true;
                            }
                            Ok(false) => {}
                            Err(Rebuild::Renderer) => {
                                rebuild = Some(Rebuild::Renderer);
                                break;
                            }
                            Err(Rebuild::Screens) => {
                                rebuild = Some(Rebuild::Screens);
                                lost.push(i);
                            }
                            Err(Rebuild::Bug) => bug = true,
                        }
                    }
                }
                if presented {
                    frame_gaps.presented(Instant::now());
                }
                recovery.frame_pass(presented, rebuild == Some(Rebuild::Renderer));
                // one display drawing isn't enough: a screen made again that never presents must
                // not start the screens' backoff over
                if rebuild.is_none() && screens.iter().filter(|s| s.pane.uncovered).all(|s| s.shown) {
                    recovery.screens_shown();
                }
                // Made again at the next pass, through the same backoff as a missing desktop. Only
                // those: the others keep drawing.
                if rebuild == Some(Rebuild::Screens) {
                    let mut i = 0;
                    screens.retain(|_| {
                        i += 1;
                        !lost.contains(&(i - 1))
                    });
                }
                if bug && frame_panics.panicked(Instant::now(), &store.config) {
                    log_error!("frames of {} keep failing on a bug; showing the desktop picture until the look changes",
                               store.config.scene.raw());
                    take_down(&mut screens, &mut recovery);
                }
            }
        }
        // wakes for a settled display change too
        let now = Instant::now();
        let mut sleep = loop_sleep(now, next, settle.wait(now), fine_pacing && frame_timer.is_some());
        let armed = match (sleep.timer_100ns, &frame_timer) {
            (Some(due), Some(t)) => t.set(due),
            (None, Some(t)) => {
                t.cancel();
                false
            }
            _ => false,
        };
        if sleep.timer_100ns.is_some() && !armed {
            log_warn!("couldn't set the high-resolution timer; frames are paced by the system timer");
            frame_timer = None;
            sleep = loop_sleep(now, next, settle.wait(now), false);
        }
        let handles = frame_timer.as_ref().filter(|_| armed).map(|t| [t.0]);
        unsafe {
            // Anything but a timeout or the timer is a message. Sent ones (display power, session
            // lock and unlock) are handled inside the wait or the peek and never reach the loop's
            // own message handling, so the return value is the only sign of them.
            let got = MsgWaitForMultipleObjects(handles.as_ref().map(|h| &h[..]), false,
                                                sleep.millis.min(INFINITE - 1), QS_ALLINPUT);
            woke_in_wait = got.0 != WAIT_TIMEOUT_CODE && !(armed && got == WAIT_OBJECT_0);
        }
        // with verbose logging, shows what the loop costs (about one wakeup a second when idle)
        // and how evenly frames come: the gaps between them, min/mean/max
        wakeups += 1;
        if wakeup_log.elapsed() >= Duration::from_secs(1) {
            let gaps = frame_gaps.take().map(|g| format!(", gaps {g}")).unwrap_or_default();
            log_debug!("loop: {wakeups} wakeups, {frames} frames in the last second{gaps} (drawing: {drawing})");
            (wakeups, frames, wakeup_log) = (0, 0, Instant::now());
        }
    }
    begin_quit();
    drop(screens);
    if take_restore_owed() {
        RESTORING.store(true, Ordering::SeqCst);
        restore_desktop();
        RESTORING.store(false, Ordering::SeqCst);
    }
    drop(updater);
    if loop_finished_quit(running) && !SESSION_ENDED.load(Ordering::SeqCst) {
        log_info!("quit");
    }
    Ok(())
}

/// Attempts at the tray icon before giving up: a second, then backing off to 10 seconds apart,
/// about a minute and a half in all.
const TRAY_ATTEMPTS: u32 = 12;

/// The tray icon (on its own thread, `crate::tray`), backing off between attempts: at sign-in
/// Explorer's notification area may not be ready yet, and a slow shell start (after an update)
/// can take a minute. Each attempt starts the tray's thread again. None: asked to quit meanwhile.
fn make_tray(c: &WallpaperConfig, updates: bool, loop_thread: u32, control: &crate::control::Server)
             -> Result<Option<Tray>, String> {
    let mut backoff = Backoff::new(Duration::from_secs(1), Duration::from_secs(10), TRAY_ATTEMPTS);
    loop {
        match Tray::new(c, updates, loop_thread) {
            Ok(t) => return Ok(Some(t)),
            Err(e) => {
                backoff.failed(Instant::now());
                if backoff.gave_up() {
                    return Err(format!("The tray icon couldn't be made: {e}"));
                }
                log_warn!("no tray icon yet ({e}); trying again in {:?}", backoff.delay());
                if !wait_for_tray(backoff.delay(), control) {
                    return Ok(None);
                }
            }
        }
    }
}

/// Waits `wait` between attempts at the tray icon, answering what can't wait that long: the
/// window messages (WM_CLOSE, the session ending, broadcasts, which left unanswered would show
/// Deep Field as preventing shutdown), a quit from the command line and the updater's. Other
/// requests hear "busy", which the Customize window sends again. False: quit.
fn wait_for_tray(wait: Duration, control: &crate::control::Server) -> bool {
    use crate::control::Request;
    let until = Instant::now() + wait;
    loop {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    return false;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        while let Some((request, reply)) = control.try_next() {
            if matches!(request, Request::Quit) {
                reply.send(crate::control::ok());
                // a moment for the reply to reach the command before the process ends
                std::thread::sleep(Duration::from_millis(150));
                return false;
            }
            reply.send(deepfield_desktop::control::busy());
        }
        if crate::updater::Updater::quit_requested() {
            return false;
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return true;
        }
        unsafe {
            let _ = MsgWaitForMultipleObjects(None, false, (left.as_millis() as u32).max(1), QS_ALLINPUT);
        }
    }
}

/// The first renderer. A GPU that isn't ready at sign-in (a driver installing, the adapter still
/// starting) gets the backoff a GPU lost later does, with the tray up to say so, rather than an
/// error box and no wallpaper. After `RENDERER_ATTEMPTS` it waits for the displays to change or
/// Explorer to restart, as the main loop does. Meanwhile the tray works, but for Pause and the
/// schedule (which wait for the renderer), and so do the command line's status, settings,
/// changes and quit. None: quit while waiting.
fn first_renderer(tray: &Tray, store: &mut ConfigStore, presets: &PresetStore, updater: Option<&crate::updater::Updater>,
                  control: &crate::control::Server, on_desktop: &mut bool,
                  last_run: &dyn Fn() -> Option<&'static str>) -> Option<Renderer> {
    use crate::control::Request;
    let mut backoff = renderer_backoff();
    loop {
        let now = Instant::now();
        if backoff.due(now) {
            let made = catch_unwind(|| Renderer::new(Purpose::Live))
                .unwrap_or_else(|_| Err("the GPU failed while starting".into()));
            match made {
                Ok(r) => {
                    tray.set_problem(Problem::Wallpaper, None);
                    return Some(r);
                }
                Err(e) => {
                    backoff.failed(now);
                    if backoff.gave_up() {
                        log_error!("no GPU after {RENDERER_ATTEMPTS} attempts ({e}); trying again when the displays \
                                    change or Explorer restarts");
                    } else {
                        log_warn!("no GPU yet ({e}); trying again in {:?}", backoff.delay());
                    }
                    tray.set_problem(Problem::Wallpaper, Some(&no_gpu_note(backoff.gave_up())));
                }
            }
        }
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    return None;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        // a display change or Explorer back: a new reason to try
        if REBUILD_REQUESTED.swap(false, Ordering::Relaxed) {
            backoff.reset();
        }
        // the last run's crash, cleared after a few minutes as in the main loop
        tray.set_problem(Problem::LastRun, last_run());
        tray.supervise();
        while let Some(action) = tray.poll() {
            match action {
                TrayAction::Quit => return None,
                TrayAction::ToggleWallpaper => {
                    *on_desktop = !*on_desktop;
                    log_info!("Show on Desktop {}", if *on_desktop { "on" } else { "off" });
                    crate::app_state::AppState::update(|s| s.set_on_desktop(*on_desktop));
                }
                TrayAction::Customize => crate::tray::open_customize(),
                TrayAction::Request(r) => crate::tray::request_customize(r),
                // the look is saved now and shows once the renderer starts
                TrayAction::Scene(s) => change_config(tray, store, |c| c.set_scene(s)),
                TrayAction::ToggleLockScreen => change_config(tray, store, |c| c.lock_screen_still = !c.lock_screen_still),
                TrayAction::PixelSize(n) => change_config(tray, store, |c| c.pixel_size = n),
                TrayAction::Preset(id) => {
                    if let Some(p) = presets.by_id(&id) {
                        change_config(tray, store, |c| *c = p.applied(c));
                    }
                }
                TrayAction::CheckForUpdates => {
                    if let Some(u) = updater {
                        u.check_now();
                    }
                }
                TrayAction::EditSettings => crate::tray::open_in_background(store.path().clone().into_os_string()),
                TrayAction::ShowLogs => crate::troubleshooting::show_logs(),
                TrayAction::ToggleVerbose => crate::troubleshooting::set_verbose(!crate::log::verbose()),
                TrayAction::ToggleIgnoreOcclusion => {
                    crate::visibility::set_ignore_occlusion(!crate::visibility::ignore_occlusion_setting())
                }
                TrayAction::CopyDiagnostics => crate::troubleshooting::copy_diagnostics(&crate::troubleshooting::State {
                    config: &store.config,
                    gpu: "none yet (waiting for the GPU to start)".into(),
                    on_desktop: *on_desktop,
                    paused: false,
                    schedule: false,
                    screens: 0,
                }),
                TrayAction::TogglePause | TrayAction::ToggleSchedule | TrayAction::SkipSchedule => {
                    log_info!("that menu item waits until the GPU starts")
                }
            }
            // a click toggles a check item on its own; put the marks back as they are
            tray.update(&store.config, false);
            tray.update_presets(presets, &store.config);
            tray.update_desktop(*on_desktop);
            tray.update_verbose(crate::log::verbose());
            tray.update_ignore_occlusion();
        }
        show_pipe(tray, control);
        while let Some((request, reply)) = control.try_next() {
            let answer = match request {
                Request::Status => serde_json::json!({ "paused": false, "onDesktop": *on_desktop }),
                Request::Config => serde_json::json!({ "config": store.config }),
                // the Customize window's edits are saved now and show once the renderer starts
                Request::Patch { patch, .. } => {
                    let result = store.patch(&patch);
                    if !matches!(result, Err(PatchError::Rejected(_))) {
                        report_save(tray, store, result.as_ref().map(|_| ()).map_err(|e| e.reason().to_string()));
                    }
                    match result {
                        Ok(warnings) => serde_json::json!({ "config": store.config, "warnings": warnings }),
                        Err(e) => serde_json::json!({ "error": e.reason() }),
                    }
                }
                Request::Pause { .. } => serde_json::json!({ "error": "Deep Field is waiting for the GPU to start" }),
                Request::Quit => {
                    let _ = reply.send(crate::control::ok());
                    std::thread::sleep(Duration::from_millis(150));
                    return None;
                }
            };
            let _ = reply.send(answer);
        }
        if crate::updater::Updater::quit_requested() {
            return None;
        }
        unsafe {
            let _ = MsgWaitForMultipleObjects(None, false, IDLE_TICK.as_millis() as u32, QS_ALLINPUT);
        }
    }
}

unsafe extern "system" fn ask_to_quit(hwnd: HWND, found: LPARAM) -> BOOL {
    let mut class = [0u16; 64];
    let n = GetClassNameW(hwnd, &mut class) as usize;
    if String::from_utf16_lossy(&class[..n]) == "DeepFieldWallpaper" {
        let _ = PostMessageW(hwnd, WM_DEEPFIELD_QUIT, WPARAM(0), LPARAM(0));
        *(found.0 as *mut bool) = true;
    }
    TRUE
}

/// `deepfield --quit`: asks a running copy to stop (it puts the desktop back as it goes).
/// The wallpaper windows are children of Explorer's desktop windows, so search every window.
pub fn quit_running() -> bool {
    let mut found = false;
    unsafe {
        let _ = EnumChildWindows(GetDesktopWindow(), Some(ask_to_quit), LPARAM(&mut found as *mut bool as isize));
    }
    found
}

/// The wallpaper's own change to the settings (the tray menu, the location), saved as a patch
/// like everyone else's: a hand edit to config.json since the last look is read first, and kept
/// unless the change sets the same setting.
fn change_config(tray: &Tray, store: &mut ConfigStore, f: impl FnOnce(&mut WallpaperConfig)) {
    let mut new = store.config.clone();
    f(&mut new);
    let patch = deepfield_core::keys::patch_between(&store.config, &new);
    if !patch.is_empty() {
        let saved = store.patch(&patch).map(|_| ()).map_err(|e| e.reason().to_string());
        report_save(tray, store, saved);
    }
}

/// The command line's pipe not being up shows on the tray icon until it is.
fn show_pipe(tray: &Tray, control: &crate::control::Server) {
    if let Some(up) = control.pipe_change() {
        tray.set_problem(Problem::Pipe, (!up).then_some(deepfield_desktop::tray_menu::PIPE_NOTE));
    }
}

/// A failed save of config.json shows on the tray icon until the next one works; after one that
/// kept an unreadable file aside, where it went stays there for the session.
fn report_save(tray: &Tray, store: &ConfigStore, saved: Result<(), String>) {
    match saved {
        Ok(()) => tray.set_problem(Problem::Config, store.kept_note().as_deref()),
        Err(e) => tray.set_problem(Problem::Config, Some(&format!("couldn't save the settings: {e}"))),
    }
}

/// Runs the schedule now on the system's calendar (`frame_loop::run_schedule`).
fn run_schedule(schedules: &ScheduleStore, state: &mut ScheduleState, store: &mut ConfigStore, presets: &PresetStore,
                screens: &mut [Screen], r: &Renderer, fade: bool) -> Option<Result<(), String>> {
    deepfield_desktop::frame_loop::run_schedule(schedules, state, store, presets, panes(screens), r, fade, &SystemCalendar)
}

/// Each screen's pane, for what starts a transition on all of them.
fn panes(screens: &mut [Screen]) -> impl Iterator<Item = &mut Pane> {
    screens.iter_mut().map(|s| &mut s.pane)
}

/// Each monitor's width over its height, for whether a sky event would show on any of them.
pub fn monitor_aspects() -> Vec<f64> {
    monitors().iter().map(|m| (m.right - m.left) as f64 / ((m.bottom - m.top).max(1)) as f64).collect()
}
