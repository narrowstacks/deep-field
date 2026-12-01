//! The live wallpaper: one borderless child window per monitor behind the desktop icons, each
//! rendering the scene at (screen pixels / pixelSize) and scaling it up with nearest-neighbor
//! filtering (after App/WallpaperWindow.swift and Rendering/WallpaperView.swift).
//!
//! Windows draws the desktop icons in a SHELLDLL_DefView window. Sending Progman the
//! undocumented 0x052C message makes Explorer split a WorkerW window off behind the icons; a
//! window parented to it shows between the wallpaper and the icons. On Windows 11 24H2 and
//! later that WorkerW is a child of Progman instead of a top-level window, and our window goes
//! into Progman just below the icon view.
//!
//! Explorer restarting takes those windows, and ours inside them, with it; it says so by
//! broadcasting TaskbarCreated when it's back, and the screens are made again then (or, if that
//! is missed, when a screen's window is found gone). A lost swap chain is configured again, and a
//! lost GPU device (driver update or reset) gets a new renderer, with backoff.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use raw_window_handle::{RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Threading::INFINITE;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::config::{SceneKind, WallpaperConfig};
use crate::config_store::{ConfigStore, PatchError};
use crate::events::EventSchedule;
use crate::recovery::{Recovery, Step, RENDERER_ATTEMPTS};
use crate::renderer::Renderer;
use crate::scene_params::DesktopClock;
use crate::transition::TransitionStyle;
use crate::presets::PresetStore;
use crate::schedule::{self, ScheduleState, ScheduleStore, SystemCalendar, WallpaperSchedule};
use crate::tray::{Tray, TrayAction};
use crate::view::{self, View};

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

/// The frame rates Customize offers (FrameRate.choices): the usual ones, each display's refresh
/// rate, and the saved rate whatever set it, so the picker always has it to show.
pub fn frame_rate_choices(displays: &[i64], current: i64) -> Vec<i64> {
    let mut v: Vec<i64> = crate::config::STANDARD_FPS.to_vec();
    v.extend(displays.iter().copied().filter(|r| (1..=crate::config::FPS_LIMIT).contains(r)));
    v.push(current);
    v.sort();
    v.dedup();
    v
}

/// Every monitor's rectangle in virtual-screen pixels.
fn monitors() -> Vec<RECT> {
    let mut rects: Vec<RECT> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(HDC::default(), None, Some(collect_monitor), LPARAM(&mut rects as *mut Vec<RECT> as isize));
    }
    rects
}

