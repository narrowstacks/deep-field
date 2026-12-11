//! The wallpaper host's recovery decisions, without the windows: when to make the renderer or
//! the screens again, what waits for the displays to settle, when windows that no longer match
//! the displays are placed again, and whether a frame is still behind the desktop icons. `step`
//! owns the order those take precedence in, so the host's loop (`crates/windows/src/screens.rs`) only
//! acts on its answers. The renderer's own backoff is `deepfield_render::recovery`'s.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use deepfield_render::recovery::{renderer_backoff, Backoff};

/// What the loop knows this pass, for `Recovery::step`.
#[derive(Clone, Copy, Debug)]
pub struct Inputs {
    pub now: Instant,
    /// The renderer's device is lost.
    pub lost: bool,
    /// Show on Desktop is on.
    pub on_desktop: bool,
    /// A bug in the look's frames stopped the wallpaper (`frame_loop::FramePanics`).
    pub bug_stopped: bool,
    /// There are screens for every monitor and all their windows exist.
    pub screens_ok: bool,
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
/// backoff on both, and when the displays have settled or the windows need placing again. The
/// renderer's attempts back off from a second to a minute and stop after `RENDERER_ATTEMPTS`
/// without a frame shown, so a failure that never clears doesn't recompile every shader forever;
/// the screens' (finding the desktop window while Explorer starts) back off to 10 seconds and
/// never stop, since looking is cheap.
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
    /// a display change waiting for the displays to settle
    settle: DisplaySettle,
    /// the backoff on fixing what the periodic placement check finds
    placement: PlacementFixes,
    /// Whether the last `step` wanted the screens: Show on Desktop on, and no bug stopped the look.
    wanted: bool,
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
            settle: DisplaySettle::default(),
            placement: PlacementFixes::default(),
            wanted: false,
        }
    }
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
struct DisplaySettle {
    due: Option<Instant>,
}

impl DisplaySettle {
    /// The displays changed, or Explorer restarted.
    fn changed(&mut self, now: Instant) {
        self.due = Some(now + DISPLAY_SETTLE);
    }

    /// A change is waiting to settle.
    fn pending(&self) -> bool {
        self.due.is_some()
    }

    /// Whether to make the screens again now: true once, when the last change has settled.
    fn take_due(&mut self, now: Instant) -> bool {
        let due = self.due.is_some_and(|t| now >= t);
        if due {
            self.due = None;
        }
        due
    }

