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
//! The windows and what keeps them showing are `crate::screens`'s; what each screen draws and
//! when, transitions, pacing, the pause policy and the schedule runner are
//! `deepfield_desktop::frame_loop`'s. This is the messages, the tray, the command line and the
//! loop, which starts before the GPU does: the first renderer is made through the same recovery
//! as one lost later.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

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
    desktop_clock, frame_interval, gpu_name, idle_wait, loop_sleep, make_renderer, next_frame,
    software_note, start_transition, FrameGaps, PausedLook, ScheduleRun, COVER_CHECK, IDLE_TICK,
};
use deepfield_desktop::supervise::{bug_note, last_run_note};
use deepfield_desktop::unclean_exit;
pub use deepfield_desktop::frame_loop::frame_rate_choices;

use crate::config::WallpaperConfig;
use crate::config_store::{ConfigStore, PatchError};
use crate::events::EventSchedule;
use deepfield_desktop::recovery::RestoreOwed;

use crate::recovery::Backoff;
use crate::renderer::Renderer;
use crate::screens::{monitors, Screens};
use deepfield_core::motion::Motion;
use crate::transition::TransitionStyle;
use crate::presets::PresetStore;
use crate::schedule::{self, ScheduleState, ScheduleStore, SystemCalendar};
use crate::tray::{Problem, Tray, TrayAction};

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

/// Whether a frame drawn is still behind the desktop icons (`Screens::restore_owed`), the one
/// flag every path that puts the desktop back consults, so it is done once and only when owed:
/// setting the picture again re-sets the background and moves a slideshow on. Set once the loop's
/// screens are made; nothing is drawn before that.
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