const WM_DEEPFIELD_REBUILD: u32 = WM_APP + 1;
/// Sent by `deepfield --quit` to a running copy.
const WM_DEEPFIELD_QUIT: u32 = WM_APP + 2;
/// The registered TaskbarCreated message, which Explorer broadcasts to top-level windows (the
/// hidden system window here) when it starts again. 0 until registered.
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // displays added, removed or rearranged: the windows are rebuilt from the main loop
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            let _ = PostMessageW(HWND::default(), WM_DEEPFIELD_REBUILD, WPARAM(0), LPARAM(0));
            LRESULT(0)
        }
        // Explorer restarted, with a new desktop window to put ours in
        _ if msg != 0 && msg == TASKBAR_CREATED.load(Ordering::Relaxed) => {
            let _ = PostMessageW(HWND::default(), WM_DEEPFIELD_REBUILD, WPARAM(0), LPARAM(0));
            LRESULT(0)
        }
        WM_DEEPFIELD_QUIT => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        // the displays sleeping, the session locking or switching users (crate::visibility)
        _ if crate::visibility::handle_message(msg, wp, lp) => LRESULT(1),
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// One monitor's wallpaper: its window, and the view that draws to it (swap chain, bake, frame
/// target and transition).
pub struct Screen {
    /// the monitor's rectangle in virtual-screen pixels, for whether windows cover it
    monitor: RECT,
    /// Whether some of the monitor shows the desktop. Drawing stops while it's covered.
    uncovered: bool,
    /// The screen is due a frame even while paused: it is new, its look changed, or it was
    /// covered. Cleared when a frame is drawn for it.
    needs_draw: bool,
    view: View,
    /// After `view`, so its surface is dropped before the window it draws to is destroyed.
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
                WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
                pts[0].x, pts[0].y, w as i32, h as i32,
                host.parent,
                HMENU::default(),
                instance,
                None,
            )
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
                .ok()?;
            let view = View::new(r, surface, (w, h)).map_err(|e| eprintln!("deepfield: {e}")).ok()?;
            Some(Screen { monitor: rect, uncovered: true, needs_draw: true, view, window })
        }
    }

    /// False once its window is gone: Explorer took it down with the desktop window it was in.
    fn alive(&self) -> bool {
        unsafe { IsWindow(self.window.0).as_bool() }
    }

    /// Draws a frame. Ok(true) when one was presented, Ok(false) when this frame is skipped (the
    /// swap chain is being configured again), or what has to be made again for frames to show.
    fn draw(&mut self, r: &Renderer, store: &ConfigStore, events: &EventSchedule, elapsed: f64,
            demo: &crate::events::DemoMap) -> Result<bool, Rebuild> {
        // wgpu panics on a surface call with a lost device, so this is checked first
        if r.is_lost() {
            return Err(Rebuild::Renderer);
        }
        let c = &store.config;
        // A scene pipeline that failed would draw black, and a presented black frame looks
        // healthy to the recovery. Keep the last frame instead and try a new renderer, whose
        // empty pipeline cache tries again; after RENDERER_ATTEMPTS the desktop picture shows.
        let fading = self.view.fading_config();
        if let Err(e) = r.scene_pipeline(c).and_then(|()| fading.map_or(Ok(()), |f| r.scene_pipeline(f))) {
            log_error!("{e}");
            return Err(Rebuild::Renderer);
        }
        desktop_clock(|k| self.view.draw(r, c, events, elapsed, demo, Some(k))).map_err(|e| match e {
            view::Rebuild::Surface => Rebuild::Screens,
            view::Rebuild::Renderer => Rebuild::Renderer,
        })
    }

    /// `draw`, with a panic counted as a GPU failure: some wgpu calls panic rather than return
    /// an error when the device is lost partway through a frame (acquiring, presenting or
    /// configuring a surface, a readback), and the renderer is made again either way.
    fn draw_guarded(&mut self, r: &Renderer, store: &ConfigStore, events: &EventSchedule, elapsed: f64,
                    demo: &crate::events::DemoMap) -> Result<bool, Rebuild> {
        catch_unwind(AssertUnwindSafe(|| self.draw(r, store, events, elapsed, demo))).unwrap_or(Err(Rebuild::Renderer))
    }

    /// Paused partway through a transition: ends it, so the next frame drawn is the new look.
    fn end_fade(&mut self) -> bool {
        let ended = self.view.end_fade();
        // the new look still has to be drawn, or it would stop on the transition's frame
        self.needs_draw |= ended;
        ended
    }

    /// Whether a frame is due on this screen. Unpaused it always is; paused only after a change.
    fn wants_frame(&self, paused: bool) -> bool {
        self.uncovered && (!paused || self.needs_draw)
    }
}

/// What MsgWaitForMultipleObjects returns when its time ran out (WAIT_TIMEOUT).
const WAIT_TIMEOUT_CODE: u32 = 0x102;

/// How long the loop sleeps when nothing will draw. Messages (control pipe, tray, display and
/// power changes) wake it sooner; the tick is for the config, schedule and preset file checks.
const IDLE_TICK: Duration = Duration::from_secs(1);

/// The wait before the next pass when no screen draws. A screen covered by windows is looked at
/// again every cover check, since uncovering the desktop has no message and shows a frozen frame
/// until then; hidden displays, a paused wallpaper or no screens only need the one-second tick.
fn idle_wait(hidden: bool, paused: bool, screens: usize) -> Duration {
    if hidden || paused || screens == 0 { IDLE_TICK } else { COVER_CHECK }
}

/// Starts a schedule transition from `from` on every screen, over `seconds` (0 cuts). Call it
/// just before the config switches to the new look; Random is resolved here, once, so every
/// screen plays the same style (ConfigStore.transition does it as the switch is made).
pub fn start_transition(screens: &mut [Screen], r: &Renderer, from: &WallpaperConfig, to: SceneKind, seconds: f64,
                        style: TransitionStyle) {
    let style = style.resolved();
    let start = r.elapsed();
    // the incoming look starts on a fresh clock, which the switch itself hides
    let (before, _) = desktop_clock(|k| k.transition(start.to_bits(), start, to));
    for s in screens {
        s.view.start_fade(from, before, start, seconds, style);
        s.needs_draw = true;
    }
}

