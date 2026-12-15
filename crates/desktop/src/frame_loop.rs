//! The live wallpaper's frame loop without the windows: what each display's surface draws and
//! when, the shared shader clock, transitions, frame pacing and the pause policy, the schedule's
//! switch (run by `wallpaper_loop`), and making the renderer again after a GPU failure. The host
//! owns the windows (one per display, `crates/windows/src/wallpaper.rs` on Windows), gives each a
//! `Pane` over its `View`, and runs the loop around these pieces.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::{Duration, Instant};

use deepfield_core::config::{SceneKind, WallpaperConfig};
use deepfield_core::config_store::ConfigStore;
use deepfield_core::events::{DemoMap, EventSchedule};
use deepfield_core::presets::UserPreset;
use deepfield_core::scene_params::DesktopClock;
use deepfield_core::schedule::{self, LocalCalendar, ScheduleState, Switch, WallpaperSchedule};
use deepfield_core::transition::TransitionStyle;
use deepfield_render::renderer::{Purpose, Renderer};
use deepfield_render::view::{self, View};

use crate::recovery::Recovery;
use crate::supervise::panic_text;
use crate::unclean_exit::Running;

/// What a failed frame needs made again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rebuild {
    /// the windows and surfaces
    Screens,
    /// the GPU device and renderer, then the screens
    Renderer,
    /// Nothing: the frame's own code panicked, a bug a new renderer wouldn't fix (`FramePanics`).
    Bug,
}

/// One display's drawing state: the view that draws to its surface (swap chain, bake, frame
/// target and transition), and whether a frame is due on it.
pub struct Pane {
    /// Whether some of the display shows the desktop. Drawing stops while it's covered.
    pub uncovered: bool,
    /// The screen is due a frame even while paused: it is new, its look changed, or it was
    /// covered. Cleared when a frame is drawn for it.
    pub needs_draw: bool,
    pub view: View,
}

impl Pane {
    pub fn new(view: View) -> Pane {
        Pane { uncovered: true, needs_draw: true, view }
    }

    /// Draws a frame. Ok(true) when one was presented, Ok(false) when this frame is skipped (the
    /// swap chain is being configured again), or what has to be made again for frames to show.
    pub fn draw(&mut self, r: &Renderer, store: &ConfigStore, events: &EventSchedule, elapsed: f64, demo: &DemoMap)
                -> Result<bool, Rebuild> {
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
        let errors = r.error_count();
        let drawn = desktop_clock(|k| self.view.draw(r, c, events, elapsed, demo, Some(k))).map_err(|e| match e {
            view::Rebuild::Surface => Rebuild::Screens,
            view::Rebuild::Renderer => Rebuild::Renderer,
        });
        let new_errors = r.error_count() != errors;
        if new_errors {
            log_error!("the GPU reported an error during a frame; making a new renderer");
        }
        with_gpu_errors(drawn, new_errors)
    }

    /// `draw`, with a panic caught and put down to the GPU or to a bug (`panic_cause`).
    pub fn draw_guarded(&mut self, r: &Renderer, store: &ConfigStore, events: &EventSchedule, elapsed: f64,
                        demo: &DemoMap) -> Result<bool, Rebuild> {
        let errors = r.error_count();
        let payload = match catch_unwind(AssertUnwindSafe(|| self.draw(r, store, events, elapsed, demo))) {
            Ok(drawn) => return drawn,
            Err(p) => p,
        };
        let why = panic_text(payload.as_ref());
        let cause = panic_cause(r.is_lost(), r.error_count() != errors, &why);
        if cause == Rebuild::Bug {
            log_error!("a frame of {} failed on a bug, not the GPU: {why}", store.config.scene.raw());
        }
        Err(cause)
    }

    /// Paused partway through a transition: ends it, so the next frame drawn is the new look.
    pub fn end_fade(&mut self) -> bool {
        let ended = self.view.end_fade();
        // the new look still has to be drawn, or it would stop on the transition's frame
        self.needs_draw |= ended;
        ended
    }

    /// Whether a frame is due on this screen. Unpaused it always is; paused only after a change.
    pub fn wants_frame(&self, paused: bool) -> bool {
        self.uncovered && (!paused || self.needs_draw)
    }
}

/// A frame's outcome given whether the GPU reported errors while it was drawn. wgpu reports an
/// error (out of memory on a bake or bloom texture, an invalid pipeline) and carries on, so the
/// frame presents black or stale and looks healthy; it counts as a failed frame instead, and the
/// recovery makes a new renderer with its usual backoff.
fn with_gpu_errors(drawn: Result<bool, Rebuild>, new_errors: bool) -> Result<bool, Rebuild> {
    if new_errors { Err(Rebuild::Renderer) } else { drawn }
}

/// Whose a panic during a frame is: the GPU's (make a new renderer) or a bug (`Rebuild::Bug`).
/// wgpu reports errors to the device's handler (`GpuHealth`) rather than panicking, and panics
/// itself only on a fatal one ("Error in Device::poll: ..." for a device lost under a poll; "wgpu
/// error: ..." from its default handler), by which time the device is marked lost. So a panic with
/// the device lost, with a new GPU error, or with wgpu's own wording is the GPU's; any other is a
/// bug in the frame's code, which ten new renderers wouldn't fix.
fn panic_cause(lost: bool, new_errors: bool, message: &str) -> Rebuild {
    let wgpus = message.starts_with("Error in ") || message.starts_with("wgpu error");
    if lost || new_errors || wgpus { Rebuild::Renderer } else { Rebuild::Bug }
}

