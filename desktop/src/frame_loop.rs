//! The live wallpaper's frame loop without the windows: what each display's surface draws and
//! when, the shared shader clock, transitions, frame pacing and the pause policy, the schedule
//! runner, and making the renderer again after a GPU failure. The host owns the windows (one per
//! display, `windows/src/wallpaper.rs` on Windows), gives each a `Pane` over its `View`, and runs
//! the loop around these pieces.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::{Duration, Instant};

use deepfield_core::config::{SceneKind, WallpaperConfig};
use deepfield_core::config_store::ConfigStore;
use deepfield_core::events::{DemoMap, EventSchedule};
use deepfield_core::presets::PresetStore;
use deepfield_core::scene_params::DesktopClock;
use deepfield_core::schedule::{self, LocalCalendar, ScheduleState, ScheduleStore, WallpaperSchedule};
use deepfield_core::transition::TransitionStyle;
use deepfield_render::renderer::{Purpose, Renderer};
use deepfield_render::view::{self, View};

/// What a failed frame needs made again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rebuild {
    /// the windows and surfaces
    Screens,
    /// the GPU device and renderer, then the screens
    Renderer,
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

    /// `draw`, with a panic counted as a GPU failure: some wgpu calls panic rather than return
    /// an error when the device is lost partway through a frame (acquiring, presenting or
    /// configuring a surface, a readback), and the renderer is made again either way.
    pub fn draw_guarded(&mut self, r: &Renderer, store: &ConfigStore, events: &EventSchedule, elapsed: f64,
                        demo: &DemoMap) -> Result<bool, Rebuild> {
        catch_unwind(AssertUnwindSafe(|| self.draw(r, store, events, elapsed, demo))).unwrap_or(Err(Rebuild::Renderer))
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
/// screen plays the same style (ConfigStore.transition does it as the switch is made).
pub fn start_transition<'a>(panes: impl IntoIterator<Item = &'a mut Pane>, r: &Renderer, from: &WallpaperConfig,
                            to: SceneKind, seconds: f64, style: TransitionStyle) {
    let style = style.resolved();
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

/// The time between frames: the frame rate setting, never above the fastest display's refresh
/// rate (the Mac's display link never ticks faster than its display, and with Mailbox nothing
/// else holds frames back), and at most 12 with power saving on, like Low Power Mode on a Mac.
pub fn frame_interval(fps: i64, fastest_display: i64, power_saving: bool) -> Duration {
    let mut fps = fps.clamp(1, fastest_display.max(1)) as u32;
    if power_saving {
        fps = fps.min(12);
    }
    Duration::from_secs_f64(1.0 / fps as f64)
}

/// When the frame after one due at `next` is due. A loop that fell behind (sleep, a slow bake)
/// starts again from `now` rather than racing to catch up.
pub fn next_frame(next: Instant, now: Instant, interval: Duration) -> Instant {
    let after = next + interval;
    if after < now { now + interval } else { after }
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

/// The frame rates Customize offers (FrameRate.choices): the usual ones, each display's refresh
/// rate, and the saved rate whatever set it, so the picker always has it to show.
pub fn frame_rate_choices(displays: &[i64], current: i64) -> Vec<i64> {
    let mut v: Vec<i64> = deepfield_core::config::STANDARD_FPS.to_vec();
    v.extend(displays.iter().copied().filter(|r| (1..=deepfield_core::config::FPS_LIMIT).contains(r)));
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

/// The tray's note when the renderer draws on the CPU, or None on a GPU.
pub fn software_note(r: &Renderer) -> Option<&'static str> {
    r.software().then_some("No supported graphics card; drawing in software")
}

/// A new renderer on the old one's clock, or why there's none yet (a driver still installing,
/// the adapter disabled). The old renderer's shader warm-up stops when it is dropped.
pub fn remake_renderer(old: &Renderer, store: &ConfigStore) -> Result<Renderer, String> {
    let mut r = catch_unwind(|| Renderer::new(Purpose::Live)).unwrap_or_else(|_| Err("the GPU failed while starting".into()))?;
    r.set_clock_start(old.clock_start());
    r.warm(store.config.scene, &Renderer::scene_formats(&store.config), 6);
    log_info!("rendering again on {}", gpu_name(&r));
    Ok(r)
}

// MARK: the schedule

/// Runs the schedule now (Scheduler.evaluate) on `calendar`: switches with a transition on
/// `panes` when an entry is due, and records the switch for the Customize window's status line.
/// The config's save, if it switched.
#[allow(clippy::too_many_arguments)]
pub fn run_schedule<'a>(schedules: &ScheduleStore, state: &mut ScheduleState, store: &mut ConfigStore,
                        presets: &PresetStore, panes: impl IntoIterator<Item = &'a mut Pane>, r: &Renderer, fade: bool,
                        calendar: &impl LocalCalendar) -> Option<Result<(), String>> {
    let before = state.clone();
    let mut saved = None;
    let e = schedule::evaluate(schedules.schedule(), schedule::now(), &store.config, presets.presets(), state, fade, calendar);
    if let Some(sw) = e.switch {
        log_info!("schedule: switching to {}", sw.config.scene.raw());
        start_transition(panes, r, &store.config, sw.config.scene, sw.seconds, sw.style);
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
pub fn schedule_changed(old: &WallpaperSchedule, schedules: &ScheduleStore, state: &mut ScheduleState) {
    if schedules.schedule().enabled && !old.enabled {
        state.last_slot = None;
    }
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
    fn frame_rate_choices_include_the_displays_and_the_current_rate() {
        let v = frame_rate_choices(&[144, 0, 60], 37);
        assert!(v.contains(&144) && v.contains(&37) && v.contains(&60));
        assert!(!v.contains(&0));
        assert!(v.windows(2).all(|w| w[0] < w[1]));
    }
}