thread_local! {
    /// The shader clock base every screen shares, so displays showing one scene stay in step
    /// (CoreClock.desktop on the Mac). The core restarts it only where nobody sees the jump.
    static DESKTOP_CLOCK: std::cell::RefCell<DesktopClock> = std::cell::RefCell::new(DesktopClock::default());
}

fn desktop_clock<T>(f: impl FnOnce(&mut DesktopClock) -> T) -> T {
    DESKTOP_CLOCK.with(|k| f(&mut k.borrow_mut()))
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

/// What a failed frame needs made again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rebuild {
    /// the windows and surfaces
    Screens,
    /// the GPU device and renderer, then the screens
    Renderer,
}

/// A window and surface per monitor, or none when the desktop window isn't there (Explorer not
/// running or still starting) or the GPU is lost; the main loop tries again later. A panic
/// (wgpu's, configuring a surface on a device lost meanwhile, or any other) is reported to
/// `recovery` as a GPU failure, so it goes through the renderer's attempt limit.
fn build_screens(r: &Renderer, recovery: &mut Recovery) -> Vec<Screen> {
    if r.is_lost() {
        return Vec::new();
    }
    let Some(host) = find_desktop_host() else {
        log_warn!("could not find the desktop window behind the icons");
        return Vec::new();
    };
    // screens made before a panic drop as it unwinds, and each destroys its window
    match catch_unwind(AssertUnwindSafe(|| monitors().into_iter().filter_map(|m| Screen::new(r, &host, m)).collect())) {
        Ok(screens) => screens,
        Err(_) => {
            log_error!("making the wallpaper windows failed");
            recovery.gpu_failed();
            Vec::new()
        }
    }
}

/// A new renderer on the old one's clock, or why there's none yet (a driver still installing,
/// the adapter disabled). The old renderer's shader warm-up stops when it is dropped.
fn remake_renderer(old: &Renderer, store: &ConfigStore) -> Result<Renderer, String> {
    let mut r = catch_unwind(Renderer::new).unwrap_or_else(|_| Err("the GPU failed while starting".into()))?;
    r.set_clock_start(old.clock_start());
    r.warm(store.config.scene, &Renderer::scene_formats(&store.config), 6);
    log_info!("rendering again on {}", gpu_name(&r));
    Ok(r)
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

/// Explorer keeps the last frame we drew behind the icons; setting the wallpaper again repaints it.
pub fn restore_desktop() {
    unsafe {
        let mut path = [0u16; 260];
        if SystemParametersInfoW(SPI_GETDESKWALLPAPER, path.len() as u32, Some(path.as_mut_ptr() as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).is_ok() {
            let _ = SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(path.as_mut_ptr() as *mut _), SPIF_SENDCHANGE);
        }
    }
}

/// Battery saver on: the frame rate caps at 12, like Low Power Mode on a Mac.
fn power_saving() -> bool {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).is_ok() && s.SystemStatusFlag == 1 }
}

/// How often each screen checks whether windows cover it. Uncovering the desktop shows the
/// last frame drawn until then, so this is about how long the scene can sit still at a glance.
const COVER_CHECK: Duration = Duration::from_millis(200);

/// Updates which screens show any desktop (the Mac's occlusion state): a screen under a
/// maximized or full-screen window, or a stack of them, stops drawing.
fn update_uncovered(screens: &mut [Screen]) {
    if crate::visibility::ignore_occlusion() {
        screens.iter_mut().for_each(|s| s.uncovered = true);
        return;
    }
    let rects: Vec<RECT> = screens.iter().map(|s| s.monitor).collect();
    for (s, shows) in screens.iter_mut().zip(crate::visibility::uncovered(&rects)) {
        if s.uncovered != shows {
            let m = s.monitor;
            log_debug!("{} drawing on the display at {},{} (covered: {})", if shows { "resume" } else { "stop" }, m.left, m.top,
                       !shows);
        }
        // a paused screen that was covered may have lost its picture, so it draws once more
        s.needs_draw |= shows && !s.uncovered;
        s.uncovered = shows;
    }
}