/// Panics in frames, within a minute of each other, before drawing stops.
pub const FRAME_PANICS: u32 = 3;

/// A panic further than this from the last starts the count over, so a rare one doesn't add up to
/// stopping the wallpaper.
pub const PANIC_SPELL: Duration = Duration::from_secs(60);

/// What frames that panic on a bug (`Rebuild::Bug`) do: the frame is skipped, so a passing bug
/// costs a frame; after `FRAME_PANICS` close together the wallpaper stops (the host takes its
/// windows down and the desktop picture shows) until the look changes, since a bug in a scene
/// panics on every frame of it. Counted per pass of the loop, however many displays panicked.
#[derive(Debug, Default)]
pub struct FramePanics {
    count: u32,
    last: Option<Instant>,
    /// The look that stopped drawing.
    stopped_on: Option<WallpaperConfig>,
}

impl FramePanics {
    /// A pass at `now` had a frame panic on a bug while showing `c`. True when that stops drawing.
    pub fn panicked(&mut self, now: Instant, c: &WallpaperConfig) -> bool {
        if self.last.is_some_and(|t| now.saturating_duration_since(t) >= PANIC_SPELL) {
            self.count = 0;
        }
        self.last = Some(now);
        self.count += 1;
        if self.count < FRAME_PANICS {
            return false;
        }
        *self = FramePanics { stopped_on: Some(c.clone()), ..FramePanics::default() };
        true
    }

    /// Whether drawing is stopped with `c` showing. Another look (a scene picked, a setting, the
    /// schedule) starts it again.
    pub fn stopped(&mut self, c: &WallpaperConfig) -> bool {
        if self.stopped_on.as_ref().is_some_and(|s| s != c) {
            self.stopped_on = None;
        }
        self.stopped_on.is_some()
    }

    /// Show on Desktop turned off and on: a fresh start.
    pub fn reset(&mut self) {
        *self = FramePanics::default();
    }
}

// MARK: the frame pass

/// One display as the frame pass sees it: a `Pane` in the host's window.
pub trait PassScreen {
    /// False once its window is gone (on Windows, Explorer took it down with its desktop window).
    fn alive(&self) -> bool;
    /// Some of the display shows the desktop (`Pane::uncovered`).
    fn uncovered(&self) -> bool;
    /// Whether to draw on it this pass: always unpaused; paused, only to end a transition on the
    /// new look or to show a change (`Pane::end_fade`, `Pane::needs_draw`).
    fn due(&mut self, paused: bool) -> bool;
    /// A frame was presented on it.
    fn presented(&mut self);
    /// It presented a frame since it was made, for the screens' backoff (`Recovery::screens_shown`).
    fn shown(&self) -> bool;
}

/// What a frame pass did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Pass {
    /// Frames presented, one per display that presented.
    pub frames: u32,
    /// The look's frames keep panicking on a bug (`FramePanics`): the host takes the screens down,
    /// and the desktop picture shows until the look changes.
    pub stop: bool,
}