    /// How long the loop may sleep before the rebuild is due, if one is waiting.
    fn wait(&self, now: Instant) -> Option<Duration> {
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
struct PlacementFixes {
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
    fn found(&mut self, now: Instant, placement: Placement) -> Option<Placement> {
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
    fn take_gave_up(&mut self) -> bool {
        let report = self.backoff.gave_up() && !self.gave_up_reported;
        self.gave_up_reported |= report;
        report
    }

    /// The displays changed and the screens were all made again: a fresh start.
    fn reset(&mut self) {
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

    /// What the loop does this pass, deciding in this order: a display change still settling waits
    /// (the screens are all made again once it has, `settled`); then a GPU down comes first, so no
    /// window is made only to be dropped with its renderer; then the screens, wanted while Show on
    /// Desktop is on and no bug has stopped the look, are made where missing.
    pub fn step(&mut self, i: Inputs) -> Step {
        self.wanted = i.on_desktop && !i.bug_stopped;
        if self.settle.pending() {
            return Step::Idle;
        }
        self.gpu_then_screens(i.now, i.lost, self.wanted, i.screens_ok)
    }

    /// Whether the last `step` wanted the screens, for `trouble`.
    pub fn wanted(&self) -> bool {
        self.wanted
    }

    /// `lost`: the renderer's device is lost. `want_screens`: the wallpaper should show.
    /// `screens_ok`: there are screens and all their windows exist.
    fn gpu_then_screens(&mut self, now: Instant, lost: bool, want_screens: bool, screens_ok: bool) -> Step {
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

    /// The run's first renderer was made. The attempts it took to start (a GPU not ready at
    /// sign-in) are behind it, so a renderer that then fails before its first frame gets the full
    /// count, as a new one after a failure would have had a frame shown in between.
    pub fn first_made(&mut self, want_screens: bool) {
        self.renderer.reset();
        self.remade(want_screens);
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

    /// The displays changed or Explorer restarted: the screens are made again once the displays
    /// have settled, and no step acts meanwhile.
    pub fn displays_changed(&mut self, now: Instant) {
        self.settle.changed(now);
    }

    /// True once, when the last display change has settled: the host drops its screens, to be
    /// made again by the next step, and every count starts over.
    pub fn settled(&mut self, now: Instant) -> bool {
        if !self.settle.take_due(now) {
            return false;
        }
        self.fresh_start();
        self.placement.reset();
        true
    }

    /// How long the loop may sleep before a display change settles, if one is waiting.
    pub fn settle_wait(&self, now: Instant) -> Option<Duration> {
        self.settle.wait(now)
    }

    /// The periodic look at the windows (`check`, which `check_placement` answers), and which of
    /// them to make again now: one per screen, in order. Not looked at while a display change
    /// settles or Show on Desktop is off. Monitors that aren't the ones the screens were made for
    /// are a display change whose message was missed, which settles like any other. A mismatch
    /// that persists is fixed with backoff, then left (`PlacementFixes`).
    pub fn placement(&mut self, now: Instant, on_desktop: bool, check: impl FnOnce() -> Placement) -> Option<Vec<bool>> {
        if !on_desktop || self.settle.pending() {
            return None;
        }
        let fix = match self.placement.found(now, check()) {
            None | Some(Placement::Fine) => None,
            Some(Placement::DisplaysChanged) => {
                log_info!("the displays are not the ones the wallpaper windows were made for");
                self.settle.changed(now);
                None
            }
            Some(Placement::Misplaced(off)) => Some(off),
        };
        if self.placement.take_gave_up() {
            log_warn!("the wallpaper windows still don't match the displays after {PLACEMENT_ATTEMPTS} attempts; leaving \
                       them until the displays change");
        }
        fix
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

#[cfg(test)]
mod tests {
    use super::*;
    use deepfield_render::recovery::RENDERER_ATTEMPTS;

    /// The step with no display change settling and no bug stopped, as most tests take it.
    fn step(rc: &mut Recovery, now: Instant, lost: bool, want: bool, screens_ok: bool) -> Step {
        rc.step(Inputs { now, lost, on_desktop: want, bug_stopped: false, screens_ok })
    }

    /// Steps until a remake is due again, failing each attempt; returns how many remakes ran.
    fn fail_remakes(rc: &mut Recovery, now: &mut Instant) -> u32 {
        let mut n = 0;
        for _ in 0..10_000 {
            match step(rc, *now, false, true, false) {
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
        assert_eq!(step(&mut rc, t, false, false, false), Step::Idle);
        assert_eq!(step(&mut rc, t, false, true, true), Step::Idle);
        assert_eq!(step(&mut rc, t, false, true, false), Step::BuildScreens);
        // the desktop window isn't back yet: wait a second, then two, ...
        assert_eq!(step(&mut rc, t, false, true, false), Step::Idle);
        assert_eq!(step(&mut rc, t + Duration::from_secs(1), false, true, false), Step::BuildScreens);
        assert_eq!(step(&mut rc, t + Duration::from_secs(2), false, true, false), Step::Idle);
        assert_eq!(step(&mut rc, t + Duration::from_secs(3), false, true, false), Step::BuildScreens);
        // a frame shows on every screen; a window lost later is replaced at once
        rc.presented();
        rc.screens_shown();
        assert_eq!(step(&mut rc, t + Duration::from_secs(3), false, true, true), Step::Idle);
        assert_eq!(step(&mut rc, t + Duration::from_secs(3), false, true, false), Step::BuildScreens);
    }

    #[test]
    fn screens_keep_being_looked_for() {
        let mut now = Instant::now();
        let mut rc = Recovery::default();
        let mut builds = 0;
        for _ in 0..600 {
            if step(&mut rc, now, false, true, false) == Step::BuildScreens {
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
        assert_eq!(step(&mut rc, t, true, true, false), Step::RemakeRenderer);
        assert_eq!(step(&mut rc, t, true, true, false), Step::Wait);
        rc.remade(true);
        assert_eq!(step(&mut rc, t, false, true, false), Step::BuildScreens);
    }

    #[test]
    fn the_first_renderer_is_made_before_any_screen_and_backs_off_like_a_lost_one() {
        let mut now = Instant::now();
        let mut rc = Recovery::starting();
        // nothing drawn, nothing owed
        assert!(!rc.restore_owed().get());
        // made at once, whether or not the wallpaper is on the desktop
        assert_eq!(step(&mut rc, now, false, false, false), Step::RemakeRenderer);
        assert_eq!(step(&mut rc, now, false, true, false), Step::Wait);
        // a GPU that never starts: the same attempts as a lost one, then one report
        let mut rc = Recovery::starting();
        assert_eq!(fail_remakes(&mut rc, &mut now), RENDERER_ATTEMPTS);
        assert_eq!(rc.trouble(true, false), Some(Trouble::GpuGaveUp));
        assert_eq!(step(&mut rc, now + Duration::from_secs(3600), false, true, false), Step::Wait);
        // a display change, Explorer back or Show on Desktop toggled tries again
        rc.fresh_start();
        assert_eq!(rc.trouble(true, false), None);
        assert_eq!(step(&mut rc, now, false, true, false), Step::RemakeRenderer);
        // it starts: the screens next
        rc.remade(true);
        assert_eq!(step(&mut rc, now, false, true, false), Step::BuildScreens);
        // with Show on Desktop off, a renderer that starts owes no attempts
        let mut rc = Recovery::starting();
        assert_eq!(step(&mut rc, now, false, false, false), Step::RemakeRenderer);
        rc.remade(false);
        assert_eq!(step(&mut rc, now, false, false, false), Step::Idle);
        assert!(!rc.take_restore());
    }

    #[test]
    fn failing_remakes_give_up_once_until_a_fresh_start() {
        let mut now = Instant::now();
        let mut rc = Recovery::default();
        rc.gpu_failed();
        assert_eq!(fail_remakes(&mut rc, &mut now), RENDERER_ATTEMPTS);
        for _ in 0..100 {
            assert_eq!(step(&mut rc, now, false, true, false), Step::Wait);
            now += Duration::from_secs(60);
        }
        rc.fresh_start();
        assert_eq!(step(&mut rc, now, false, true, false), Step::RemakeRenderer);
    }

    #[test]
    fn a_last_attempt_that_works_is_not_reported_as_giving_up() {
        let mut now = Instant::now();
        let mut rc = Recovery::default();
        rc.gpu_failed();
        for i in 0..RENDERER_ATTEMPTS {
            loop {
                match step(&mut rc, now, false, true, false) {
                    Step::RemakeRenderer => break,
                    Step::Wait => now += Duration::from_secs(1),
                    s => panic!("attempt {i}: unexpected {s:?}"),
                }
            }
        }
        // the tenth worked
        rc.remade(true);
        assert_eq!(step(&mut rc, now, false, true, false), Step::BuildScreens);
        // but its frames fail too, with no frame shown: now it gives up, once
        rc.gpu_failed();
        assert_eq!(step(&mut rc, now, false, true, false), Step::GiveUp);
        assert_eq!(step(&mut rc, now, false, true, false), Step::Wait);
    }

    #[test]
    fn a_remake_with_no_screens_wanted_starts_the_count_over() {
        let mut now = Instant::now();
        let mut rc = Recovery::default();
        rc.gpu_failed();
        for _ in 0..RENDERER_ATTEMPTS - 1 {
            loop {
                match step(&mut rc, now, false, false, false) {
                    Step::RemakeRenderer => break,
                    _ => now += Duration::from_secs(1),
                }
            }
        }
        rc.remade(false);
        assert_eq!(step(&mut rc, now, false, false, false), Step::Idle);
        rc.gpu_failed();
        assert_eq!(step(&mut rc, now, false, false, false), Step::RemakeRenderer);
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
        assert_eq!(step(&mut rc, t, false, true, false), Step::BuildScreens);
        rc.gpu_failed();
        assert_eq!(step(&mut rc, t, false, true, false), Step::RemakeRenderer);
        // the screens were already gone, but the last frame is still behind the icons
        assert!(rc.take_restore());
        assert!(!rc.take_restore());
        assert_eq!(step(&mut rc, t, false, true, false), Step::Wait);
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
            match step(&mut rc, now, false, true, true) {
                Step::RemakeRenderer => {
                    remakes += 1;
                    restored += rc.take_restore() as u32;
                    rc.remade(true);
                    assert_eq!(step(&mut rc, now, false, true, false), Step::BuildScreens);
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
        assert_eq!(step(&mut rc, now + Duration::from_secs(3600), false, true, true), Step::Wait);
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
            match step(&mut rc, now, false, true, true) {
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
        assert_eq!(step(&mut rc, now, false, true, true), Step::Idle);
        rc.frame_pass(false, true);
        assert_eq!(step(&mut rc, now, false, true, true), Step::RemakeRenderer);
    }

    #[test]
    fn no_screens_are_made_while_a_gpu_failure_is_pending() {
        let t = Instant::now();
        let mut rc = Recovery::default();
        rc.gpu_failed();
        // a display change or Show on Desktop turned on meanwhile starts the counts over, but the
        // renderer comes first, so no window flashes up only to be dropped with it
        rc.fresh_start();
        assert_eq!(step(&mut rc, t, false, true, false), Step::RemakeRenderer);
        for i in 1..5 {
            assert_eq!(step(&mut rc, t + Duration::from_millis(100 * i), false, true, false), Step::Wait);
        }
        rc.remade(true);
        assert_eq!(step(&mut rc, t, false, true, false), Step::BuildScreens);
    }

    #[test]
    fn a_display_that_keeps_failing_backs_off_while_the_others_draw() {
        let mut now = Instant::now();
        let mut rc = Recovery::default();
        let mut builds = 0;
        // ten minutes at 60 frames a second: one display draws every frame, the other's screen
        // is never made
        for _ in 0..36_000 {
            if step(&mut rc, now, false, true, false) == Step::BuildScreens {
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
        assert_eq!(step(&mut rc, now, false, true, true), Step::Idle);
        assert_eq!(step(&mut rc, now, false, true, false), Step::BuildScreens);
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
            if step(&mut rc, now, false, true, !missing) == Step::BuildScreens {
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
            if step(&mut rc, now, false, true, false) == Step::BuildScreens {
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
    fn a_first_renderer_that_took_attempts_to_start_gets_the_full_count() {
        let mut now = Instant::now();
        let mut rc = Recovery::starting();
        // the GPU starts on the last attempt
        for _ in 0..RENDERER_ATTEMPTS {
            loop {
                match step(&mut rc, now, false, true, false) {
                    Step::RemakeRenderer => break,
                    Step::Wait => now += Duration::from_secs(1),
                    s => panic!("unexpected {s:?}"),
                }
            }
        }
        rc.first_made(true);
        assert_eq!(step(&mut rc, now, false, true, false), Step::BuildScreens);
        // its frames fail before one shows: every attempt again before giving up
        rc.gpu_failed();
        assert_eq!(fail_remakes(&mut rc, &mut now), RENDERER_ATTEMPTS);
    }

    #[test]
    fn a_display_change_settling_holds_every_step_then_starts_over() {
        let t = Instant::now();
        let mut rc = Recovery::default();
        rc.gpu_failed();
        rc.displays_changed(t);
        // not even the GPU: the displays settle first
        assert_eq!(step(&mut rc, t, true, true, false), Step::Idle);
        assert!(!rc.settled(t + Duration::from_millis(100)));
        assert_eq!(rc.settle_wait(t + Duration::from_millis(100)), Some(DISPLAY_SETTLE - Duration::from_millis(100)));
        assert_eq!(step(&mut rc, t + Duration::from_millis(100), false, true, false), Step::Idle);
        assert!(rc.settled(t + DISPLAY_SETTLE));
        assert_eq!(rc.settle_wait(t + DISPLAY_SETTLE), None);
        // then the GPU before the screens, and the screens after
        assert_eq!(step(&mut rc, t + DISPLAY_SETTLE, false, true, false), Step::RemakeRenderer);
        rc.remade(true);
        assert_eq!(step(&mut rc, t + DISPLAY_SETTLE, false, true, false), Step::BuildScreens);
    }

    #[test]
    fn a_settled_display_change_is_a_fresh_start_after_giving_up() {
        let mut now = Instant::now();
        let mut rc = Recovery::starting();
        fail_remakes(&mut rc, &mut now);
        assert_eq!(rc.trouble(true, false), Some(Trouble::GpuGaveUp));
        rc.displays_changed(now);
        assert!(rc.settled(now + DISPLAY_SETTLE));
        assert_eq!(rc.trouble(true, false), None);
        assert_eq!(step(&mut rc, now + DISPLAY_SETTLE, false, true, false), Step::RemakeRenderer);
    }

    #[test]
    fn a_look_a_bug_stopped_wants_no_screens() {
        let t = Instant::now();
        let mut rc = Recovery::default();
        let stopped = Inputs { now: t, lost: false, on_desktop: true, bug_stopped: true, screens_ok: false };
        for _ in 0..10 {
            assert_eq!(rc.step(stopped), Step::Idle);
        }
        assert!(!rc.wanted());
        assert_eq!(rc.trouble(rc.wanted(), false), None);
        // the GPU still comes first: a lost device is made again whatever the look
        assert_eq!(rc.step(Inputs { lost: true, ..stopped }), Step::RemakeRenderer);
        rc.remade(false);
        // and once the look changes, the screens are made
        assert_eq!(rc.step(Inputs { bug_stopped: false, ..stopped }), Step::BuildScreens);
        assert!(rc.wanted());
        // Show on Desktop off wants none either
        assert_eq!(rc.step(Inputs { now: t + Duration::from_secs(60), on_desktop: false, bug_stopped: false, ..stopped }),
                   Step::Idle);
        assert!(!rc.wanted());
    }

    #[test]
    fn the_placement_is_looked_at_only_on_the_desktop_and_not_while_the_displays_settle() {
        let t = Instant::now();
        let mut rc = Recovery::default();
        let unasked = || -> Placement { panic!("looked at") };
        assert_eq!(rc.placement(t, false, unasked), None);
        // a misplaced window is made again
        assert_eq!(rc.placement(t, true, || Placement::Misplaced(vec![false, true])), Some(vec![false, true]));
        // monitors that aren't the ones built for settle like a display change, and hold the steps
        let later = t + Duration::from_secs(5);
        assert_eq!(rc.placement(later, true, || Placement::DisplaysChanged), None);
        assert_eq!(rc.placement(later, true, unasked), None);
        assert_eq!(step(&mut rc, later, false, true, false), Step::Idle);
        // settled: the screens are made again, and the placement's attempts start over
        assert!(rc.settled(later + DISPLAY_SETTLE));
        assert_eq!(step(&mut rc, later + DISPLAY_SETTLE, false, true, false), Step::BuildScreens);
        assert_eq!(rc.placement(later + DISPLAY_SETTLE, true, || Placement::Misplaced(vec![true])), Some(vec![true]));
    }

    #[test]
    fn placement_fixes_that_persist_back_off_and_stop() {
        let mut now = Instant::now();
        let mut rc = Recovery::default();
        let mut fixes = 0;
        for _ in 0..600 {
            if rc.placement(now, true, || Placement::Misplaced(vec![true])).is_some() {
                fixes += 1;
            }
            now += Duration::from_millis(200);
        }
        assert_eq!(fixes, PLACEMENT_ATTEMPTS);
        // everything in place starts it over
        assert_eq!(rc.placement(now, true, || Placement::Fine), None);
        assert!(rc.placement(now, true, || Placement::Misplaced(vec![true])).is_some());
    }
}