pub fn run() -> Result<(), String> {
    // Opening it again while it runs opens Customize, as reopening the Mac app does.
    if !crate::app_state::claim_wallpaper() {
        crate::tray::open_customize();
        return Ok(());
    }
    // The command line's pipe goes up first, so a command sent while the renderer starts waits
    // for its answer instead of finding the wallpaper missing. Requests queue until the loop runs.
    let main_thread = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
    let control = crate::control::Server::start(main_thread);
    // On a first launch the desktop stays as it was until the welcome guide says otherwise.
    // Worked out before the config store writes its defaults.
    let first_launch = crate::app_state::is_first_launch();
    if first_launch {
        let state = crate::app_state::AppState { wallpaper_enabled: false, welcome_shown: true, ..Default::default() };
        if let Err(e) = state.save() {
            log_error!("couldn't save the app state: {e}");
        }
    }
    let mut on_desktop = crate::app_state::AppState::load().wallpaper_enabled;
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
    let mut r = Renderer::new()?;
    log_info!("rendering on {}", gpu_name(&r));
    let mut store = ConfigStore::load();
    // every scene ready before it is picked, the current one first
    r.warm(store.config.scene, &Renderer::scene_formats(&store.config), 6);
    // WinSparkle, in an installed copy; it can ask this loop to quit so its installer can run
    let updater = crate::updater::Updater::start(main_thread);
    let mut tray = make_tray(&store.config, updater.is_some())?;
    if let Some(e) = &store.unreadable {
        tray.show_problem(Some(&store.unreadable_note(e)));
    }
    let mut presets = crate::presets::PresetStore::load();
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
    let events = EventSchedule::new(seed);
    // making the renderer or the screens again after Explorer restarts or the GPU fails
    let mut recovery = Recovery::default();
    let mut screens = if on_desktop { build_screens(&r, &mut recovery) } else { Vec::new() };
    tray.update_desktop(on_desktop);
    if first_launch {
        crate::tray::request_customize("welcome");
    }
    let mut lock_screen = crate::lock_screen::LockScreenStill::start(&store.config);
    let mut location = crate::location::LocationProvider::start(crate::location::locate);
    let mut schedules = ScheduleStore::load();
    let mut sched_state = ScheduleState::load_from(&ScheduleState::path());
    tray.update_schedule(&schedules.schedule);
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
    let mut was_paused = false;
    let mut shown_config = store.config.clone();
    let (mut wakeups, mut frames, mut wakeup_log) = (0u32, 0u32, Instant::now());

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
                if msg.message == WM_DEEPFIELD_REBUILD {
                    // made again by the recovery step below, unless a GPU failure is pending
                    screens.clear();
                    recovery.fresh_start();
                    fastest_display = display_rates().into_iter().max().unwrap_or(60);
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        while let Some(action) = tray.poll() {
            match action {
                TrayAction::ToggleWallpaper => {
                    on_desktop = !on_desktop;
                    log_info!("Show on Desktop {}", if on_desktop { "on" } else { "off" });
                    crate::app_state::AppState::update(|s| s.wallpaper_enabled = on_desktop);
                    set_on_desktop(on_desktop, &mut screens, &mut recovery);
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
                    if schedules.schedule.entries.is_empty() {
                        crate::tray::request_customize("show-schedule");
                    } else {
                        let mut s = schedules.schedule.clone();
                        s.enabled = !s.enabled;
                        if let Some(old) = schedules.set(s) {
                            schedule_changed(&old, &schedules, &mut sched_state);
                            if let Some(saved) = run_schedule(&schedules, &mut sched_state, &mut store, &presets,
                                                              &mut screens, &r, true) {
                                report_save(&tray, &store, saved);
                            }
                        }
                    }
                    tray.update_schedule(&schedules.schedule);
                }
                TrayAction::SkipSchedule => {
                    if let Some(s) = schedules.schedule.skipped(schedule::now(), &SystemCalendar) {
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
                TrayAction::EditSettings => crate::tray::open(store.path().as_os_str()),
                TrayAction::ShowLogs => crate::troubleshooting::show_logs(),
                TrayAction::ToggleVerbose => {
                    crate::troubleshooting::set_verbose(!crate::log::verbose());
                    tray.update_verbose(crate::log::verbose());
                }
                TrayAction::CopyDiagnostics => crate::troubleshooting::copy_diagnostics(&crate::troubleshooting::State {
                    config: &store.config,
                    gpu: gpu_name(&r),
                    on_desktop,
                    paused,
                    schedule: schedules.schedule.enabled,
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
                                start_transition(&mut screens, &r, &before, store.config.scene, fade, style);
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
                    tray.show_problem(store.kept_note().as_deref());
                    tray.update(&store.config, paused);
                    tray.update_presets(&presets, &store.config);
                }
                Ok(false) => {}
                Err(e) => tray.show_problem(Some(&store.unreadable_note(&e))),
            }
            // the schedule edited in the Customize window
            if let Some(old) = schedules.reload_if_changed() {
                schedule_changed(&old, &schedules, &mut sched_state);
                tray.update_schedule(&schedules.schedule);
            }
            // Each second, rather than only at the next switch's time: that also catches waking
            // from sleep, a new clock time or time zone, and an edit. A slot switches only once.
            if schedules.schedule.enabled {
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
        let screens_ok = !screens.is_empty() && screens.iter().all(|s| s.alive());
        match recovery.step(Instant::now(), r.is_lost(), on_desktop, screens_ok) {
            Step::Idle => {}
            Step::BuildScreens => {
                screens.clear();
                screens = build_screens(&r, &mut recovery);
            }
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
                            recovery.remade(on_desktop);
                            if on_desktop {
                                screens = build_screens(&r, &mut recovery);
                            }
                        }
                        Err(e) => log_warn!("no GPU yet ({e}); trying again in {:?}", recovery.renderer_delay()),
                    }
                }
            }
        }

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
                if hidden != desktop_was_hidden {
                    log_debug!("{} drawing (displays asleep, locked or switched user: {hidden})", if hidden { "stop" } else { "resume" });
                }
                desktop_was_hidden = hidden;
            }
            // out of sight (every screen covered, or the displays asleep, the session locked or
            // another user on the console), the shader clock may restart unseen
            let shows = !hidden && screens.iter().any(|s| s.uncovered);
            desktop_clock(|k| k.seen(r.elapsed(), shows, hidden));
            // A paused wallpaper still shows a change (a scene pick, a setting, a set without a
            // fade) once, as the Mac's does. Frames are only drawn for that, so it's checked here.
            // Pausing starts from what was just drawn, so only a later change counts.
            if paused && (!was_paused || store.config != shown_config) {
                if was_paused {
                    screens.iter_mut().for_each(|s| s.needs_draw = true);
                }
                shown_config = store.config.clone();
            }
            was_paused = paused;
            // nothing is drawn that nobody can see: not on a covered screen, and nowhere while
            // the displays sleep, the session is locked or another user has the console
            drawing = !hidden && store.config.scene.is_ported() && screens.iter().any(|s| s.wants_frame(paused));
            if !drawing {
                next = now + idle_wait(hidden || !store.config.scene.is_ported(), paused, screens.len());
            } else {
                let mut fps = store.config.fps.clamp(1, fastest_display.max(1)) as u32;
                if power_saving() {
                    fps = fps.min(12);
                }
                let interval = Duration::from_secs_f64(1.0 / fps as f64);
                next += interval;
                if next < now {
                    next = now + interval; // fell behind (sleep, a slow bake): don't race to catch up
                }
                // Show Me in the Customize window: a stat of demo.json a frame is cheap next to a frame
                demos.poll(r.elapsed());
                let demo = demos.demo(r.elapsed());
                let elapsed = r.elapsed();
                let mut rebuild = None;
                for s in screens.iter_mut().filter(|s| s.uncovered) {
                    // its window went with Explorer: the screens are made again at the next pass
                    if !s.alive() {
                        rebuild = Some(Rebuild::Screens);
                        continue;
                    }
                    // Paused partway through a transition: end on the new look. A covered screen
                    // waits until it shows again.
                    if !paused || s.end_fade() || s.needs_draw {
                        match s.draw_guarded(&r, &store, &events, elapsed, &demo) {
                            Ok(true) => {
                                recovery.presented();
                                frames += 1;
                                s.needs_draw = false;
                            }
                            Ok(false) => {}
                            Err(Rebuild::Renderer) => {
                                rebuild = Some(Rebuild::Renderer);
                                break;
                            }
                            Err(Rebuild::Screens) => rebuild = Some(Rebuild::Screens),
                        }
                    }
                }
                match rebuild {
                    Some(Rebuild::Renderer) => recovery.gpu_failed(),
                    // made again at the next pass, through the same backoff as a missing desktop
                    Some(Rebuild::Screens) => screens.clear(),
                    None => {}
                }
            }
        }
        let wait = next.saturating_duration_since(Instant::now()).as_millis() as u32;
        unsafe {
            // Anything but a timeout is a message. Sent ones (display power, session lock and
            // unlock) are handled inside the wait or the peek and never reach the loop's own
            // message handling, so the return value is the only sign of them.
            let got = MsgWaitForMultipleObjects(None, false, wait.min(INFINITE - 1), QS_ALLINPUT);
            woke_in_wait = got.0 != WAIT_TIMEOUT_CODE;
        }
        // with verbose logging, shows what the loop costs: about one wakeup a second when idle
        wakeups += 1;
        if wakeup_log.elapsed() >= Duration::from_secs(1) {
            log_debug!("loop: {wakeups} wakeups, {frames} frames in the last second (drawing: {drawing})");
            (wakeups, frames, wakeup_log) = (0, 0, Instant::now());
        }
    }
    drop(screens);
    restore_desktop();
    drop(updater);
    log_info!("quit");
    Ok(())
}

