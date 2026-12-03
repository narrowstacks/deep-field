//! Keeping the wallpaper alive through GPU trouble: what to do when a surface gives no frame,
//! how long to wait between attempts to make the GPU device again, and a record of the device's
//! errors and loss in place of wgpu's default handler, which panics on the first error.
//!
//! No platform code: the decisions are here, and the host (the Windows wallpaper today) acts on
//! them with its windows and surfaces.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What a host does when `Surface::get_current_texture` fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceAction {
    /// Draw nothing this frame and try again at the next.
    Skip,
    /// Configure the surface again (a new swap chain), then try at the next frame.
    Reconfigure,
    /// Make the window and its surface again: reconfiguring hasn't helped.
    RebuildSurface,
    /// The GPU itself failed: make the device, the renderer and every surface again.
    RebuildRenderer,
}

/// Failures in a row on one surface before it is made again. A timeout blocks for up to a second
/// in wgpu, so this also bounds how long a stuck swap chain stalls the loop.
pub const SURFACE_RETRIES: u32 = 3;

/// One surface's failures in a row, so a fix that doesn't take moves on to a bigger one.
#[derive(Debug, Default)]
pub struct SurfaceRecovery {
    failures: u32,
}

impl SurfaceRecovery {
    /// A frame was acquired: the surface is healthy again.
    pub fn acquired(&mut self) {
        self.failures = 0;
    }

    /// Timeout (the GPU busy, or the window briefly unable to show) waits a frame; Outdated and
    /// Lost (a resize, a display or mode change) need a new swap chain. Validation is the device's
    /// problem, not the surface's: wgpu reports a device out of memory or lost that way. Occluded
    /// (Metal only, a hidden window) isn't a failure, so it skips without counting. Pass only the
    /// statuses that carry no frame.
    pub fn failed(&mut self, e: &wgpu::CurrentSurfaceTexture) -> SurfaceAction {
        use wgpu::CurrentSurfaceTexture as S;
        match e {
            S::Occluded => return SurfaceAction::Skip,
            S::Validation => {
                self.failures = 0;
                return SurfaceAction::RebuildRenderer;
            }
            _ => {}
        }
        self.failures += 1;
        if self.failures > SURFACE_RETRIES {
            self.failures = 0;
            return SurfaceAction::RebuildSurface;
        }
        match e {
            S::Timeout => SurfaceAction::Skip,
            _ => SurfaceAction::Reconfigure,
        }
    }
}

/// Exponential backoff for an attempt that may keep failing (making the GPU device again while a
/// driver installs, finding the desktop window while Explorer starts), with a cap on the wait and
/// on the number of attempts, so a failure that never clears doesn't recompile every shader
/// forever.
#[derive(Debug)]
pub struct Backoff {
    failures: u32,
    next: Option<Instant>,
    first: Duration,
    max: Duration,
    limit: u32,
}

impl Backoff {
    pub fn new(first: Duration, max: Duration, limit: u32) -> Backoff {
        Backoff { failures: 0, next: None, first, max, limit }
    }

    /// Whether an attempt may be made now.
    pub fn due(&self, now: Instant) -> bool {
        !self.gave_up() && self.next.is_none_or(|t| now >= t)
    }

    /// An attempt failed: the next waits twice as long as the last, up to the cap.
    pub fn failed(&mut self, now: Instant) {
        self.failures = self.failures.saturating_add(1);
        self.next = Some(now + self.delay());
    }

    /// Success, or a fresh reason to try (a display change, Explorer back): start over.
    pub fn reset(&mut self) {
        self.failures = 0;
        self.next = None;
    }

    pub fn gave_up(&self) -> bool {
        self.failures >= self.limit
    }

    pub fn failures(&self) -> u32 {
        self.failures
    }

    /// The wait after the latest failure.
    pub fn delay(&self) -> Duration {
        let doublings = self.failures.saturating_sub(1).min(31);
        self.first.saturating_mul(1u32 << doublings).min(self.max)
    }
}

/// What a host's loop does this pass to get its frames showing again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing to fix.
    Idle,
    /// Make the windows and surfaces: there are none, or one's window is gone.
    BuildScreens,
    /// The GPU is down: drop the screens (the desktop picture shows) and make a new renderer now.
    RemakeRenderer,
    /// The GPU is down and the next attempt isn't due: no screens meanwhile.
    Wait,
    /// The GPU is down and attempts have stopped. Returned once, to report it; then `Wait`.
    GiveUp,
}

/// Attempts at a new renderer, with no frame shown between them, before giving up.
pub const RENDERER_ATTEMPTS: u32 = 10;

/// Whether a frame presented is still behind the desktop icons, so the desktop picture must be
/// set again to replace it. Shared: the loop sets and takes it, and the session's end (in the
/// window procedure) and a crash handler's thread read or take it too.
#[derive(Clone, Debug, Default)]
pub struct RestoreOwed(Arc<AtomicBool>);