/// Settings > Accessibility > Visual effects > Animation effects off: the system asks apps to
/// reduce motion (SPI_GETCLIENTAREAANIMATION reads false). One cheap call, so the wallpaper reads
/// it each second rather than waiting for WM_SETTINGCHANGE, which only reaches top-level windows.
pub fn reduce_motion() -> bool {
    let mut animate = BOOL(1);
    let read = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut animate as *mut BOOL as *mut _),
                              SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
    };
    read.is_ok() && !animate.as_bool()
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
        &format!("Deep Field {} started at {started} (Unix time), process {}", deepfield_desktop::version(), std::process::id()),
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
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
    let events = EventSchedule::new(seed);
    // None until the GPU starts. One that isn't ready at sign-in (a driver installing, the adapter
    // still starting) gets the backoff a GPU lost later does, with the tray up to say so, rather
    // than an error box and no wallpaper; the tray and the command line work meanwhile.
    let mut r: Option<Renderer> = None;
    // the windows, and the recovery that makes them and the renderer (the first one too) again
    let mut screens = Screens::default();
    let _ = RESTORE_OWED.set(screens.restore_owed());
    tray.update_desktop(on_desktop);
    let mut lock_screen = crate::lock_screen::LockScreenStill::start(&store.config, crate::lock_screen::WinRtLockScreen);
    let mut location = crate::location::LocationProvider::start(crate::location::locate);
    let mut schedules = ScheduleStore::load();
    let mut sched_state = ScheduleState::load_from(&ScheduleState::path());
    tray.update_schedule(schedules.schedule());
    tray.set_problem(Problem::Schedule, schedules.problem().as_deref());
    let mut paused = false;
    // the system's reduce motion setting, read again each idle tick, and how the screens last drew for it
    let mut shown_motion = Motion::FULL;
    let mut system_reduce_motion = reduce_motion();
    let mut next = Instant::now();
    let mut last_config_check = Instant::now();
    let mut demos = crate::demo::DemoWatcher::default();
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
            screens.displays_changed(Instant::now());
        }
        // made again by the tick below, unless a GPU failure is pending
        if screens.settled(Instant::now()) {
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
                    screens.set_on_desktop(on_desktop);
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
                            sched_state.schedule_changed(&old, schedules.schedule());
                            run_schedule(&schedules, &mut sched_state, &mut store, &presets, &mut screens, r.as_ref(),
                                         ScheduleRun::Again, &tray, paused);
                        }
                    }
                    tray.update_schedule(schedules.schedule());
                }
                TrayAction::SkipSchedule => {
                    if let Some(s) = schedules.schedule().skipped(schedule::now(), &SystemCalendar) {
                        if let Some(old) = schedules.set(s) {
                            sched_state.schedule_changed(&old, schedules.schedule());
                            run_schedule(&schedules, &mut sched_state, &mut store, &presets, &mut screens, r.as_ref(),
                                         ScheduleRun::Again, &tray, paused);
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
                    gpu: r.as_ref().map_or_else(|| "none yet (waiting for the GPU to start)".into(), gpu_name),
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
                // Linux's own update notice; WinSparkle has its own setting and window
                TrayAction::ToggleAutoUpdateCheck | TrayAction::OpenUpdate => {}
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
                            // without a renderer yet, the change shows once it starts
                            if let Some(r) = r.as_ref().filter(|_| fade > 0.0) {
                                let style = TransitionStyle::from_raw(&style).unwrap_or(TransitionStyle::Dissolve);
                                start_transition(screens.panes(), r, &before, store.config.scene, fade, style);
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
                    reply.send(crate::control::ok());
                    // a moment for the reply to reach the command before the process ends
                    std::thread::sleep(Duration::from_millis(150));
                    break 'run;
                }
            };
            reply.send(answer);
            tray.update(&store.config, paused);
            tray.update_presets(&presets, &store.config);
        }
        if last_config_check.elapsed() >= IDLE_TICK {
            last_config_check = Instant::now();
            system_reduce_motion = reduce_motion();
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
                sched_state.schedule_changed(&old, schedules.schedule());
                tray.update_schedule(schedules.schedule());
            }
            // a schedule.json that doesn't read, or the tray's own edit that couldn't be saved
            tray.set_problem(Problem::Schedule, schedules.problem().as_deref());
            // Each second, rather than only at the next switch's time: that also catches waking
            // from sleep, a new clock time or time zone, and an edit. A slot switches only once.
            run_schedule(&schedules, &mut sched_state, &mut store, &presets, &mut screens, r.as_ref(), ScheduleRun::Again,
                         &tray, paused);
            // presets saved, renamed or deleted in the Customize window
            if presets.reload_if_changed() {
                tray.set_presets(&presets, &store.config);
            }
            // Live Earth's place following this PC's location
            let mut placed = store.config.clone();
            if location.tick(&mut placed) {
                change_config(&tray, &mut store, |c| *c = placed);
            }
            // the lock screen still follows the look, a few seconds after it settles (once there is
            // a renderer); only a lost GPU, not a failed still, takes the wallpaper down
            lock_screen.config_changed(&store.config);
            if r.as_ref().is_some_and(|r| !lock_screen.tick(r, &store.config, primary_size())) {
                screens.gpu_failed();
            }
            // the welcome guide's Set as Wallpaper
            if let Some(s) = app_state.poll() {
                if s.wallpaper_enabled != on_desktop {
                    on_desktop = s.wallpaper_enabled;
                    screens.set_on_desktop(on_desktop);
                    tray.update_desktop(on_desktop);
                }
            }
        }

        if let Some(r) = r.as_ref().filter(|_| test_gpu_loss.is_some_and(|t| Instant::now() >= t)) {
            test_gpu_loss = None;
            log_warn!("destroying the GPU device (DEEPFIELD_TEST_GPU_LOSS)");
            r.device.destroy();
        }
        // The record says whether a crash may leave a frame behind the icons. Not once the session
        // has ended, which removed the record: writing it again would read as a crash.
        if !SESSION_ENDED.load(Ordering::SeqCst) {
            running.showing(restore_owed());
        }
        let tick = screens.tick(Instant::now(), r.as_ref(), on_desktop, &store.config);
        if tick.make_renderer {
            match make_renderer(r.as_ref(), &store) {
                Ok(fresh) => {
                    let first = r.is_none();
                    let r = r.insert(fresh);
                    tray.set_problem(Problem::Gpu, software_note(r));
                    screens.renderer_made(r, on_desktop, first);
                    if first {
                        crate::demo::record_wallpaper_clock(r.elapsed());
                        // the guide again, until it is finished or the desktop turned on another
                        // way (the tray's Show on Desktop may have been used while the renderer
                        // started)
                        if crate::app_state::AppState::load().guide_due() {
                            crate::tray::request_customize("welcome");
                        }
                        // the first switch cuts straight over, since nothing is on screen yet
                        run_schedule(&schedules, &mut sched_state, &mut store, &presets, &mut screens, Some(r),
                                     ScheduleRun::FirstLook, &tray, paused);
                    }
                }
                Err(e) => log_warn!("no GPU yet ({e}); trying again in {:?}", screens.renderer_delay()),
            }
        }
        tray.set_problem(Problem::Wallpaper, screens.note(r.is_some()).as_deref());
        let stopped = deepfield_desktop::supervise::stopped();
        tray.set_problem(Problem::Bug, bug_note(tick.bug_stopped, &stopped).as_deref());
        tray.set_problem(Problem::LastRun, last_run_note(crashed_last_time, launched.elapsed()));
        // reduced motion as the config meets it: the renderer's clock and calm follow it, and Show
        // a Still holds the frame as a pause does, without being the user's pause
        let motion = Motion::effective(&store.config, system_reduce_motion);
        if let Some(r) = &r {
            r.set_motion(motion);
        }
        // a change draws once, so a still taken up mid-twinkle is drawn again calmed
        if motion != shown_motion {
            shown_motion = motion;
            screens.redraw();
        }
        let held = paused || motion.still;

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
                screens.cover_check(Instant::now(), on_desktop);
                if hidden != desktop_was_hidden {
                    log_debug!("{} drawing (displays asleep, locked or switched user: {hidden})", if hidden { "stop" } else { "resume" });
                }
                desktop_was_hidden = hidden;
            }
            // out of sight (every screen covered, or the displays asleep, the session locked or
            // another user on the console), the shader clock may restart unseen
            let shows = !hidden && screens.any_uncovered();
            if let Some(r) = &r {
                desktop_clock(|k| k.seen(r.elapsed(), shows, hidden));
            }
            // A paused wallpaper still shows a change once. Frames are only drawn for that, so
            // it's checked here.
            if paused_look.changed(held, &store.config) {
                screens.redraw();
            }
            // nothing is drawn that nobody can see: not on a covered screen, and nowhere while
            // the displays sleep, the session is locked or another user has the console (nor
            // before the first renderer, when there are no screens)
            let draw_on = r.as_ref().filter(|_| !hidden && screens.wants_frame(held));
            drawing = draw_on.is_some();
            if let Some(r) = draw_on {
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
                let record = (!SESSION_ENDED.load(Ordering::SeqCst)).then_some(&mut running);
                let pass = screens.draw_pass(r, &store, &events, elapsed, &demo, held, record);
                frames += pass.frames;
                if pass.frames > 0 {
                    frame_gaps.presented(Instant::now());
                }
            } else {
                frame_gaps.stopped();
                fine_pacing = false;
                next = now + idle_wait(hidden, held, screens.len());
            }
        }
        // wakes for a settled display change too
        let now = Instant::now();
        let mut sleep = loop_sleep(now, next, screens.settle_wait(now), fine_pacing && frame_timer.is_some());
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
            sleep = loop_sleep(now, next, screens.settle_wait(now), false);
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

/// Runs the schedule now on the system's calendar (`frame_loop::run_schedule`; nothing before the
/// first renderer, whose run cuts straight to the entry due), and shows the result on the tray: the
/// look it switched to, or a settings save that failed.
#[allow(clippy::too_many_arguments)]
fn run_schedule(schedules: &ScheduleStore, state: &mut ScheduleState, store: &mut ConfigStore, presets: &PresetStore,
                screens: &mut Screens, r: Option<&Renderer>, run: ScheduleRun, tray: &Tray, paused: bool) {
    let saved = deepfield_desktop::frame_loop::run_schedule(schedules, state, store, presets, screens.panes(), r, run,
                                                            &SystemCalendar);
    if let Some(saved) = saved {
        report_save(tray, store, saved);
    }
    tray.update(&store.config, paused);
    tray.update_presets(presets, &store.config);
}

/// Each monitor's width over its height, for whether a sky event would show on any of them.
pub fn monitor_aspects() -> Vec<f64> {
    monitors().iter().map(|m| (m.right - m.left) as f64 / ((m.bottom - m.top).max(1)) as f64).collect()
}
