//! The wallpaper's windows, one per display, and what keeps them showing: the Linux side of
//! Windows' `screens`, with the same recovery (`deepfield_desktop::recovery`) deciding when the
//! windows and the renderer are made again.
//!
//! Unlike Windows, nothing has to be put back when the windows go: the desktop's own background is
//! under them all along, so taking them down shows it.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;
use std::time::{Duration, Instant};

use x11rb::protocol::xproto::Window;

use deepfield_desktop::frame_loop::{draw_pass, FramePanics, Pane, Pass, PassScreen};
use deepfield_desktop::recovery::{check_placement, plan_screens, Inputs, Recovery, Step, Trouble};
use deepfield_desktop::tray_menu::{no_gpu_note, wallpaper_note};
use deepfield_desktop::unclean_exit::Running;

use crate::config::WallpaperConfig;
use crate::config_store::ConfigStore;
use crate::events::{DemoMap, EventSchedule};
use crate::renderer::Renderer;
use crate::view::View;

use super::x11::{Display, Rect};

/// One display's wallpaper: its window, and the pane that draws to it.
struct Screen {
    monitor: Rect,
    pane: Pane,
    shown: bool,
    alive: bool,
    /// After `pane`, so its surface is dropped before the window it draws to is destroyed.
    window: OwnedWindow,
}

impl Screen {
    fn new(r: &Renderer, display: &Rc<Display>, m: Rect) -> Option<Screen> {
        let win = display
            .make_wallpaper_window(m)
            .map_err(|e| log_warn!("no wallpaper window for the display at {},{}: {e}", m.x, m.y))
            .ok()?;
        // destroyed if anything below fails or panics, rather than left black over the display
        let window = OwnedWindow(display.clone(), win);
        let target = display.surface_target(win)?;
        let surface = unsafe { r.instance.create_surface_unsafe(target) }
            .map_err(|e| log_warn!("no GPU surface for the display at {},{}: {e}", m.x, m.y))
            .ok()?;
        let view = View::new(r, surface, (m.w, m.h))
            .map_err(|e| log_warn!("the display at {},{} can't show the wallpaper: {e}", m.x, m.y))
            .ok()?;
        log_info!("wallpaper window 0x{win:x} on the display at {},{} ({}x{})", m.x, m.y, m.w, m.h);
        Some(Screen { monitor: m, pane: Pane::new(view), shown: false, alive: true, window })
    }
}

impl PassScreen for Screen {
    fn alive(&self) -> bool {
        self.alive
    }

    fn uncovered(&self) -> bool {
        self.pane.uncovered
    }

    fn due(&mut self, paused: bool) -> bool {
        !paused || self.pane.end_fade() || self.pane.needs_draw
    }

    fn presented(&mut self) {
        self.pane.needs_draw = false;
        self.shown = true;
    }

    fn shown(&self) -> bool {
        self.shown
    }
}

/// A window destroyed when dropped, including partway through making a screen.
struct OwnedWindow(Rc<Display>, Window);

impl Drop for OwnedWindow {
    fn drop(&mut self) {
        self.0.destroy_window(self.1);
    }
}

/// What the loop does after a `Screens::tick`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tick {
    pub make_renderer: bool,
    pub bug_stopped: bool,
}

/// Every display's screen, and what decides when they are made again.
pub struct Screens {
    display: Rc<Display>,
    list: Vec<Screen>,
    built: Option<Vec<Rect>>,
    recovery: Recovery,
    frame_panics: FramePanics,
    /// Times the windows were asked to go below the icons' window since they were last made.
    restacks: u32,
}

/// How many times the windows are asked to go below the icons' window before giving up: a window
/// manager that refuses once refuses every time, and each ask is a restack request.
const RESTACK_ATTEMPTS: u32 = 5;

impl Screens {
    pub fn new(display: Rc<Display>) -> Screens {
        Screens { display, list: Vec::new(), built: None, recovery: Recovery::starting(), frame_panics: FramePanics::default(),
                  restacks: 0 }
    }