/// One pass of the frame loop over the screens: a frame on each uncovered screen that is due one
/// (`draw`, a host's `Pane::draw_guarded`), and what came of it told to `recovery` and `panics`.
/// A screen whose window or surface is gone is dropped, to be made again at the next step through
/// the screens' backoff, and the others keep drawing; a failure only a new renderer fixes ends
/// the pass. A frame may be presented from the first draw on, so the restore it will need is owed,
/// and `record` says so, before any is drawn: a crash or a kill partway through errs toward one
/// restore too many, never a frame left behind the icons. `record` is None once the session has
/// ended, which did its restore and removed the record; nothing is marked ahead then.
#[allow(clippy::too_many_arguments)]
pub fn draw_pass<S: PassScreen>(screens: &mut Vec<S>, paused: bool, recovery: &mut Recovery, panics: &mut FramePanics,
                                now: Instant, look: &WallpaperConfig, record: Option<&mut Running>,
                                mut draw: impl FnMut(&mut S) -> Result<bool, Rebuild>) -> Pass {
    if let Some(running) = record {
        recovery.drawing();
        running.showing(recovery.restore_owed().get());
    }
    let mut pass = Pass::default();
    let mut rebuild = None;
    // a frame panicked on a bug, not the GPU: skipped, and counted
    let mut bug = false;
    // the screens to make again: their window or their surface is gone
    let mut lost = Vec::new();
    for (i, s) in screens.iter_mut().enumerate().filter(|(_, s)| s.uncovered()) {
        if !s.alive() {
            rebuild = Some(Rebuild::Screens);
            lost.push(i);
            continue;
        }
        if !s.due(paused) {
            continue;
        }
        match draw(s) {
            Ok(true) => {
                pass.frames += 1;
                s.presented();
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
    recovery.frame_pass(pass.frames > 0, rebuild == Some(Rebuild::Renderer));
    // one display drawing isn't enough: a screen made again that never presents must not start
    // the screens' backoff over
    if rebuild.is_none() && screens.iter().filter(|s| s.uncovered()).all(|s| s.shown()) {
        recovery.screens_shown();
    }
    if rebuild == Some(Rebuild::Screens) {
        let mut i = 0;
        screens.retain(|_| {
            i += 1;
            !lost.contains(&(i - 1))
        });
    }
    if bug && panics.panicked(now, look) {
        log_error!("frames of {} keep failing on a bug; showing the desktop picture until the look changes",
                   look.scene.raw());
        pass.stop = true;
    }
    pass
}

thread_local! {
    /// The shader clock base every screen shares, so displays showing one scene stay in step
    /// (CoreClock.desktop on the Mac). The core restarts it only where nobody sees the jump.
    static DESKTOP_CLOCK: std::cell::RefCell<DesktopClock> = std::cell::RefCell::new(DesktopClock::default());
}

pub fn desktop_clock<T>(f: impl FnOnce(&mut DesktopClock) -> T) -> T {
    DESKTOP_CLOCK.with(|k| f(&mut k.borrow_mut()))
}

/// Starts a schedule transition from `from` on every screen, over `seconds` (0 cuts). Call it
/// just before the config switches to the new look; Random is resolved here, once, so every
/// screen plays the same style (ConfigStore.transition does it as the switch is made). Reduced
/// motion's calm turns a moving style into a dissolve, timed on its slowed clock.
pub fn start_transition<'a>(panes: impl IntoIterator<Item = &'a mut Pane>, r: &Renderer, from: &WallpaperConfig,
                            to: SceneKind, seconds: f64, style: TransitionStyle) {
    let motion = r.motion();
    let style = motion.transition_style(style);
    let seconds = motion.transition_seconds(seconds);
    let start = r.elapsed();
    // the incoming look starts on a fresh clock, which the switch itself hides
    let (before, _) = desktop_clock(|k| k.transition(start.to_bits(), start, to));
    for p in panes {
        p.view.start_fade(from, before, start, seconds, style);
        p.needs_draw = true;
    }
}

// MARK: pacing

/// How long the loop sleeps when nothing will draw. Messages (control requests, the tray, display
/// and power changes) wake it sooner; the tick is for the config, schedule and preset file checks.
pub const IDLE_TICK: Duration = Duration::from_secs(1);

/// How often each screen checks whether windows cover it. Uncovering the desktop shows the
/// last frame drawn until then, so this is about how long the scene can sit still at a glance.
pub const COVER_CHECK: Duration = Duration::from_millis(200);

/// The wait before the next pass when no screen draws. A screen covered by windows is looked at
/// again every cover check, since uncovering the desktop has no message and shows a frozen frame
/// until then; hidden displays, a paused wallpaper or no screens only need the one-second tick.
pub fn idle_wait(hidden: bool, paused: bool, screens: usize) -> Duration {
    if hidden || paused || screens == 0 { IDLE_TICK } else { COVER_CHECK }
}

/// The target fps is the frame rate setting, never above the fastest display's refresh
/// rate (the Mac's display link never ticks faster than its display, and with Mailbox nothing
/// else holds frames back), and at most 12 with power saving on, like Low Power Mode on a Mac.
pub fn target_fps(fps: i64, fastest_display: i64, power_saving: bool) -> i64 {
    let mut fps = fps.clamp(1, fastest_display.max(1));
    if power_saving {
        fps = fps.min(12);
    }
    fps
}

pub fn frame_interval(fps: i64, fastest_display: i64, power_saving: bool) -> Duration {
    Duration::from_secs_f64(1.0 / target_fps(fps, fastest_display, power_saving) as f64)
}

/// When the frame after one due at `next` is due. A loop that fell behind (sleep, a slow bake)
/// starts again from `now` rather than racing to catch up.
pub fn next_frame(next: Instant, now: Instant, interval: Duration) -> Instant {
    let after = next + interval;
    if after < now { now + interval } else { after }
}

/// How much later than a high-resolution timer the wait's millisecond timeout ends. The timeout
/// only backs the timer up; at the system's 15.6 ms tick it could otherwise race it.
pub const TIMER_BACKSTOP: Duration = Duration::from_millis(16);

/// How the loop sleeps until its next pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoopSleep {
    /// The high-resolution timer's relative due time in the 100 ns units SetWaitableTimer takes,
    /// rounded up so the frame is never woken early; None when there's no timer or nothing to wait.
    pub timer_100ns: Option<i64>,
    /// The wait's timeout in whole milliseconds, rounded up so the loop doesn't spin through the
    /// last fraction of one. Below INFINITE (u32::MAX), which would never time out.
    pub millis: u32,
}

/// The sleep from `now` until the frame due at `next`, or sooner when another wake reason
/// (`cap`, the display change settling) comes first. Messages wake the wait whatever it is.
/// With `precise` (a high-resolution timer exists) the timer ends it; without, the millisecond
/// timeout does, on the system tick.
pub fn loop_sleep(now: Instant, next: Instant, cap: Option<Duration>, precise: bool) -> LoopSleep {
    let d = next.saturating_duration_since(now);
    let d = cap.map_or(d, |c| c.min(d));
    if d.is_zero() {
        return LoopSleep { timer_100ns: None, millis: 0 };
    }
    let ceil_div = |n: u128, unit: u128| n.div_ceil(unit);
    let ms = |d: Duration| ceil_div(d.as_nanos(), 1_000_000).min(u32::MAX as u128 - 1) as u32;
    if precise {
        let ticks = ceil_div(d.as_nanos(), 100).min(i64::MAX as u128) as i64;
        LoopSleep { timer_100ns: Some(ticks), millis: ms(d + TIMER_BACKSTOP) }
    } else {
        LoopSleep { timer_100ns: None, millis: ms(d) }
    }
}

/// The time between presented frames over a stretch, for the verbose log, so pacing on a real
/// machine can be measured. A gap spanning a stop in drawing (paused, covered) isn't counted.
#[derive(Debug, Default)]
pub struct FrameGaps {
    last: Option<Instant>,
    count: u32,
    sum: Duration,
    min: Duration,
    max: Duration,
}

impl FrameGaps {
    /// A pass presented a frame at `at`.
    pub fn presented(&mut self, at: Instant) {
        if let Some(last) = self.last {
            let g = at.saturating_duration_since(last);
            self.min = if self.count == 0 { g } else { self.min.min(g) };
            self.max = self.max.max(g);
            self.sum += g;
            self.count += 1;
        }
        self.last = Some(at);
    }

    /// Drawing stopped: the next frame starts a new run of gaps.
    pub fn stopped(&mut self) {
        self.last = None;
    }

    /// The stretch's gaps as "min/mean/max ms", or None without any, and starts a new stretch.
    pub fn take(&mut self) -> Option<String> {
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let s = (self.count > 0).then(|| {
            format!("{:.1}/{:.1}/{:.1} ms", ms(self.min), ms(self.sum / self.count), ms(self.max))
        });
        *self = FrameGaps { last: self.last, ..FrameGaps::default() };
        s
    }
}

/// A paused wallpaper still shows a change (a scene pick, a setting, a set without a fade) once,
/// as the Mac's does. Pausing starts from what was just drawn, so only a later change counts.
pub struct PausedLook {
    was_paused: bool,
    shown: WallpaperConfig,
}

impl PausedLook {
    pub fn new(c: &WallpaperConfig) -> PausedLook {
        PausedLook { was_paused: false, shown: c.clone() }
    }

    /// Called each pass with whether the wallpaper is paused and the look now. True when every
    /// screen has to draw once to show a change made while paused.
    pub fn changed(&mut self, paused: bool, c: &WallpaperConfig) -> bool {
        let mut redraw = false;
        if paused && (!self.was_paused || *c != self.shown) {
            redraw = self.was_paused;
            self.shown = c.clone();
        }
        self.was_paused = paused;
        redraw
    }
}

/// The frame rates Customize offers (FrameRate.choices): every whole rate from 10 up that each
/// display's refresh rate is a multiple of, so every frame stays on screen for the same number
/// of refreshes (24 fps on 60 Hz alternates 2 and 3), plus the saved rate whatever set it, so the
/// picker always has it to show. Displays with no common rate that high get the slowest
/// display's own; an unknown display counts as 60 Hz.
pub fn frame_rate_choices(displays: &[i64], current: i64) -> Vec<i64> {
    use deepfield_core::config::{FPS_LIMIT, MIN_CHOICE_FPS};
    let mut hz: Vec<i64> = displays.iter().copied().filter(|r| (1..=FPS_LIMIT).contains(r)).collect();
    if hz.is_empty() {
        hz.push(60);
    }
    let lowest = *hz.iter().min().unwrap_or(&60);
    let even_on = |r: i64, on: &[i64]| on.iter().all(|h| h % r == 0);
    let mut v: Vec<i64> = (MIN_CHOICE_FPS..=lowest).filter(|&r| even_on(r, &hz)).collect();
    if v.is_empty() {
        v = (MIN_CHOICE_FPS..=lowest).filter(|&r| lowest % r == 0).collect();
    }
    if v.is_empty() {
        v.push(lowest);     // a display slower than 10 Hz
    }
    v.push(current);
    v.sort();
    v.dedup();
    v
}

// MARK: the renderer

/// The GPU, its backend, kind (integrated, discrete or CPU), shader compiler and driver, as the
/// log and Copy Diagnostics show it.
pub fn gpu_name(r: &Renderer) -> String {
    let a = &r.adapter_info;
    let kind = if r.software() { "CPU, software rendering".to_string() } else { format!("{:?}", a.device_type) };
    let compiler = r.dx12_compiler.map(|c| format!("{c:?}").to_uppercase());
    let driver = [a.driver.as_str(), a.driver_info.as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" ");
    let details: Vec<String> = [Some(format!("{:?}", a.backend)), Some(kind), compiler, Some(driver).filter(|d| !d.is_empty())]
        .into_iter()
        .flatten()
        .collect();
    format!("{} ({})", a.name, details.join(", "))
}

/// The tray's note while the renderer draws on the CPU (`software_note`), short enough to fit
/// whole after a bug's note in the tooltip.
pub fn software_note_text() -> &'static str {
    deepfield_core::text::text("tooltip-software")
}

