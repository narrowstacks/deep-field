//! The wallpaper's screens: one borderless child window per monitor behind the desktop icons, and
//! what keeps them showing. `Screens` owns the windows with the state that decides when they are
//! made again and whether a frame is still behind the icons, so the loop in `crate::wallpaper`
//! asks it to `tick`, `draw_pass` and `take_down` and doesn't touch those pieces itself. The
//! decisions (the displays settling, the placement check, the renderer's and the screens' backoff,
//! and their order) are `deepfield_desktop::recovery`'s, and the frame pass
//! `deepfield_desktop::frame_loop::draw_pass`, both tested there; this is the windows they act on.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::{Duration, Instant};

use raw_window_handle::{RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle};
use windows::core::{w, PCWSTR};
use windows::core::BOOL;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

use deepfield_desktop::frame_loop::{draw_pass, FramePanics, Pane, Pass, PassScreen};
use deepfield_desktop::recovery::{check_placement, plan_screens, Inputs, Recovery, RestoreOwed, Step, Trouble};
use deepfield_desktop::tray_menu::{no_gpu_note, wallpaper_note};
use deepfield_desktop::unclean_exit::Running;

use crate::config::WallpaperConfig;
use crate::config_store::ConfigStore;
use crate::events::{DemoMap, EventSchedule};
use crate::recovery::RENDERER_ATTEMPTS;
use crate::renderer::Renderer;
use crate::view::View;

/// Where wallpaper windows go: the window to parent to, and (24H2+) the icon view to stay below.
struct DesktopHost {
    parent: HWND,
    below: Option<HWND>,
}