impl RestoreOwed {
    /// A frame was presented.
    pub fn mark(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// Whether a restore is owed, without settling it.
    pub fn get(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    /// Whether a restore is owed, settling it: only one caller gets true per frame drawn.
    pub fn take(&self) -> bool {
        self.0.swap(false, Ordering::SeqCst)
    }
}

/// The host loop's recovery decisions: when to make the renderer or the screens again, with
/// backoff on both. The renderer's attempts back off from a second to a minute and stop after
/// `RENDERER_ATTEMPTS` without a frame shown, so a failure that never clears doesn't recompile
/// every shader forever; the screens' (finding the desktop window while Explorer starts) back off
/// to 10 seconds and never stop, since looking is cheap.
#[derive(Debug)]
pub struct Recovery {
    gpu_failed: bool,
    renderer: Backoff,
    screens: Backoff,
    gave_up_reported: bool,
    /// A frame was presented since the desktop picture was last set again. Explorer keeps the
    /// last frame drawn behind the icons until then, also after the windows are gone.
    drawn: RestoreOwed,
    /// Every screen showing presented a frame since the screens were last made
    /// (`screens_shown`).
    shown: bool,
    /// Whether a restore was owed before the pass under way (`drawing`) marked it, so a pass
    /// that ends with nothing presented and nothing failed can hand back what it marked.
    owed_before_pass: Option<bool>,
}

impl Default for Recovery {
    fn default() -> Recovery {
        Recovery {
            gpu_failed: false,
            renderer: renderer_backoff(),
            screens: Backoff::new(Duration::from_secs(1), Duration::from_secs(10), u32::MAX),
            gave_up_reported: false,
            drawn: RestoreOwed::default(),
            shown: false,
            owed_before_pass: None,
        }
    }
}

/// The renderer's attempts: from a second to a minute apart, `RENDERER_ATTEMPTS` of them. Also
/// the first renderer's at startup (`Recovery::starting`).
fn renderer_backoff() -> Backoff {
    Backoff::new(Duration::from_secs(1), Duration::from_secs(60), RENDERER_ATTEMPTS)
}

/// Failed attempts in a row at the screens before the user is told: by then (about 15 seconds)
/// Explorer starting up at sign-in has usually made its desktop window.
pub const SCREENS_REPORTED: u32 = 5;

/// Why the wallpaper isn't showing, for the tray to say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// The screens keep failing to be made: no desktop window behind the icons, or a display's
    /// surface failing.
    NoScreens,
    /// The renderer's attempts ran out (`Step::GiveUp`).
    GpuGaveUp,
}

/// Which screens to keep and which monitors need one made, from `plan_screens`.
#[derive(Debug, PartialEq, Eq)]
pub struct ScreenPlan<T> {
    /// One per screen, in order: whether it stays.
    pub keep: Vec<bool>,
    pub make: Vec<T>,
}

/// When the screens are made again: a screen stays while its window lives and its monitor is
/// still there, and only the monitors without one get a new screen. So a display whose surface
/// keeps failing is retried alone, without remaking (and restarting the scene on) the ones that
/// work. `screens` is each screen's monitor and whether its window lives.
pub fn plan_screens<T: PartialEq + Copy>(monitors: &[T], screens: &[(T, bool)]) -> ScreenPlan<T> {
    let mut kept: Vec<T> = Vec::new();
    let keep = screens
        .iter()
        .map(|&(m, alive)| {
            let stays = alive && monitors.contains(&m) && !kept.contains(&m);
            if stays {
                kept.push(m);
            }
            stays
        })
        .collect();
    let mut make: Vec<T> = Vec::new();
    for &m in monitors {
        if !kept.contains(&m) && !make.contains(&m) {
            make.push(m);
        }
    }
    ScreenPlan { keep, make }
}

/// How long after the last display message the screens are made again. Explorer moves and
/// resizes its own desktop windows a moment after the displays change (a monitor added to the
/// left moves the virtual screen's origin), and windows placed before that end up offset.
pub const DISPLAY_SETTLE: Duration = Duration::from_millis(500);

/// Waits for the displays to settle: each display message (or a check finding the displays
/// changed) pushes the rebuild back to `DISPLAY_SETTLE` after it.
#[derive(Debug, Default)]
pub struct DisplaySettle {
    due: Option<Instant>,
}

impl DisplaySettle {
    /// The displays changed, or Explorer restarted.
    pub fn changed(&mut self, now: Instant) {
        self.due = Some(now + DISPLAY_SETTLE);
    }

    /// A change is waiting to settle.
    pub fn pending(&self) -> bool {
        self.due.is_some()
    }

    /// Whether to make the screens again now: true once, when the last change has settled.
    pub fn take_due(&mut self, now: Instant) -> bool {
        let due = self.due.is_some_and(|t| now >= t);
        if due {
            self.due = None;
        }
        due
    }

    /// How long the loop may sleep before the rebuild is due, if one is waiting.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        self.due.map(|t| t.saturating_duration_since(now))
    }
}

/// What the periodic look at the windows finds, from `check_placement`.
#[derive(Debug, PartialEq, Eq)]
pub enum Placement {
    /// Every window is where its monitor is, and the monitors are the ones the screens were made for.
    Fine,
    /// The monitors aren't the ones last built for: a display change whose message was missed.
    DisplaysChanged,
    /// One per screen, in order: whether its window is off its monitor (moved or resized under
    /// it, as when Explorer's desktop window moved after the screen was placed).
    Misplaced(Vec<bool>),
}

/// Compares what the screens were made for with what is there now. `monitors` is every monitor
/// now, `built` the monitors the screens were last made for, and `screens` each screen's monitor
/// with its window's rectangle now (None when it can't be read, as for a window already gone,
/// which the screens' own check handles). The monitors are compared in any order.
pub fn check_placement<T: PartialEq + Copy>(monitors: &[T], built: &[T], screens: &[(T, Option<T>)]) -> Placement {
    let same = monitors.len() == built.len()
        && monitors.iter().all(|m| built.contains(m))
        && built.iter().all(|m| monitors.contains(m));
    if !same {
        return Placement::DisplaysChanged;
    }
    let off: Vec<bool> = screens.iter().map(|&(m, window)| window.is_some_and(|w| w != m)).collect();
    if off.contains(&true) {
        Placement::Misplaced(off)
    } else {
        Placement::Fine
    }
}

/// Fixes in a row for what `check_placement` finds before it stops trying. A mismatch a rebuild
/// never clears (a desktop window that places ours somewhere else, as a mirrored one might) would
/// otherwise remake the screen, with a black frame each time, forever.
pub const PLACEMENT_ATTEMPTS: u32 = 5;