/// The tray's note when the renderer draws on the CPU, or None on a GPU.
pub fn software_note(r: &Renderer) -> Option<&'static str> {
    r.software().then(software_note_text)
}

/// A renderer, with every scene warmed up from the current one, or why there's none yet (a driver
/// still installing, the adapter disabled). A new one after a GPU failure keeps the `old` one's
/// clock; the old renderer's shader warm-up stops when it is dropped.
pub fn make_renderer(old: Option<&Renderer>, store: &ConfigStore) -> Result<Renderer, String> {
    let mut r = catch_unwind(|| Renderer::new(Purpose::Live)).unwrap_or_else(|_| Err("the GPU failed while starting".into()))?;
    if let Some(old) = old {
        r.set_clock_start(old.clock_start());
        r.take_motion(old);
    }
    r.warm(store.config.scene, &Renderer::scene_formats(&store.config), 6);
    log_info!("rendering {}on {}", if old.is_some() { "again " } else { "" }, gpu_name(&r));
    Ok(r)
}

// MARK: the schedule

/// What has the schedule run, which decides whether a switch fades.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduleRun {
    /// The first renderer has just started: nothing is on screen yet to fade from, so the entry
    /// due cuts straight in (the Mac's launch, Scheduler.start).
    FirstLook,
    /// The idle tick's look each second, or the tray turning the schedule on or skipping ahead:
    /// the wallpaper is up, so a switch fades over the schedule's length.
    Again,
}