/// The GPU, its backend and driver, as the log and Copy Diagnostics show it.
fn gpu_name(r: &Renderer) -> String {
    let a = &r.adapter_info;
    let driver = [a.driver.as_str(), a.driver_info.as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" ");
    if driver.is_empty() { format!("{} ({:?})", a.name, a.backend) } else { format!("{} ({:?}, {driver})", a.name, a.backend) }
}

/// The tray icon, trying for a few seconds: at login Explorer's notification area may not be
/// ready yet.
fn make_tray(c: &WallpaperConfig, updates: bool) -> Result<Tray, String> {
    let mut tries = 0;
    loop {
        match Tray::new(c, updates) {
            Ok(t) => return Ok(t),
            Err(e) if tries < 10 => {
                log_warn!("no tray icon yet ({e}); trying again");
                tries += 1;
                std::thread::sleep(Duration::from_secs(1));
            }
            Err(e) => return Err(format!("The tray icon couldn't be made: {e}")),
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

/// A failed save of config.json shows on the tray icon until the next one works; after one that
/// kept an unreadable file aside, where it went stays there for the session.
fn report_save(tray: &Tray, store: &ConfigStore, saved: Result<(), String>) {
    match saved {
        Ok(()) => tray.show_problem(store.kept_note().as_deref()),
        Err(e) => tray.show_problem(Some(&format!("couldn't save the settings: {e}"))),
    }
}

/// Runs the schedule now (Scheduler.evaluate): switches with a transition when an entry is due,
/// and records the switch for the Customize window's status line. The config's save, if it
/// switched.
fn run_schedule(schedules: &ScheduleStore, state: &mut ScheduleState, store: &mut ConfigStore, presets: &PresetStore,
                screens: &mut [Screen], r: &Renderer, fade: bool) -> Option<Result<(), String>> {
    let before = state.clone();
    let mut saved = None;
    let e = schedule::evaluate(&schedules.schedule, schedule::now(), &store.config, &presets.presets, state, fade,
                               &SystemCalendar);
    if let Some(sw) = e.switch {
        log_info!("schedule: switching to {}", sw.config.scene.raw());
        start_transition(screens, r, &store.config, sw.config.scene, sw.seconds, sw.style);
        let patch = deepfield_core::keys::patch_between(&store.config, &sw.config);
        saved = Some(store.patch(&patch).map(|_| ()).map_err(|e| e.reason().to_string()));
    }
    if *state != before {
        if let Err(e) = state.save_to(&ScheduleState::path()) {
            log_warn!("couldn't save the schedule state: {e}");
        }
    }
    saved
}

/// Turning the schedule on shows the current entry now, even if its slot was already shown.
fn schedule_changed(old: &WallpaperSchedule, schedules: &ScheduleStore, state: &mut ScheduleState) {
    if schedules.schedule.enabled && !old.enabled {
        state.last_slot = None;
    }
}

/// Each monitor's width over its height, for whether a sky event would show on any of them.
pub fn monitor_aspects() -> Vec<f64> {
    monitors().iter().map(|m| (m.right - m.left) as f64 / ((m.bottom - m.top).max(1)) as f64).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_loop_sleeps_a_second_unless_a_covered_screen_must_notice_uncovering() {
        assert_eq!(idle_wait(true, false, 2), IDLE_TICK);
        assert_eq!(idle_wait(false, true, 2), IDLE_TICK);
        assert_eq!(idle_wait(false, false, 0), IDLE_TICK);
        assert_eq!(idle_wait(false, false, 2), COVER_CHECK);
    }
}