/// Backoff for fixing what `check_placement` finds, so a mismatch that a rebuild doesn't clear
/// remakes the screens a second, then 2, 4 and 8 seconds, apart rather than at every check, and
/// stops after `PLACEMENT_ATTEMPTS` until a check finds everything in place or the displays change.
#[derive(Debug)]
pub struct PlacementFixes {
    backoff: Backoff,
    gave_up_reported: bool,
}

impl Default for PlacementFixes {
    fn default() -> PlacementFixes {
        PlacementFixes {
            backoff: Backoff::new(Duration::from_secs(1), Duration::from_secs(60), PLACEMENT_ATTEMPTS),
            gave_up_reported: false,
        }
    }
}

impl PlacementFixes {
    /// What a check found, and whether to act on it now: `Fine` starts over and returns None; a
    /// mismatch is returned when a fix is due, and counted.
    pub fn found(&mut self, now: Instant, placement: Placement) -> Option<Placement> {
        if placement == Placement::Fine {
            self.reset();
            return None;
        }
        if !self.backoff.due(now) {
            return None;
        }
        self.backoff.failed(now);
        Some(placement)
    }

    /// True once when the attempts have run out, to log that it stopped.
    pub fn take_gave_up(&mut self) -> bool {
        let report = self.backoff.gave_up() && !self.gave_up_reported;
        self.gave_up_reported |= report;
        report
    }

    /// The displays changed and the screens were all made again: a fresh start.
    pub fn reset(&mut self) {
        self.backoff.reset();
        self.gave_up_reported = false;
    }
}

impl Recovery {
    /// The state at launch, before there is a renderer: the first is made through the same backoff
    /// as one lost later, since the GPU may not be ready yet (a driver installing at sign-in).
    pub fn starting() -> Recovery {
        Recovery { gpu_failed: true, ..Recovery::default() }
    }

    /// A frame or a screen failed in a way only a new renderer fixes (a panic, out of memory).
    pub fn gpu_failed(&mut self) {
        self.gpu_failed = true;
    }

    /// `lost`: the renderer's device is lost. `want_screens`: the wallpaper should show.
    /// `screens_ok`: there are screens and all their windows exist.
    pub fn step(&mut self, now: Instant, lost: bool, want_screens: bool, screens_ok: bool) -> Step {
        if self.gpu_failed || lost {
            if self.renderer.due(now) {
                self.renderer.failed(now);
                return Step::RemakeRenderer;
            }
            if self.renderer.gave_up() && !self.gave_up_reported {
                self.gave_up_reported = true;
                return Step::GiveUp;
            }
            return Step::Wait;
        }
        if want_screens && screens_ok && self.shown {
            // every screen is up and drawing: a window lost later is replaced at once
            self.screens.reset();
        } else if want_screens && !screens_ok && self.screens.due(now) {
            // Counted until every screen is up and each has shown a frame, so a screen that is
            // made but never presents backs off too, also while the other displays draw, and so
            // does a display that can't be made at all.
            self.screens.failed(now);
            self.shown = false;
            return Step::BuildScreens;
        }
        Step::Idle
    }

    /// A new renderer was made. It counts as an attempt until a frame shows on it; with no
    /// screens wanted there will be no frame, so the count starts over now.
    pub fn remade(&mut self, want_screens: bool) {
        self.gpu_failed = false;
        if !want_screens {
            self.renderer.reset();
        }
    }

    /// One pass of the frame loop over every screen: whether any screen presented, and whether
    /// any frame failed in a way only a new renderer fixes. A failure wins: one display presenting
    /// before another fails would otherwise reset the backoff every pass, and a renderer that
    /// keeps failing would be made again every second forever. The frame shown still has to be
    /// replaced by the desktop picture.
    pub fn frame_pass(&mut self, presented: bool, renderer_failed: bool) {
        // Nothing reached the screen and nothing failed (a surface that gave no frame, say): the
        // pass's mark is handed back, so a renderer that never draws doesn't owe a restore. A
        // failed pass keeps it, as the frame may have been presented before the error came.
        if self.owed_before_pass.take() == Some(false) && !presented && !renderer_failed {
            self.drawn.take();
        }
        if renderer_failed {
            if presented {
                self.drawn.mark();
            }
            self.gpu_failed();
        } else if presented {
            self.presented();
        }
    }

    /// Frames are about to be drawn, and any of them may be presented: a restore is owed from now
    /// on, before one is, so nothing that reads the flag meanwhile (a crash's record) misses it.
    pub fn drawing(&mut self) {
        self.owed_before_pass = Some(self.drawn.get());
        self.drawn.mark();
    }

    /// A frame was presented: the renderer works, and its later failures start counting from
    /// zero.
    pub fn presented(&mut self) {
        self.drawn.mark();
        self.renderer.reset();
        self.gave_up_reported = false;
    }

    /// Every screen that isn't covered has presented a frame since it was made. The screens'
    /// count starts over at the next step that finds every screen up; one display presenting
    /// isn't enough, or a screen made again that never presents would be made again at once.
    pub fn screens_shown(&mut self) {
        self.shown = true;
    }

    /// The screens were taken down for good (the GPU failed, Show on Desktop turned off): whether
    /// the desktop picture must be set again to replace the last frame drawn. True once after
    /// frames were presented, however the screens went (a display change drops them without
    /// restoring).
    pub fn take_restore(&mut self) -> bool {
        self.drawn.take()
    }

    /// The flag `take_restore` reads, for the paths outside the loop that put the desktop back
    /// (the session ending, a crash), so a restore is done once and only when a frame is owed one.
    pub fn restore_owed(&self) -> RestoreOwed {
        self.drawn.clone()
    }

    /// A new reason to try (displays changed, Explorer restarted, Show on Desktop toggled):
    /// attempts start over, also after giving up.
    pub fn fresh_start(&mut self) {
        self.renderer.reset();
        self.screens.reset();
        self.gave_up_reported = false;
    }

    /// How long until the next renderer attempt, for the log.
    pub fn renderer_delay(&self) -> Duration {
        self.renderer.delay()
    }