/// Works out the switch a run of the schedule makes (Scheduler.evaluate), and records its slot in
/// `state`. Without a renderer nothing is evaluated or recorded: no wallpaper is drawn yet, and
/// the first renderer's run then cuts to whatever is due.
#[allow(clippy::too_many_arguments)]
pub fn schedule_switch(s: &WallpaperSchedule, state: &mut ScheduleState, config: &WallpaperConfig, presets: &[UserPreset],
                       run: ScheduleRun, renderer: bool, now: f64, calendar: &impl LocalCalendar) -> Option<Switch> {
    if !renderer {
        return None;
    }
    let fade = run == ScheduleRun::Again;
    schedule::evaluate(s, now, config, presets, state, fade, calendar).switch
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

    #[test]
    fn the_frame_rate_is_capped_by_the_display_and_power_saving() {
        let hz = |d: Duration| (1.0 / d.as_secs_f64()).round() as i64;
        assert_eq!(hz(frame_interval(30, 60, false)), 30);
        assert_eq!(hz(frame_interval(120, 60, false)), 60);
        assert_eq!(hz(frame_interval(30, 60, true)), 12);
        assert_eq!(hz(frame_interval(8, 60, true)), 8);
        // nonsense in either value still gives at least one frame a second
        assert_eq!(hz(frame_interval(0, 60, false)), 1);
        assert_eq!(hz(frame_interval(30, 0, false)), 1);
    }

    #[test]
    fn a_loop_that_fell_behind_does_not_race_to_catch_up() {
        let t = Instant::now();
        let step = Duration::from_millis(40);
        assert_eq!(next_frame(t, t, step), t + step);
        assert_eq!(next_frame(t, t + Duration::from_millis(10), step), t + step);
        assert_eq!(next_frame(t, t + Duration::from_secs(5), step), t + Duration::from_secs(5) + step);
    }

    #[test]
    fn the_sleep_rounds_up_so_frames_are_never_early_and_the_loop_never_spins() {
        let t = Instant::now();
        let us = Duration::from_micros;
        // 16.6667 ms: the timer gets it to 100 ns, rounded up; the fallback a whole 17 ms
        let s = loop_sleep(t, t + us(16_667), None, true);
        assert_eq!(s.timer_100ns, Some(166_670));
        assert_eq!(s.millis, 17 + TIMER_BACKSTOP.as_millis() as u32);
        assert_eq!(loop_sleep(t, t + us(16_667), None, false), LoopSleep { timer_100ns: None, millis: 17 });
        // a part of a millisecond is a millisecond, not zero (which spun until the frame)
        assert_eq!(loop_sleep(t, t + us(300), None, false).millis, 1);
        assert_eq!(loop_sleep(t, t + Duration::from_nanos(1), None, true).timer_100ns, Some(1));
        // exact values stay exact
        assert_eq!(loop_sleep(t, t + Duration::from_millis(40), None, false).millis, 40);
        assert_eq!(loop_sleep(t, t + Duration::from_millis(40), None, true).timer_100ns, Some(400_000));
    }

    #[test]
    fn a_frame_already_due_does_not_sleep() {
        let t = Instant::now() + Duration::from_secs(1);
        let none = LoopSleep { timer_100ns: None, millis: 0 };
        for precise in [false, true] {
            assert_eq!(loop_sleep(t, t, None, precise), none);
            assert_eq!(loop_sleep(t, t - Duration::from_millis(5), None, precise), none);
            assert_eq!(loop_sleep(t, t + Duration::from_millis(5), Some(Duration::ZERO), precise), none);
        }
    }

    #[test]
    fn another_wake_reason_shortens_the_sleep_but_never_lengthens_it() {
        let t = Instant::now();
        let ms = Duration::from_millis;
        // the display change settles before the frame is due
        assert_eq!(loop_sleep(t, t + ms(1000), Some(ms(250)), false).millis, 250);
        assert_eq!(loop_sleep(t, t + ms(1000), Some(ms(250)), true).timer_100ns, Some(2_500_000));
        // the frame comes first
        assert_eq!(loop_sleep(t, t + ms(20), Some(ms(250)), false).millis, 20);
        assert_eq!(loop_sleep(t, t + ms(20), Some(ms(250)), true).timer_100ns, Some(200_000));
        // a huge wait still times out
        assert_eq!(loop_sleep(t, t + Duration::from_secs(10_000_000), None, false).millis, u32::MAX - 1);
    }

    #[test]
    fn frame_gaps_report_min_mean_max_and_skip_stops() {
        let t = Instant::now();
        let ms = Duration::from_millis;
        let mut g = FrameGaps::default();
        assert_eq!(g.take(), None);
        g.presented(t);
        assert_eq!(g.take(), None);
        g.presented(t + ms(10));
        g.presented(t + ms(30));
        g.presented(t + ms(60));
        assert_eq!(g.take().as_deref(), Some("10.0/20.0/30.0 ms"));
        // the stretch starts again but keeps the last frame, so its first gap counts
        g.presented(t + ms(76));
        assert_eq!(g.take().as_deref(), Some("16.0/16.0/16.0 ms"));
        // a pause isn't a gap
        g.stopped();
        g.presented(t + ms(5000));
        g.presented(t + ms(5017));
        assert_eq!(g.take().as_deref(), Some("17.0/17.0/17.0 ms"));
    }

    #[test]
    fn a_paused_wallpaper_draws_a_change_once() {
        let c = WallpaperConfig::default();
        let mut look = PausedLook::new(&c);
        assert!(!look.changed(false, &c));
        // pausing starts from what was just drawn
        assert!(!look.changed(true, &c));
        assert!(!look.changed(true, &c));
        let mut other = c.clone();
        other.bloom = 0.7;
        assert!(look.changed(true, &other));
        // once
        assert!(!look.changed(true, &other));
        // a change while running is drawn anyway, and pausing again starts from it
        assert!(!look.changed(false, &c));
        assert!(!look.changed(true, &c));
    }

    #[test]
    fn a_frame_with_new_gpu_errors_makes_a_new_renderer() {
        for drawn in [Ok(true), Ok(false), Err(Rebuild::Screens), Err(Rebuild::Renderer)] {
            assert_eq!(with_gpu_errors(drawn, true), Err(Rebuild::Renderer), "{drawn:?}");
            assert_eq!(with_gpu_errors(drawn, false), drawn);
        }
    }

    #[test]
    fn a_panic_is_the_gpus_only_with_a_sign_of_it() {
        assert_eq!(panic_cause(false, false, "index out of bounds: the len is 3 but the index is 7"), Rebuild::Bug);
        assert_eq!(panic_cause(false, false, "called `Option::unwrap()` on a `None` value"), Rebuild::Bug);
        // the device lost, or an error reported during the frame
        assert_eq!(panic_cause(true, false, "anything"), Rebuild::Renderer);
        assert_eq!(panic_cause(false, true, "anything"), Rebuild::Renderer);
        // wgpu's fatal errors, as its handle_error_fatal and default handler word them
        assert_eq!(panic_cause(false, false, "Error in Device::poll: Parent device is lost"), Rebuild::Renderer);
        assert_eq!(panic_cause(false, false, "wgpu error: Validation Error"), Rebuild::Renderer);
    }

    #[test]
    fn frame_panics_stop_drawing_until_the_look_changes() {
        let t = Instant::now();
        let c = WallpaperConfig::default();
        let mut p = FramePanics::default();
        assert!(!p.stopped(&c));
        for i in 0..FRAME_PANICS - 1 {
            assert!(!p.panicked(t + Duration::from_millis(16 * i as u64), &c));
            assert!(!p.stopped(&c));
        }
        assert!(p.panicked(t + Duration::from_millis(100), &c));
        assert!(p.stopped(&c));
        // still stopped on the same look, and a new look draws again
        assert!(p.stopped(&c.clone()));
        let mut other = c.clone();
        other.bloom = 0.7;
        assert!(!p.stopped(&other));
        assert!(!p.stopped(&c));
        // and its count starts from zero
        assert!(!p.panicked(t + Duration::from_secs(1), &other));
    }

    #[test]
    fn rare_frame_panics_do_not_add_up() {
        let t = Instant::now();
        let c = WallpaperConfig::default();
        let mut p = FramePanics::default();
        for i in 0..10u64 {
            assert!(!p.panicked(t + PANIC_SPELL * i as u32, &c), "panic {i}");
        }
        assert!(!p.stopped(&c));
        // a reset forgets the ones close together
        assert!(!p.panicked(t + PANIC_SPELL * 10 + Duration::from_secs(1), &c));
        p.reset();
        assert!(!p.panicked(t + PANIC_SPELL * 10 + Duration::from_secs(2), &c));
    }

    use crate::recovery::{Inputs, Step};

    /// A screen for the frame pass, with the frame it will draw.
    #[derive(Debug)]
    struct Fake {
        id: u32,
        alive: bool,
        uncovered: bool,
        needs_draw: bool,
        shown: bool,
        frame: Result<bool, Rebuild>,
        drawn: u32,
    }

    impl Fake {
        fn new(id: u32, frame: Result<bool, Rebuild>) -> Fake {
            Fake { id, alive: true, uncovered: true, needs_draw: true, shown: false, frame, drawn: 0 }
        }
    }

    impl PassScreen for Fake {
        fn alive(&self) -> bool {
            self.alive
        }
        fn uncovered(&self) -> bool {
            self.uncovered
        }
        fn due(&mut self, paused: bool) -> bool {
            !paused || self.needs_draw
        }
        fn presented(&mut self) {
            self.needs_draw = false;
            self.shown = true;
        }
        fn shown(&self) -> bool {
            self.shown
        }
    }

    /// A run's record in its own temporary folder, removed when the test ends.
    fn record(name: &str) -> (Running, std::path::PathBuf) {
        let path = std::env::temp_dir().join(format!("deepfield-draw-pass-{name}-{}", std::process::id())).join("unclean-exit");
        (Running::begin(path.clone(), "test").0, path)
    }

    /// One pass as a host runs it before the session ends, with a record.
    fn pass(screens: &mut Vec<Fake>, paused: bool, rc: &mut Recovery, panics: &mut FramePanics, now: Instant) -> Pass {
        let (mut running, _) = record("pass");
        draw_pass(screens, paused, rc, panics, now, &WallpaperConfig::default(), Some(&mut running), |s| {
            s.drawn += 1;
            s.frame
        })
    }

    #[test]
    fn the_restore_is_owed_and_recorded_before_the_first_frame_is_drawn() {
        let (mut rc, t) = just_built();
        let owed = rc.restore_owed();
        let (mut running, path) = record("owed");
        let mut screens = vec![Fake::new(1, Ok(true))];
        let mut seen = None;
        draw_pass(&mut screens, false, &mut rc, &mut FramePanics::default(), t, &WallpaperConfig::default(),
                  Some(&mut running), |s| {
                      seen = Some((owed.get(), std::fs::read_to_string(&path).unwrap_or_default()));
                      s.frame
                  });
        let (owed_then, record_then) = seen.unwrap();
        assert!(owed_then);
        assert!(record_then.contains(crate::unclean_exit::SHOWING), "{record_then}");
        drop(running);
        // once the session has ended nothing is marked ahead; a frame presented still owes one
        let (mut rc, t) = just_built();
        let owed = rc.restore_owed();
        let mut ahead = None;
        draw_pass(&mut screens, false, &mut rc, &mut FramePanics::default(), t, &WallpaperConfig::default(), None, |s| {
            ahead = Some(owed.get());
            s.frame
        });
        assert_eq!(ahead, Some(false));
        assert!(owed.get());
    }

    fn step(rc: &mut Recovery, now: Instant, lost: bool, want: bool, screens_ok: bool) -> Step {
        rc.step(Inputs { now, lost, on_desktop: want, bug_stopped: false, screens_ok })
    }

    fn ids(screens: &[Fake]) -> Vec<u32> {
        screens.iter().map(|s| s.id).collect()
    }

    /// A recovery whose screens were just made, so their backoff has counted an attempt.
    fn just_built() -> (Recovery, Instant) {
        let t = Instant::now();
        let mut rc = Recovery::default();
        assert_eq!(step(&mut rc, t, false, true, false), Step::BuildScreens);
        (rc, t)
    }

    #[test]
    fn every_screen_presenting_resets_the_screens_backoff() {
        let (mut rc, t) = just_built();
        let mut screens = vec![Fake::new(1, Ok(true)), Fake::new(2, Ok(true))];
        let p = pass(&mut screens, false, &mut rc, &mut FramePanics::default(), t);
        assert_eq!(p, Pass { frames: 2, stop: false });
        assert!(screens.iter().all(|s| s.shown && !s.needs_draw));
        // a window lost later is replaced at once
        assert_eq!(step(&mut rc, t, false, true, true), Step::Idle);
        assert_eq!(step(&mut rc, t, false, true, false), Step::BuildScreens);
        assert!(rc.take_restore());
    }

    #[test]
    fn a_screen_that_has_not_presented_keeps_the_screens_backoff() {
        let (mut rc, t) = just_built();
        // the second display's surface gives no frame yet
        let mut screens = vec![Fake::new(1, Ok(true)), Fake::new(2, Ok(false))];
        assert_eq!(pass(&mut screens, false, &mut rc, &mut FramePanics::default(), t).frames, 1);
        assert_eq!(ids(&screens), [1, 2]);
        // so a screen lost now waits for the backoff rather than being made again at once
        assert_eq!(step(&mut rc, t, false, true, true), Step::Idle);
        assert_eq!(step(&mut rc, t, false, true, false), Step::Idle);
        // a covered screen doesn't hold it up
        screens[1].uncovered = false;
        pass(&mut screens, false, &mut rc, &mut FramePanics::default(), t);
        assert_eq!(screens[1].drawn, 1);
        assert_eq!(step(&mut rc, t, false, true, true), Step::Idle);
        assert_eq!(step(&mut rc, t, false, true, false), Step::BuildScreens);
    }

    #[test]
    fn a_screen_whose_window_or_surface_is_gone_is_dropped_and_the_others_draw() {
        let (mut rc, t) = just_built();
        let mut gone = Fake::new(2, Ok(true));
        gone.alive = false;
        let mut screens = vec![Fake::new(1, Ok(true)), gone, Fake::new(3, Err(Rebuild::Screens)), Fake::new(4, Ok(true))];
        assert_eq!(pass(&mut screens, false, &mut rc, &mut FramePanics::default(), t).frames, 2);
        assert_eq!(ids(&screens), [1, 4]);
        // made again through the screens' backoff, not at once
        assert_eq!(step(&mut rc, t, false, true, false), Step::Idle);
        assert_eq!(step(&mut rc, t + Duration::from_secs(1), false, true, false), Step::BuildScreens);
    }

    #[test]
    fn a_failure_only_a_new_renderer_fixes_ends_the_pass_and_still_owes_a_restore() {
        let (mut rc, t) = just_built();
        let mut screens = vec![Fake::new(1, Ok(true)), Fake::new(2, Err(Rebuild::Renderer)), Fake::new(3, Ok(true))];
        assert_eq!(pass(&mut screens, false, &mut rc, &mut FramePanics::default(), t).frames, 1);
        assert_eq!(screens[2].drawn, 0);
        assert_eq!(ids(&screens), [1, 2, 3]);
        assert_eq!(step(&mut rc, t, false, true, true), Step::RemakeRenderer);
        assert!(rc.take_restore());
    }

    #[test]
    fn a_pass_that_presents_nothing_owes_nothing_new() {
        let (mut rc, t) = just_built();
        let owed = rc.restore_owed();
        let mut screens = vec![Fake::new(1, Ok(true))];
        screens[0].needs_draw = false;
        // paused with nothing changed: not drawn, and the mark made before the pass is handed back
        assert_eq!(pass(&mut screens, true, &mut rc, &mut FramePanics::default(), t).frames, 0);
        assert_eq!(screens[0].drawn, 0);
        assert!(!owed.get());
        // a change while paused is drawn once
        screens[0].needs_draw = true;
        assert_eq!(pass(&mut screens, true, &mut rc, &mut FramePanics::default(), t).frames, 1);
        assert_eq!(pass(&mut screens, true, &mut rc, &mut FramePanics::default(), t).frames, 0);
        assert!(owed.get());
    }

    #[test]
    fn frames_that_keep_panicking_on_a_bug_stop_the_wallpaper() {
        let (mut rc, t) = just_built();
        let mut panics = FramePanics::default();
        // both displays panic in a pass: counted once per pass
        let mut screens = vec![Fake::new(1, Err(Rebuild::Bug)), Fake::new(2, Err(Rebuild::Bug))];
        for i in 1..FRAME_PANICS {
            let p = pass(&mut screens, false, &mut rc, &mut panics, t + Duration::from_millis(16 * i as u64));
            assert_eq!(p, Pass { frames: 0, stop: false });
        }
        assert!(pass(&mut screens, false, &mut rc, &mut panics, t + Duration::from_millis(100)).stop);
        // a bug is no screen or renderer failure: both stay, and no renderer is made
        assert_eq!(ids(&screens), [1, 2]);
        assert_eq!(step(&mut rc, t, false, true, true), Step::Idle);
        assert!(panics.stopped(&WallpaperConfig::default()));
    }

    #[test]
    fn the_schedule_cuts_in_for_the_first_look_and_fades_after() {
        use deepfield_core::schedule::{FixedOffset, ScheduleEntry, ScheduleTarget};
        let scene = |kind| ScheduleEntry::new(ScheduleTarget::Scene { kind });
        let s = WallpaperSchedule {
            enabled: true, entries: vec![scene(SceneKind::GasGiant), scene(SceneKind::Comet)], anchor: 0.0,
            fade_seconds: 4.0, ..Default::default()
        };
        let mut config = WallpaperConfig::default();
        config.set_scene(SceneKind::Comet);
        let cal = FixedOffset(0.0);
        let switch = |state: &mut ScheduleState, run, renderer| {
            schedule_switch(&s, state, &config, &[], run, renderer, 10.0, &cal).map(|sw| (sw.config.scene, sw.seconds))
        };

        // no renderer yet: nothing evaluated or recorded, so the first renderer still switches
        let mut state = ScheduleState::default();
        assert_eq!(switch(&mut state, ScheduleRun::Again, false), None);
        assert_eq!(state, ScheduleState::default());
        assert_eq!(switch(&mut state, ScheduleRun::FirstLook, true), Some((SceneKind::GasGiant, 0.0)));
        assert!(state.last_slot.is_some());
        // a slot switches once
        assert_eq!(switch(&mut state, ScheduleRun::Again, true), None);

        // with the wallpaper up, the switch fades over the schedule's length
        let mut state = ScheduleState::default();
        assert_eq!(switch(&mut state, ScheduleRun::Again, true), Some((SceneKind::GasGiant, 4.0)));

        // a schedule turned off doesn't switch
        let off = WallpaperSchedule { enabled: false, ..s.clone() };
        let mut state = ScheduleState::default();
        assert!(schedule_switch(&off, &mut state, &config, &[], ScheduleRun::Again, true, 10.0, &cal).is_none());
    }

    #[test]
    fn frame_rate_choices_divide_every_display() {
        assert_eq!(frame_rate_choices(&[60], 30), [10, 12, 15, 20, 30, 60]);
        assert_eq!(frame_rate_choices(&[120], 30), [10, 12, 15, 20, 24, 30, 40, 60, 120]);
        assert_eq!(frame_rate_choices(&[144], 24), [12, 16, 18, 24, 36, 48, 72, 144]);
        assert_eq!(frame_rate_choices(&[165], 55), [11, 15, 33, 55, 165]);
        // even on both screens
        assert_eq!(frame_rate_choices(&[60, 120, 0], 30), [10, 12, 15, 20, 30, 60]);
        assert_eq!(frame_rate_choices(&[144, 60], 12), [12]);
        // nothing from 10 up divides both: the slower screen's own
        assert_eq!(frame_rate_choices(&[144, 165], 24), [12, 16, 18, 24, 36, 48, 72, 144]);
        // a saved rate that doesn't fit stays listed
        assert_eq!(frame_rate_choices(&[60], 24), [10, 12, 15, 20, 24, 30, 60]);
        // no display known: as 60 Hz
        assert_eq!(frame_rate_choices(&[], 30), frame_rate_choices(&[60], 30));
        assert_eq!(frame_rate_choices(&[8], 8), [8]);
    }
}