    pub fn display(&self) -> &Display {
        &self.display
    }

    /// The displays changed: the screens are all made again once they have settled.
    pub fn displays_changed(&mut self, now: Instant) {
        self.recovery.displays_changed(now);
    }

    /// True once, when the last display change has settled.
    pub fn settled(&mut self, now: Instant) -> bool {
        if !self.recovery.settled(now) {
            return false;
        }
        log_info!("the displays changed; making the wallpaper windows again");
        self.list.clear();
        self.built = None;
        true
    }

    pub fn settle_wait(&self, now: Instant) -> Option<Duration> {
        self.recovery.settle_wait(now)
    }

    /// Show on Desktop: a window per display, or none.
    pub fn set_on_desktop(&mut self, on: bool) {
        self.recovery.fresh_start();
        self.frame_panics.reset();
        if !on {
            self.take_down();
        }
    }

    fn take_down(&mut self) {
        self.list.clear();
        // the desktop's own background is under the windows: nothing to put back
        self.recovery.take_restore();
    }

    pub fn gpu_failed(&mut self) {
        self.recovery.gpu_failed();
    }

    /// A window the X server says is gone (`DestroyNotify`) that we didn't destroy ourselves.
    pub fn window_gone(&mut self, win: Window) {
        for s in self.list.iter_mut().filter(|s| s.window.1 == win) {
            log_warn!("the wallpaper window 0x{win:x} was destroyed");
            s.alive = false;
        }
    }

    /// A window's contents were lost (`Expose`): a paused screen draws once more.
    pub fn exposed(&mut self, win: Window) {
        for s in self.list.iter_mut().filter(|s| s.window.1 == win) {
            s.pane.needs_draw = true;
        }
    }

    fn ok(&self) -> bool {
        match self.built.as_ref().map(Vec::len) {
            None => false,
            Some(0) => self.list.is_empty(),
            Some(n) => self.list.len() == n && self.list.iter().all(|s| s.alive),
        }
    }

    /// The recovery step, once a pass (see Windows' `Screens::tick`).
    pub fn tick(&mut self, now: Instant, r: Option<&Renderer>, on_desktop: bool, look: &WallpaperConfig) -> Tick {
        let bug_stopped = self.frame_panics.stopped(look);
        let lost = r.is_some_and(Renderer::is_lost);
        let step = self.recovery.step(Inputs { now, lost, on_desktop, bug_stopped, screens_ok: self.ok() });
        match step {
            Step::Idle => {}
            Step::BuildScreens => {
                if let Some(r) = r {
                    self.build(r);
                }
            }
            Step::RemakeRenderer | Step::Wait | Step::GiveUp => {
                self.take_down();
                if step == Step::GiveUp {
                    log_error!("the GPU failed too many times in a row; no wallpaper until the displays change or Show on \
                                Desktop is turned off and on");
                }
            }
        }
        Tick { make_renderer: step == Step::RemakeRenderer, bug_stopped }
    }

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

    pub fn renderer_delay(&self) -> Duration {
        self.recovery.renderer_delay()
    }

    /// The tray's note about the wallpaper, as of the last `tick`.
    pub fn note(&self, renderer: bool) -> Option<String> {
        let trouble = self.recovery.trouble(self.recovery.wanted(), self.ok());
        if !renderer {
            return Some(no_gpu_note(trouble == Some(Trouble::GpuGaveUp)));
        }
        trouble.map(|t| wallpaper_note(t, !self.list.is_empty()))
    }