unsafe extern "system" fn find_worker(top: HWND, out: LPARAM) -> BOOL {
    // the WorkerW that matters is the one right after the top-level window holding the icons
    if let Ok(_view) = FindWindowExW(Some(top), None, w!("SHELLDLL_DefView"), PCWSTR::null()) {
        if let Ok(worker) = FindWindowExW(None, Some(top), w!("WorkerW"), PCWSTR::null()) {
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
        if let Ok(view) = FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), PCWSTR::null()) {
            if FindWindowExW(Some(progman), None, w!("WorkerW"), PCWSTR::null()).is_ok() {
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

/// Every monitor's rectangle in virtual-screen pixels.
pub fn monitors() -> Vec<RECT> {
    let mut rects: Vec<RECT> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(collect_monitor), LPARAM(&mut rects as *mut Vec<RECT> as isize));
    }
    rects
}

/// Each monitor's width over its height, for whether a sky event would show on any of them.
pub fn monitor_aspects() -> Vec<f64> {
    monitors().iter().map(|m| (m.right - m.left) as f64 / ((m.bottom - m.top).max(1)) as f64).collect()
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

/// Distribute a slower monitor's frames across the shared loop without rounding
/// fractional intervals to a whole number of ticks.
#[derive(Default)]
struct Cadence {
    limit: i64,
    rate: i64,
    credit: i64,
}

impl Cadence {
    fn set_limit(&mut self, limit: i64) {
        if self.limit != limit {
            self.limit = limit;
            self.credit = 0;
            self.rate = 0;
        }
    }

    fn due(&mut self, rate: i64) -> bool {
        if self.rate != rate || self.limit >= rate {
            self.rate = rate;
            self.credit = 0;
            return true;
        }
        self.credit += self.limit;
        if self.credit < rate { return false; }
        self.credit -= rate;
        true
    }
}

#[test]
fn slower_monitor_keeps_its_own_rate() {
    let mut c = Cadence::default();
    for (rate, limit) in [(30, 3), (12, 6), (24, 15), (12, 15), (8, 3)] {
        c.set_limit(limit);
        let frames = (0..rate).filter(|_| c.due(rate)).count();
        assert_eq!(frames as i64, rate.min(limit));
    }
    c.set_limit(i64::MAX);
    assert!(c.due(30));
}

/// One monitor's wallpaper: its window, and the pane that draws to it (its view, and whether a
/// frame is due).
struct Screen {
    /// the monitor's rectangle in virtual-screen pixels, for whether windows cover it
    monitor: RECT,
    pane: Pane,
    cadence: Cadence,
    due_this_tick: bool,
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
            MapWindowPoints(None, Some(host.parent), &mut pts);
            let (w, h) = ((rect.right - rect.left) as u32, (rect.bottom - rect.top) as u32);
            let hwnd = CreateWindowExW(
                WS_EX_NOACTIVATE,
                w!("DeepFieldWallpaper"),
                w!("Deep Field"),
                WS_CHILD | WS_CLIPSIBLINGS,
                pts[0].x, pts[0].y, w as i32, h as i32,
                Some(host.parent),
                None,
                Some(instance.into()),
                None,
            )
            .map_err(|e| log_warn!("no wallpaper window for the display at {},{}: {e}", rect.left, rect.top))
            .ok()?;
            // destroyed if anything below fails or panics, rather than left over the monitor
            let window = OwnedWindow(hwnd);
            if let Some(view) = host.below {
                // just below the icons, above Explorer's own wallpaper layer
                let _ = SetWindowPos(hwnd, Some(view), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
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
            Some(Screen { monitor: rect, pane: Pane::new(view), shown: false,
                      cadence: Cadence { limit: i64::MAX, ..Default::default() }, due_this_tick: true, window })
        }
    }

    /// Where its window is now, in virtual-screen pixels; None when that can't be read.
    fn window_rect(&self) -> Option<RECT> {
        let mut r = RECT::default();
        unsafe { GetWindowRect(self.window.0, &mut r) }.ok().map(|_| r)
    }
}

impl PassScreen for Screen {
    /// False once its window is gone: Explorer took it down with the desktop window it was in.
    fn alive(&self) -> bool {
        unsafe { IsWindow(Some(self.window.0)).as_bool() }
    }

    fn uncovered(&self) -> bool {
        self.pane.uncovered
    }

    /// Paused partway through a transition: end on the new look. A covered screen waits until it
    /// shows again.
    fn due(&mut self, paused: bool) -> bool {
        if paused { return self.pane.end_fade() || self.pane.needs_draw; }
        self.pane.needs_draw || self.due_this_tick
    }

    fn presented(&mut self) {
        self.pane.needs_draw = false;
        self.shown = true;
    }

    fn shown(&self) -> bool {
        self.shown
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

/// What the loop does after a `Screens::tick`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tick {
    /// Make a renderer now (the first, or a new one after a GPU failure), then call
    /// `Screens::renderer_made`.
    pub make_renderer: bool,
    /// A bug in the look's frames has stopped the wallpaper (`FramePanics`), for the tray.
    pub bug_stopped: bool,
}

/// Every monitor's screen, and what decides when they are made again.
pub struct Screens {
    list: Vec<Screen>,
    /// the monitors the last `build` found; None since the displays changed
    built: Option<Vec<RectKey>>,
    /// making the renderer or the screens again after Explorer restarts, the displays change or
    /// the GPU fails, the first renderer, and whether a frame is still behind the icons
    recovery: Recovery,
    /// frames that panic on a bug, which stop the wallpaper until the look changes
    frame_panics: FramePanics,
}

impl Default for Screens {
    /// None yet, and the first renderer still to make (`Recovery::starting`).
    fn default() -> Screens {
        Screens {
            list: Vec::new(),
            built: None,
            recovery: Recovery::starting(),
            frame_panics: FramePanics::default(),
        }
    }
}

impl Screens {
    /// Whether a frame drawn is still behind the desktop icons, shared with the paths outside the
    /// loop that put the desktop back (the session ending, a crash, a stuck quit).
    pub fn restore_owed(&self) -> RestoreOwed {
        self.recovery.restore_owed()
    }

    /// The displays changed or Explorer restarted: the screens are all made again once the
    /// displays have settled.
    pub fn displays_changed(&mut self, now: Instant) {
        self.recovery.displays_changed(now);
    }

    /// True once, when the last display change has settled: the screens are dropped, to be made
    /// again by the next `tick` (unless a GPU failure is pending), and every count starts over.
    pub fn settled(&mut self, now: Instant) -> bool {
        if !self.recovery.settled(now) {
            return false;
        }
        log_info!("the displays changed; making the wallpaper windows again");
        self.list.clear();
        self.built = None;
        true
    }

    /// How long the loop may sleep before a display change settles, if one is waiting.
    pub fn settle_wait(&self, now: Instant) -> Option<Duration> {
        self.recovery.settle_wait(now)
    }

    /// Show on Desktop: a window per monitor, or none and the desktop picture back. The process
    /// keeps running either way, for the tray icon and the schedule. Either way is a fresh start
    /// for the attempt counts and for a look a bug stopped. Turned on, the next `tick` makes the
    /// windows, so none are made while a GPU failure waits for a new renderer.
    pub fn set_on_desktop(&mut self, on: bool) {
        self.recovery.fresh_start();
        self.frame_panics.reset();
        if !on {
            self.take_down();
        }
    }

    /// Drops the screens and, if a frame was drawn since it was last done, sets the desktop picture
    /// again, which Explorer otherwise keeps covered by that frame. Also when the screens are
    /// already gone: a display change drops them without restoring, expecting new ones.
    fn take_down(&mut self) {
        self.list.clear();
        if self.recovery.take_restore() {
            crate::wallpaper::restore_desktop();
        }
    }

    /// Something outside the frames found the GPU lost (the lock screen still): a new renderer.
    pub fn gpu_failed(&mut self) {
        self.recovery.gpu_failed();
    }

    /// Whether every monitor (how many the last `build` found, none known since the displays
    /// changed) has its screen and every screen's window still exists. With no monitors there's
    /// nothing to show, which isn't a failure to report.
    fn ok(&self) -> bool {
        match self.built.as_ref().map(Vec::len) {
            None => false,
            Some(0) => self.list.is_empty(),
            Some(n) => self.list.len() == n && self.list.iter().all(|s| s.alive()),
        }
    }

    /// The recovery step, once a pass (`Recovery::step`, which decides in what order): makes the
    /// screens that are missing, or takes them down while the GPU is down, and says when to make
    /// a renderer. Explorer restarted (taking our windows with its own) and TaskbarCreated was
    /// missed, the desktop window wasn't there yet when last looked for, the GPU was lost, or a
    /// frame failed past fixing. While the GPU is down the desktop picture shows. A monitor
    /// without its screen counts as not ok, so it is tried again (only it: the others are kept),
    /// with the backoff.
    pub fn tick(&mut self, now: Instant, r: Option<&Renderer>, on_desktop: bool, look: &WallpaperConfig) -> Tick {
        let bug_stopped = self.frame_panics.stopped(look);
        let lost = r.is_some_and(Renderer::is_lost);
        let step = self.recovery.step(Inputs { now, lost, on_desktop, bug_stopped, screens_ok: self.ok() });
        match step {
            Step::Idle => {}
            Step::BuildScreens => {
                // a step that builds always follows a renderer made (`Recovery::starting`)
                if let Some(r) = r {
                    self.build(r);
                }
            }
            Step::RemakeRenderer | Step::Wait | Step::GiveUp => {
                self.take_down();
                if step == Step::GiveUp && r.is_none() {
                    log_error!("no GPU after {RENDERER_ATTEMPTS} attempts; trying again when the displays change, \
                                Explorer restarts or Show on Desktop is turned off and on");
                } else if step == Step::GiveUp {
                    log_error!("the GPU failed {RENDERER_ATTEMPTS} times in a row; showing the desktop picture until the \
                                displays change, Explorer restarts or Show on Desktop is turned off and on");
                }
            }
        }
        Tick { make_renderer: step == Step::RemakeRenderer, bug_stopped }
    }

    /// A renderer was made after `Tick::make_renderer`: the screens on it, if they're wanted.
    /// `first`: the first renderer of the run (`Recovery::first_made`).
    pub fn renderer_made(&mut self, r: &Renderer, on_desktop: bool, first: bool) {
        if first {
            self.recovery.first_made(on_desktop);
        } else {
            self.recovery.remade(on_desktop);
        }
        if on_desktop {
            self.build(r);
        }
    }

    /// How long until the next renderer attempt, for the log.
    pub fn renderer_delay(&self) -> Duration {
        self.recovery.renderer_delay()
    }

    /// The tray's note about the wallpaper, as of the last `tick`: the desktop window or a display
    /// that stays missing, or the GPU given up on, until the wallpaper is back (or Show on Desktop
    /// is turned off); before the first renderer (`renderer` false), that the GPU hasn't started,
    /// whether or not the wallpaper is wanted.
    pub fn note(&self, renderer: bool) -> Option<String> {
        let trouble = self.recovery.trouble(self.recovery.wanted(), self.ok());
        if !renderer {
            return Some(no_gpu_note(trouble == Some(Trouble::GpuGaveUp)));
        }
        trouble.map(|t| wallpaper_note(t, !self.list.is_empty()))
    }

    /// Gives each monitor a window and surface: screens whose window lives and whose monitor is
    /// still there are kept (`plan_screens`), and the other monitors get new ones. None are made
    /// when the desktop window isn't there (Explorer not running or still starting) or the GPU is
    /// lost, and a monitor whose surface fails is left without; the next ticks try again. A panic
    /// (wgpu's, configuring a surface on a device lost meanwhile, or any other) is reported to
    /// the recovery as a GPU failure, so it goes through the renderer's attempt limit. Remembers
    /// the monitors it built for, for whether every one has its screen and for `check_placement`.
    fn build(&mut self, r: &Renderer) {
        let keys = monitor_keys();
        let have: Vec<_> = self.list.iter().map(|s| (rect_key(&s.monitor), s.alive())).collect();
        let plan = plan_screens(&keys, &have);
        let mut keep = plan.keep.iter();
        self.list.retain(|_| keep.next().copied().unwrap_or(false));
        let count = self.list.len() + plan.make.len();
        self.built = Some(keys);
        if r.is_lost() {
            self.list.clear();
            return;
        }
        if plan.make.is_empty() {
            return;
        }
        let Some(host) = find_desktop_host() else {
            log_warn!("could not find the desktop window behind the icons");
            return;
        };
        let missing: Vec<RECT> =
            plan.make.iter().map(|&(left, top, right, bottom)| RECT { left, top, right, bottom }).collect();
        // screens made before a panic drop as it unwinds, and each destroys its window
        match catch_unwind(AssertUnwindSafe(|| missing.iter().filter_map(|m| Screen::new(r, &host, *m)).collect::<Vec<_>>())) {
            Ok(made) => {
                if made.len() < missing.len() {
                    log_warn!("{} of {} displays have no wallpaper; trying again later", missing.len() - made.len(), count);
                }
                self.list.extend(made);
            }
            Err(_) => {
                log_error!("making the wallpaper windows failed");
                self.recovery.gpu_failed();
            }
        }
    }

    /// The periodic look at the screens: which of them windows cover, and whether the windows
    /// still match the displays (`Recovery::placement`). A display change whose message was
    /// missed, or a window placed before Explorer moved its desktop window: the screens are made
    /// again, with backoff in case the mismatch doesn't clear.
    pub fn cover_check(&mut self, now: Instant, on_desktop: bool) {
        self.update_uncovered();
        let Some(built) = &self.built else {
            return;
        };
        let list = &self.list;
        let check = || {
            let windows: Vec<_> = list.iter().map(|s| (rect_key(&s.monitor), s.window_rect().map(|r| rect_key(&r)))).collect();
            check_placement(&monitor_keys(), built, &windows)
        };
        if let Some(off) = self.recovery.placement(now, on_desktop, check) {
            // only those: the next tick makes them again
            log_info!("{} wallpaper window(s) not on their display; making them again", off.iter().filter(|&&o| o).count());
            let mut off = off.into_iter();
            self.list.retain(|_| !off.next().unwrap_or(false));
        }
    }

    /// Updates which screens show any desktop (the Mac's occlusion state): a screen under a
    /// maximized or full-screen window, or a stack of them, stops drawing.
    fn update_uncovered(&mut self) {
        if crate::visibility::ignore_occlusion() {
            for s in &mut self.list {
                s.pane.needs_draw |= !s.pane.uncovered;
                s.pane.uncovered = true;
                s.cadence.set_limit(i64::MAX);
            }
            return;
        }
        let rects: Vec<RECT> = self.list.iter().map(|s| s.monitor).collect();
        for (s, limit) in self.list.iter_mut().zip(crate::visibility::frame_limits(&rects)) {
            let shows = limit > 0;
            s.cadence.set_limit(limit);
            if s.pane.uncovered != shows {
                let m = s.monitor;
                log_debug!("{} drawing on the display at {},{} (covered: {})", if shows { "resume" } else { "stop" }, m.left,
                           m.top, !shows);
            }
            // a paused screen that was covered may have lost its picture, so it draws once more
            s.pane.needs_draw |= shows && !s.pane.uncovered;
            s.pane.uncovered = shows;
        }
    }

    /// Pace the loop at the highest rate any visible monitor needs.
    pub fn pace(&mut self, requested: i64) -> i64 {
        let fastest = self.list.iter().filter(|s| s.pane.uncovered).map(|s| s.cadence.limit).max().unwrap_or(1);
        let rate = requested.min(fastest).max(1);
        for s in &mut self.list {
            s.due_this_tick = s.pane.uncovered && s.cadence.due(rate);
        }
        rate
    }

    /// One pass of frames over the screens (`frame_loop::draw_pass`, which marks the restore owed
    /// and writes `record` before drawing; None once the session has ended). Frames that keep
    /// panicking on a bug take the screens down.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_pass(&mut self, r: &Renderer, store: &ConfigStore, events: &EventSchedule, elapsed: f64, demo: &DemoMap,
                     paused: bool, record: Option<&mut Running>) -> Pass {
        let pass = draw_pass(&mut self.list, paused, &mut self.recovery, &mut self.frame_panics, Instant::now(),
                             &store.config, record, |s| s.pane.draw_guarded(r, store, events, elapsed, demo));
        if pass.stop {
            self.take_down();
        }
        pass
    }

    /// Whether any screen is due a frame (`Pane::wants_frame`).
    pub fn wants_frame(&self, paused: bool) -> bool {
        self.list.iter().any(|s| s.pane.wants_frame(paused))
    }

    /// Whether any screen shows some of the desktop.
    pub fn any_uncovered(&self) -> bool {
        self.list.iter().any(|s| s.pane.uncovered)
    }

    /// Every screen draws once: a change made while paused.
    pub fn redraw(&mut self) {
        self.list.iter_mut().for_each(|s| s.pane.needs_draw = true);
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Each screen's pane, for what starts a transition on all of them.
    pub fn panes(&mut self) -> impl Iterator<Item = &mut Pane> {
        self.list.iter_mut().map(|s| &mut s.pane)
    }
}