    /// What to tell the user about the wallpaper not showing, if anything: after the renderer
    /// gave up (until a frame shows or a fresh start), or once the screens have failed
    /// `SCREENS_REPORTED` times in a row and still aren't all up. Arguments as for `step`.
    pub fn trouble(&self, want_screens: bool, screens_ok: bool) -> Option<Trouble> {
        if self.gave_up_reported {
            return Some(Trouble::GpuGaveUp);
        }
        (want_screens && !screens_ok && self.screens.failures() >= SCREENS_REPORTED).then_some(Trouble::NoScreens)
    }
}

/// Failed renders of the lock screen still on a working GPU before it stops trying until the look
/// or the setting changes. A render that fails there is a bug, not a passing state, and retrying
/// it forever would redo a full-screen render every `STILL_RETRY`.
pub const STILL_ATTEMPTS: u32 = 3;

/// The wait before rendering the still again after it failed on a working GPU.
pub const STILL_RETRY: Duration = Duration::from_secs(30);

/// What a host does after a one-off render for the wallpaper process (the lock screen still)
/// failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StillRetry {
    /// The GPU was lost: report it (`Recovery::gpu_failed`) and render again on the new renderer.
    NewRenderer,
    /// The GPU works, so the render itself failed: try again after `STILL_RETRY`, without
    /// touching the renderer or the wallpaper.
    Later,
    /// It failed `STILL_ATTEMPTS` times on a working GPU: stop until something changes.
    GiveUp,
}

/// Failures in a row of the lock screen still, for `StillRetry`.
#[derive(Debug, Default)]
pub struct StillRetries {
    failures: u32,
}

impl StillRetries {
    /// A render failed; `lost` is whether the renderer's device is lost. Losses aren't counted
    /// here: the renderer's own attempts (`Recovery`) limit those.
    pub fn failed(&mut self, lost: bool) -> StillRetry {
        if lost {
            return StillRetry::NewRenderer;
        }
        self.failures += 1;
        if self.failures >= STILL_ATTEMPTS {
            self.failures = 0;
            return StillRetry::GiveUp;
        }
        StillRetry::Later
    }

    /// A render worked, or there is a new reason to try (a new look, Set Now).
    pub fn reset(&mut self) {
        self.failures = 0;
    }
}

/// The first errors are printed; after that only counted, since a broken pipeline fails every
/// frame.
const LOGGED_ERRORS: u32 = 10;

/// A device's errors and whether it was lost, filled in by the handlers `watch` installs. wgpu's
/// default error handler panics, which would end the wallpaper on a driver reset.
#[derive(Debug, Default)]
pub struct GpuHealth {
    lost: AtomicBool,
    errors: AtomicU32,
    first_error: Mutex<Option<String>>,
}