    /// Gives each display a window and surface, keeping the screens whose display is still there.
    fn build(&mut self, r: &Renderer) {
        let monitors = self.display.monitors();
        let have: Vec<_> = self.list.iter().map(|s| (s.monitor, s.alive)).collect();
        let plan = plan_screens(&monitors, &have);
        let mut keep = plan.keep.iter();
        self.list.retain(|_| keep.next().copied().unwrap_or(false));
        self.built = Some(monitors);
        if r.is_lost() {
            self.list.clear();
            return;
        }
        if plan.make.is_empty() {
            return;
        }
        let display = self.display.clone();
        match catch_unwind(AssertUnwindSafe(|| plan.make.iter().filter_map(|m| Screen::new(r, &display, *m)).collect::<Vec<_>>())) {
            Ok(made) => {
                if made.len() < plan.make.len() {
                    log_warn!("{} of {} displays have no wallpaper; trying again later", plan.make.len() - made.len(),
                              self.list.len() + plan.make.len());
                }
                if !made.is_empty() {
                    self.restacks = 0;
                }
                self.list.extend(made);
            }
            Err(_) => {
                log_error!("making the wallpaper windows failed");
                self.recovery.gpu_failed();
            }
        }
    }

    fn windows(&self) -> Vec<Window> {
        self.list.iter().map(|s| s.window.1).collect()
    }

    /// The periodic look: which screens windows cover, whether ours are still under the icons, and
    /// whether they still sit on their displays.
    pub fn cover_check(&mut self, now: Instant, on_desktop: bool) {
        let ours = self.windows();
        if !ours.is_empty() && self.restacks < RESTACK_ATTEMPTS && self.display.keep_below(&ours) {
            self.restacks += 1;
            if self.restacks == RESTACK_ATTEMPTS {
                log_warn!("the window manager keeps the wallpaper above the desktop icons' window; the icons are hidden, \
                           but clicks reach them (tried {RESTACK_ATTEMPTS} times; again when the windows are made again)");
            } else {
                log_info!("another desktop window is under the wallpaper; asking for the wallpaper to go below it");
            }
        }
        self.update_uncovered(&ours);
        let Some(built) = &self.built else { return };
        let display = &self.display;
        let list = &self.list;
        let check = || {
            let windows: Vec<_> = list.iter().map(|s| (s.monitor, display.window_rect(s.window.1))).collect();
            check_placement(&display.monitors(), built, &windows)
        };
        if let Some(off) = self.recovery.placement(now, on_desktop, check) {
            log_info!("{} wallpaper window(s) not on their display; making them again", off.iter().filter(|&&o| o).count());
            let mut off = off.into_iter();
            self.list.retain(|_| !off.next().unwrap_or(false));
        }
    }

    fn update_uncovered(&mut self, ours: &[Window]) {
        if super::visibility::ignore_occlusion() || self.list.is_empty() {
            self.list.iter_mut().for_each(|s| s.pane.uncovered = true);
            return;
        }
        let monitors: Vec<Rect> = self.list.iter().map(|s| s.monitor).collect();
        let covering = self.display.covering_windows(ours);
        for (s, shows) in self.list.iter_mut().zip(super::visibility::uncovered(&monitors, &covering)) {
            if s.pane.uncovered != shows {
                let m = s.monitor;
                log_debug!("{} drawing on the display at {},{} (covered: {})", if shows { "resume" } else { "stop" }, m.x, m.y,
                           !shows);
            }
            s.pane.needs_draw |= shows && !s.pane.uncovered;
            s.pane.uncovered = shows;
        }
    }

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

    pub fn wants_frame(&self, paused: bool) -> bool {
        self.list.iter().any(|s| s.pane.wants_frame(paused))
    }

    pub fn any_uncovered(&self) -> bool {
        self.list.iter().any(|s| s.pane.uncovered)
    }

    pub fn redraw(&mut self) {
        self.list.iter_mut().for_each(|s| s.pane.needs_draw = true);
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn panes(&mut self) -> impl Iterator<Item = &mut Pane> {
        self.list.iter_mut().map(|s| &mut s.pane)
    }

    /// The primary display's size, for the lock screen still.
    pub fn primary_size(&self) -> (u32, u32) {
        self.display.monitors().first().map_or((1920, 1080), |m| (m.w, m.h))
    }
}