impl GpuHealth {
    /// Installs the uncaptured-error and device-lost handlers on `device`.
    pub fn watch(device: &wgpu::Device) -> Arc<GpuHealth> {
        let health = Arc::new(GpuHealth::default());
        let h = health.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| h.error(e.to_string())));
        let h = health.clone();
        device.set_device_lost_callback(move |reason, message| h.device_lost(reason, &message));
        health
    }

    /// The device was lost (a driver update or reset, the adapter disabled or removed). Every
    /// call on it fails from here on, and some in wgpu panic; make a new one.
    pub fn is_lost(&self) -> bool {
        self.lost.load(Ordering::Acquire)
    }

    /// The first error the device reported, if any.
    pub fn first_error(&self) -> Option<String> {
        self.first_error.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub fn error_count(&self) -> u32 {
        self.errors.load(Ordering::Relaxed)
    }

    pub(crate) fn error(&self, message: String) {
        let n = self.errors.fetch_add(1, Ordering::Relaxed);
        // after a loss every call fails; the loss itself was reported
        if !self.is_lost() && n < LOGGED_ERRORS {
            deepfield_core::log_error!("GPU error: {message}");
        }
        if n == 0 {
            *self.first_error.lock().unwrap_or_else(|p| p.into_inner()) = Some(message);
        }
    }

    /// Every reason is a loss: wgpu no longer calls this when the device is dropped or the
    /// callback replaced, and Destroyed is how DEEPFIELD_TEST_GPU_LOSS stands in for one.
    fn device_lost(&self, reason: wgpu::DeviceLostReason, message: &str) {
        if !self.lost.swap(true, Ordering::AcqRel) {
            deepfield_core::log_error!("GPU device lost ({reason:?}): {message}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::CurrentSurfaceTexture as Status;

    #[test]
    fn timeouts_skip_then_rebuild_the_surface() {
        let mut s = SurfaceRecovery::default();
        for _ in 0..SURFACE_RETRIES {
            assert_eq!(s.failed(&Status::Timeout), SurfaceAction::Skip);
        }
        assert_eq!(s.failed(&Status::Timeout), SurfaceAction::RebuildSurface);
        // and it starts counting again for the new surface
        assert_eq!(s.failed(&Status::Timeout), SurfaceAction::Skip);
    }

    #[test]
    fn lost_and_outdated_reconfigure_until_it_stops_helping() {
        let mut s = SurfaceRecovery::default();
        assert_eq!(s.failed(&Status::Outdated), SurfaceAction::Reconfigure);
        assert_eq!(s.failed(&Status::Lost), SurfaceAction::Reconfigure);
        assert_eq!(s.failed(&Status::Timeout), SurfaceAction::Skip);
        assert_eq!(s.failed(&Status::Lost), SurfaceAction::RebuildSurface);
    }

    #[test]
    fn a_frame_clears_the_count() {
        let mut s = SurfaceRecovery::default();
        for _ in 0..10 {
            assert_eq!(s.failed(&Status::Lost), SurfaceAction::Reconfigure);
            assert_eq!(s.failed(&Status::Outdated), SurfaceAction::Reconfigure);
            s.acquired();
        }
    }

    #[test]
    fn a_device_error_rebuilds_the_device_at_once() {
        let mut s = SurfaceRecovery::default();
        assert_eq!(s.failed(&Status::Validation), SurfaceAction::RebuildRenderer);
    }

    #[test]
    fn a_hidden_window_skips_without_counting() {
        let mut s = SurfaceRecovery::default();
        for _ in 0..10 {
            assert_eq!(s.failed(&Status::Occluded), SurfaceAction::Skip);
        }
        assert_eq!(s.failed(&Status::Lost), SurfaceAction::Reconfigure);
    }

    #[test]
    fn backoff_doubles_up_to_the_cap_then_gives_up() {
        let t0 = Instant::now();
        let mut b = Backoff::new(Duration::from_secs(1), Duration::from_secs(60), 9);
        assert!(b.due(t0));
        let mut waits = Vec::new();
        let mut now = t0;
        while !b.gave_up() {
            b.failed(now);
            waits.push(b.delay().as_secs());
            assert!(!b.due(now));
            assert!(b.gave_up() || !b.due(now + b.delay() - Duration::from_millis(1)));
            now += b.delay();
            assert_eq!(b.due(now), !b.gave_up());
        }
        assert_eq!(waits, [1, 2, 4, 8, 16, 32, 60, 60, 60]);
        b.reset();
        assert!(b.due(now));
        assert_eq!(b.failures(), 0);
    }

    #[test]
    fn backoff_delay_does_not_overflow() {
        let mut b = Backoff::new(Duration::from_secs(1), Duration::from_secs(60), u32::MAX);
        for _ in 0..100 {
            b.failed(Instant::now());
        }
        assert_eq!(b.delay(), Duration::from_secs(60));
    }

    /// Steps until a remake is due again, failing each attempt; returns how many remakes ran.
    fn fail_remakes(rc: &mut Recovery, now: &mut Instant) -> u32 {
        let mut n = 0;
        for _ in 0..10_000 {
            match rc.step(*now, false, true, false) {
                Step::RemakeRenderer => n += 1,
                Step::Wait => *now += Duration::from_secs(1),
                Step::GiveUp => return n,
                s => panic!("unexpected {s:?}"),
            }
        }
        panic!("never gave up");
    }

    #[test]
    fn healthy_loop_builds_missing_screens_with_backoff() {
        let t = Instant::now();
        let mut rc = Recovery::default();
        assert_eq!(rc.step(t, false, false, false), Step::Idle);
        assert_eq!(rc.step(t, false, true, true), Step::Idle);
        assert_eq!(rc.step(t, false, true, false), Step::BuildScreens);
        // the desktop window isn't back yet: wait a second, then two, ...
        assert_eq!(rc.step(t, false, true, false), Step::Idle);
        assert_eq!(rc.step(t + Duration::from_secs(1), false, true, false), Step::BuildScreens);
        assert_eq!(rc.step(t + Duration::from_secs(2), false, true, false), Step::Idle);
        assert_eq!(rc.step(t + Duration::from_secs(3), false, true, false), Step::BuildScreens);
        // a frame shows on every screen; a window lost later is replaced at once
        rc.presented();
        rc.screens_shown();
        assert_eq!(rc.step(t + Duration::from_secs(3), false, true, true), Step::Idle);
        assert_eq!(rc.step(t + Duration::from_secs(3), false, true, false), Step::BuildScreens);
    }

    #[test]
    fn screens_keep_being_looked_for() {
        let mut now = Instant::now();
        let mut rc = Recovery::default();
        let mut builds = 0;
        for _ in 0..600 {
            if rc.step(now, false, true, false) == Step::BuildScreens {
                builds += 1;
            }
            now += Duration::from_secs(1);
        }
        // backed off to every 10 s, never stopped
        assert!((55..=70).contains(&builds), "{builds}");
    }

    #[test]
    fn lost_device_remakes_the_renderer_before_any_screen() {
        let t = Instant::now();
        let mut rc = Recovery::default();
        assert_eq!(rc.step(t, true, true, false), Step::RemakeRenderer);
        assert_eq!(rc.step(t, true, true, false), Step::Wait);
        rc.remade(true);
        assert_eq!(rc.step(t, false, true, false), Step::BuildScreens);
    }

    #[test]
    fn the_first_renderer_is_made_before_any_screen_and_backs_off_like_a_lost_one() {
        let mut now = Instant::now();
        let mut rc = Recovery::starting();
        // nothing drawn, nothing owed
        assert!(!rc.restore_owed().get());
        // made at once, whether or not the wallpaper is on the desktop
        assert_eq!(rc.step(now, false, false, false), Step::RemakeRenderer);
        assert_eq!(rc.step(now, false, true, false), Step::Wait);
        // a GPU that never starts: the same attempts as a lost one, then one report
        let mut rc = Recovery::starting();
        assert_eq!(fail_remakes(&mut rc, &mut now), RENDERER_ATTEMPTS);
        assert_eq!(rc.trouble(true, false), Some(Trouble::GpuGaveUp));
        assert_eq!(rc.step(now + Duration::from_secs(3600), false, true, false), Step::Wait);
        // a display change, Explorer back or Show on Desktop toggled tries again
        rc.fresh_start();
        assert_eq!(rc.trouble(true, false), None);
        assert_eq!(rc.step(now, false, true, false), Step::RemakeRenderer);
        // it starts: the screens next
        rc.remade(true);
        assert_eq!(rc.step(now, false, true, false), Step::BuildScreens);
        // with Show on Desktop off, a renderer that starts owes no attempts
        let mut rc = Recovery::starting();
        assert_eq!(rc.step(now, false, false, false), Step::RemakeRenderer);
        rc.remade(false);
        assert_eq!(rc.step(now, false, false, false), Step::Idle);
        assert!(!rc.take_restore());
    }

    #[test]
    fn failing_remakes_give_up_once_until_a_fresh_start() {
        let mut now = Instant::now();
        let mut rc = Recovery::default();
        rc.gpu_failed();
        assert_eq!(fail_remakes(&mut rc, &mut now), RENDERER_ATTEMPTS);
        for _ in 0..100 {
            assert_eq!(rc.step(now, false, true, false), Step::Wait);
            now += Duration::from_secs(60);
        }
        rc.fresh_start();
        assert_eq!(rc.step(now, false, true, false), Step::RemakeRenderer);
    }

    #[test]
    fn a_last_attempt_that_works_is_not_reported_as_giving_up() {
        let mut now = Instant::now();
        let mut rc = Recovery::default();
        rc.gpu_failed();
        for i in 0..RENDERER_ATTEMPTS {
            loop {
                match rc.step(now, false, true, false) {
                    Step::RemakeRenderer => break,
                    Step::Wait => now += Duration::from_secs(1),
                    s => panic!("attempt {i}: unexpected {s:?}"),
                }
            }
        }
        // the tenth worked
        rc.remade(true);
        assert_eq!(rc.step(now, false, true, false), Step::BuildScreens);
        // but its frames fail too, with no frame shown: now it gives up, once
        rc.gpu_failed();
        assert_eq!(rc.step(now, false, true, false), Step::GiveUp);
        assert_eq!(rc.step(now, false, true, false), Step::Wait);
    }

    #[test]
    fn a_remake_with_no_screens_wanted_starts_the_count_over() {
        let mut now = Instant::now();
        let mut rc = Recovery::default();
        rc.gpu_failed();
        for _ in 0..RENDERER_ATTEMPTS - 1 {
            loop {
                match rc.step(now, false, false, false) {
                    Step::RemakeRenderer => break,
                    _ => now += Duration::from_secs(1),
                }
            }
        }
        rc.remade(false);
        assert_eq!(rc.step(now, false, false, false), Step::Idle);
        rc.gpu_failed();
        assert_eq!(rc.step(now, false, false, false), Step::RemakeRenderer);
    }

    #[test]
    fn the_desktop_is_restored_once_per_frame_drawn() {
        let t = Instant::now();
        let mut rc = Recovery::default();
        // nothing drawn yet: Explorer still shows its own picture
        assert!(!rc.take_restore());
        rc.presented();
        // a display change drops the screens without restoring, and making them again panics
        rc.fresh_start();
        assert_eq!(rc.step(t, false, true, false), Step::BuildScreens);
        rc.gpu_failed();
        assert_eq!(rc.step(t, false, true, false), Step::RemakeRenderer);
        // the screens were already gone, but the last frame is still behind the icons
        assert!(rc.take_restore());
        assert!(!rc.take_restore());
        assert_eq!(rc.step(t, false, true, false), Step::Wait);
        assert!(!rc.take_restore());
    }

    #[test]
    fn a_restore_is_owed_before_the_first_frame_is_presented() {
        let mut rc = Recovery::default();
        let owed = rc.restore_owed();
        rc.drawing();
        // a crash now, before the pass reports what it presented, still finds it owed
        assert!(owed.get());
        // and a pass that presented nothing (a frame failing) still restores, once
        rc.frame_pass(false, true);
        assert!(rc.take_restore());
        assert!(!rc.take_restore());
        // a pass that drew nothing and failed nothing owes nothing it didn't before
        rc.drawing();
        rc.frame_pass(false, false);
        assert!(!owed.get());
        // nor takes back a restore owed by an earlier frame
        rc.presented();
        rc.drawing();
        rc.frame_pass(false, false);
        assert!(owed.get());
    }

    #[test]
    fn the_shared_flag_settles_a_restore_once_wherever_it_is_taken() {
        let mut rc = Recovery::default();
        let owed = rc.restore_owed();
        assert!(!owed.get());
        rc.presented();
        assert!(owed.get());
        // the session's end takes it, so the loop's exit doesn't restore again
        assert!(owed.take());
        assert!(!rc.take_restore());
        // a frame failing past fixing after it presented still owes one, which the loop takes
        rc.frame_pass(true, true);
        assert!(owed.get());
        assert!(rc.take_restore());
        assert!(!owed.get() && !owed.take());
    }

    #[test]
    fn a_pipeline_that_keeps_failing_ends_on_the_desktop_picture() {
        let mut now = Instant::now();
        let mut rc = Recovery::default();
        rc.presented();
        // each renderer's scene pipeline fails, so its frames are never presented
        let mut remakes = 0;
        let mut restored = 0;
        rc.gpu_failed();
        loop {
            match rc.step(now, false, true, true) {
                Step::RemakeRenderer => {
                    remakes += 1;
                    restored += rc.take_restore() as u32;
                    rc.remade(true);
                    assert_eq!(rc.step(now, false, true, false), Step::BuildScreens);
                    // the screens' first frame finds the pipeline failed again
                    rc.gpu_failed();
                }
                Step::Wait => now += Duration::from_secs(1),
                Step::GiveUp => break,
                s => panic!("unexpected {s:?}"),
            }
        }
        assert_eq!(remakes, RENDERER_ATTEMPTS);
        // the frame shown before the failure is replaced by the desktop picture, once
        assert_eq!(restored, 1);
        assert_eq!(rc.step(now + Duration::from_secs(3600), false, true, true), Step::Wait);
    }

    #[test]
    fn one_display_presenting_while_another_fails_still_gives_up() {
        let mut now = Instant::now();
        let mut rc = Recovery::default();
        let mut remakes = 0;
        let mut restored = 0;
        // every pass the first display presents and the second finds GPU errors
        rc.frame_pass(true, true);
        loop {
            match rc.step(now, false, true, true) {
                Step::RemakeRenderer => {
                    remakes += 1;
                    restored += rc.take_restore() as u32;
                    rc.remade(true);
                    rc.frame_pass(true, true);
                }
                Step::Wait => now += Duration::from_secs(1),
                Step::GiveUp => break,
                s => panic!("unexpected {s:?}"),
            }
        }
        assert_eq!(remakes, RENDERER_ATTEMPTS);
        // each renderer's frame on the first display is replaced by the desktop picture
        assert_eq!(restored, RENDERER_ATTEMPTS);
        // a pass where every display presents is a working renderer again
        rc.remade(true);
        rc.frame_pass(true, false);
        assert_eq!(rc.step(now, false, true, true), Step::Idle);
        rc.frame_pass(false, true);
        assert_eq!(rc.step(now, false, true, true), Step::RemakeRenderer);
    }

    #[test]
    fn no_screens_are_made_while_a_gpu_failure_is_pending() {
        let t = Instant::now();
        let mut rc = Recovery::default();
        rc.gpu_failed();
        // a display change or Show on Desktop turned on meanwhile starts the counts over, but the
        // renderer comes first, so no window flashes up only to be dropped with it
        rc.fresh_start();
        assert_eq!(rc.step(t, false, true, false), Step::RemakeRenderer);
        for i in 1..5 {
            assert_eq!(rc.step(t + Duration::from_millis(100 * i), false, true, false), Step::Wait);
        }
        rc.remade(true);
        assert_eq!(rc.step(t, false, true, false), Step::BuildScreens);
    }

    #[test]
    fn a_display_that_keeps_failing_backs_off_while_the_others_draw() {
        let mut now = Instant::now();
        let mut rc = Recovery::default();
        let mut builds = 0;
        // ten minutes at 60 frames a second: one display draws every frame, the other's screen
        // is never made
        for _ in 0..36_000 {
            if rc.step(now, false, true, false) == Step::BuildScreens {
                builds += 1;
            }
            // every screen there is presents
            rc.frame_pass(true, false);
            rc.screens_shown();
            now += Duration::from_millis(16);
        }
        // backed off to every 10 s, as with no screens at all, not every frame
        assert!((50..=70).contains(&builds), "{builds}");
        // the user is told
        assert_eq!(rc.trouble(true, false), Some(Trouble::NoScreens));
        // it comes back: the note goes, and a window lost later is replaced at once
        assert_eq!(rc.trouble(true, true), None);
        assert_eq!(rc.step(now, false, true, true), Step::Idle);
        assert_eq!(rc.step(now, false, true, false), Step::BuildScreens);
    }

    #[test]
    fn a_screen_made_that_never_presents_backs_off_while_the_others_draw() {
        let mut now = Instant::now();
        let mut rc = Recovery::default();
        let mut builds = 0;
        let mut missing = true;
        let mut frames_on_new = 0;
        // ten minutes at 60 frames a second: the first display draws every frame; the second's
        // screen is made, never presents, and is dropped (`RebuildSurface`) a few frames later
        for _ in 0..36_000 {
            if rc.step(now, false, true, !missing) == Step::BuildScreens {
                builds += 1;
                missing = false;
                frames_on_new = 0;
            }
            rc.frame_pass(true, false);
            if missing {
                // the one screen there is presents
                rc.screens_shown();
            } else {
                // the new screen hasn't presented, so not every screen has
                frames_on_new += 1;
                if frames_on_new > 4 {
                    missing = true;
                }
            }
            now += Duration::from_millis(16);
        }
        // backed off to every 10 s, not made again as soon as it is dropped
        assert!((50..=70).contains(&builds), "{builds}");
        assert_eq!(rc.trouble(true, false), Some(Trouble::NoScreens));
    }

    #[test]
    fn screens_failing_are_reported_after_a_few_attempts() {
        let mut now = Instant::now();
        let mut rc = Recovery::default();
        let mut builds = 0;
        while builds < SCREENS_REPORTED {
            assert_eq!(rc.trouble(true, false), None);
            if rc.step(now, false, true, false) == Step::BuildScreens {
                builds += 1;
            }
            now += Duration::from_secs(1);
        }
        assert_eq!(rc.trouble(true, false), Some(Trouble::NoScreens));
        // not with Show on Desktop off, nor once every screen is up
        assert_eq!(rc.trouble(false, false), None);
        assert_eq!(rc.trouble(true, true), None);
        // a fresh start (a display change, Show on Desktop turned on) counts again
        rc.fresh_start();
        assert_eq!(rc.trouble(true, false), None);
    }

    #[test]
    fn giving_up_is_reported_until_a_frame_or_a_fresh_start() {
        let mut now = Instant::now();
        let mut rc = Recovery::default();
        rc.gpu_failed();
        fail_remakes(&mut rc, &mut now);
        assert_eq!(rc.trouble(true, true), Some(Trouble::GpuGaveUp));
        assert_eq!(rc.trouble(false, false), Some(Trouble::GpuGaveUp));
        rc.fresh_start();
        assert_eq!(rc.trouble(true, true), None);
        rc.gpu_failed();
        fail_remakes(&mut rc, &mut now);
        rc.remade(true);
        rc.presented();
        assert_eq!(rc.trouble(true, true), None);
    }

    #[test]
    fn working_screens_are_kept_and_only_missing_monitors_made() {
        // monitors 1, 2 and 3; screens on 1 (alive), 2 (window gone), 9 (monitor unplugged)
        let plan = plan_screens(&[1, 2, 3], &[(1, true), (2, false), (9, true)]);
        assert_eq!(plan, ScreenPlan { keep: vec![true, false, false], make: vec![2, 3] });
        // every screen fine: nothing to make
        let plan = plan_screens(&[1, 2], &[(2, true), (1, true)]);
        assert_eq!(plan, ScreenPlan { keep: vec![true, true], make: vec![] });
        // two screens on one monitor keep only the first; a monitor listed twice gets one screen
        let plan = plan_screens(&[1, 1, 2], &[(1, true), (1, true)]);
        assert_eq!(plan, ScreenPlan { keep: vec![true, false], make: vec![2] });
        // none yet
        let plan = plan_screens(&[1, 2], &[]);
        assert_eq!(plan, ScreenPlan { keep: vec![], make: vec![1, 2] });
    }

    #[test]
    fn a_rebuild_waits_for_the_last_display_message_to_settle() {
        let t0 = Instant::now();
        let mut s = DisplaySettle::default();
        assert!(!s.pending());
        assert!(!s.take_due(t0));
        assert_eq!(s.wait(t0), None);
        s.changed(t0);
        assert!(s.pending());
        assert!(!s.take_due(t0 + Duration::from_millis(300)));
        // another message pushes it back
        s.changed(t0 + Duration::from_millis(300));
        assert!(!s.take_due(t0 + DISPLAY_SETTLE));
        assert_eq!(s.wait(t0 + DISPLAY_SETTLE), Some(Duration::from_millis(300)));
        assert!(s.take_due(t0 + Duration::from_millis(800)));
        // once
        assert!(!s.take_due(t0 + Duration::from_secs(5)));
        assert!(!s.pending());
    }

    #[test]
    fn placement_finds_changed_displays_and_moved_windows() {
        // same monitors, in another order, each window on its monitor
        assert_eq!(check_placement(&[1, 2], &[2, 1], &[(2, Some(2)), (1, Some(1))]), Placement::Fine);
        // a window that can't be read is left to the screens' own check
        assert_eq!(check_placement(&[1, 2], &[1, 2], &[(1, None), (2, Some(2))]), Placement::Fine);
        // a monitor plugged in, removed or replaced while the message was dropped
        assert_eq!(check_placement(&[1, 2, 3], &[1, 2], &[(1, Some(1)), (2, Some(2))]), Placement::DisplaysChanged);
        assert_eq!(check_placement(&[1], &[1, 2], &[(1, Some(1)), (2, Some(2))]), Placement::DisplaysChanged);
        assert_eq!(check_placement(&[1, 3], &[1, 2], &[(1, Some(1))]), Placement::DisplaysChanged);
        // a window left where the desktop window was before Explorer moved it
        assert_eq!(check_placement(&[1, 2], &[1, 2], &[(1, Some(1)), (2, Some(7))]),
                   Placement::Misplaced(vec![false, true]));
        // a monitor whose screen couldn't be made isn't a placement problem
        assert_eq!(check_placement(&[1, 2], &[1, 2], &[(1, Some(1))]), Placement::Fine);
    }

    #[test]
    fn a_mismatch_that_persists_is_fixed_with_backoff() {
        let t0 = Instant::now();
        let mut f = PlacementFixes::default();
        let off = || Placement::Misplaced(vec![true]);
        assert_eq!(f.found(t0, off()), Some(off()));
        // the checks five times a second don't remake it again until the wait is over
        for ms in (200..1000).step_by(200) {
            assert_eq!(f.found(t0 + Duration::from_millis(ms), off()), None);
        }
        assert_eq!(f.found(t0 + Duration::from_secs(1), off()), Some(off()));
        assert_eq!(f.found(t0 + Duration::from_millis(2500), off()), None);
        assert_eq!(f.found(t0 + Duration::from_secs(3), Placement::DisplaysChanged), Some(Placement::DisplaysChanged));
        assert!(!f.take_gave_up());
        // two more, then it stops trying, and says so once
        assert!(f.found(t0 + Duration::from_secs(7), off()).is_some());
        assert!(f.found(t0 + Duration::from_secs(15), off()).is_some());
        assert!(f.take_gave_up());
        assert!(!f.take_gave_up());
        assert_eq!(f.found(t0 + Duration::from_secs(3600), off()), None);
        // a check that finds everything in place starts it over
        let now = t0 + Duration::from_secs(3600);
        assert_eq!(f.found(now, Placement::Fine), None);
        assert_eq!(f.found(now, off()), Some(off()));
        // and so does a settled display change
        for s in 1..PLACEMENT_ATTEMPTS as u64 {
            assert!(f.found(now + Duration::from_secs(60 * s), off()).is_some());
        }
        assert!(f.take_gave_up());
        f.reset();
        assert!(!f.take_gave_up());
        assert_eq!(f.found(now + Duration::from_secs(600), off()), Some(off()));
    }

    #[test]
    fn a_still_failing_on_a_working_gpu_leaves_the_renderer_alone_and_stops() {
        let mut s = StillRetries::default();
        // a lost device is the renderer's to fix, however often
        for _ in 0..10 {
            assert_eq!(s.failed(true), StillRetry::NewRenderer);
        }
        for _ in 1..STILL_ATTEMPTS {
            assert_eq!(s.failed(false), StillRetry::Later);
        }
        assert_eq!(s.failed(false), StillRetry::GiveUp);
        // a new look tries again, with the full count
        s.reset();
        assert_eq!(s.failed(false), StillRetry::Later);
        s.reset();
        for _ in 1..STILL_ATTEMPTS {
            assert_eq!(s.failed(false), StillRetry::Later);
        }
        assert_eq!(s.failed(false), StillRetry::GiveUp);
    }

    #[test]
    fn every_reason_is_a_loss() {
        let h = GpuHealth::default();
        assert!(!h.is_lost());
        h.device_lost(wgpu::DeviceLostReason::Unknown, "driver reset");
        assert!(h.is_lost());
        let h = GpuHealth::default();
        h.device_lost(wgpu::DeviceLostReason::Destroyed, "DEEPFIELD_TEST_GPU_LOSS");
        assert!(h.is_lost());
    }

    #[test]
    fn errors_are_counted_and_the_first_kept() {
        let h = GpuHealth::default();
        assert_eq!(h.first_error(), None);
        for i in 0..20 {
            h.error(format!("error {i}"));
        }
        assert_eq!(h.error_count(), 20);
        assert_eq!(h.first_error().as_deref(), Some("error 0"));
    }
}
