//! Keeping the wallpaper's long-lived worker threads (the lock screen still's, the command line
//! pipe's) going after a panic. A panic used to end the thread, and the feature with it, with one
//! log line; now the work is run again after a wait that doubles each time, and a worker that keeps
//! panicking stops and says so on the tray (`bug_note`), since running it again won't fix a bug.

use std::any::Any;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use deepfield_render::recovery::Backoff;

/// Panics close together (none `QUIET_SPELL` apart) before a worker stops.
pub const PANICS: u32 = 5;

/// A worker that ran this long without a panic starts its count over: a rare panic isn't a crash
/// loop, and shouldn't add up to stopping the feature over days.
pub const QUIET_SPELL: Duration = Duration::from_secs(10 * 60);

/// A panic's message, as `panic!` or `.expect` gave it.
pub fn panic_text(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(no message)".into())
}

/// What a worker does after a panic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterPanic {
    /// Wait this long, then run again.
    Restart(Duration),
    /// It panicked `PANICS` times close together: stop.
    GiveUp,
}

/// The restart policy: a second's wait, doubling to a minute, and `PANICS` close together stop it.
#[derive(Debug)]
pub struct Restarts {
    backoff: Backoff,
    last: Option<Instant>,
}

impl Restarts {
    fn starting_at(first: Duration) -> Restarts {
        Restarts { backoff: Backoff::new(first, Duration::from_secs(60), PANICS), last: None }
    }

    pub fn new() -> Restarts {
        Restarts::starting_at(Duration::from_secs(1))
    }

    /// The worker panicked at `now`.
    pub fn panicked(&mut self, now: Instant) -> AfterPanic {
        if self.last.is_some_and(|t| now.saturating_duration_since(t) >= QUIET_SPELL) {
            self.backoff.reset();
        }
        self.last = Some(now);
        self.backoff.failed(now);
        if self.backoff.gave_up() { AfterPanic::GiveUp } else { AfterPanic::Restart(self.backoff.delay()) }
    }
}

impl Default for Restarts {
    fn default() -> Restarts {
        Restarts::new()
    }
}

/// How a supervised run ended in a panic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panicked {
    /// Logged and waited out: run the work again.
    Again,
    /// Too many: the worker stops, and the tray says so (`stopped`).
    Stop,
}

/// The features whose worker stopped after too many panics, for the tray's note.
static STOPPED: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

/// The features stopped after panics (`Supervisor::run` returned `Stop`), in the order they stopped.
pub fn stopped() -> Vec<&'static str> {
    STOPPED.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Runs one worker's work, catching a panic and applying `Restarts` to it.
pub struct Supervisor {
    /// What the worker does, in words for the log and the tray ("the lock screen still").
    feature: &'static str,
    restarts: Restarts,
}

impl Supervisor {
    pub fn new(feature: &'static str) -> Supervisor {
        Supervisor { feature, restarts: Restarts::new() }
    }

    /// Runs `f`. After a panic it logs it, waits the restart's time on this thread and returns
    /// `Again`, or, once the worker has panicked too often, records it as stopped and returns
    /// `Stop`. The worker's state stays as the panic left it; the caller decides what to keep.
    pub fn run<T>(&mut self, f: impl FnOnce() -> T) -> Result<T, Panicked> {
        let payload = match catch_unwind(AssertUnwindSafe(f)) {
            Ok(v) => return Ok(v),
            Err(p) => p,
        };
        // the panic hook has logged where it happened
        let why = panic_text(payload.as_ref());
        match self.restarts.panicked(Instant::now()) {
            AfterPanic::Restart(wait) => {
                log_error!("{} stopped after a bug ({why}); starting it again in {wait:?}", self.feature);
                std::thread::sleep(wait);
                Err(Panicked::Again)
            }
            AfterPanic::GiveUp => {
                log_error!("{} stopped after a bug ({why}), the {PANICS}th in a row; it stays off until Deep Field \
                            starts again", self.feature);
                STOPPED.lock().unwrap_or_else(|e| e.into_inner()).push(self.feature);
                Err(Panicked::Stop)
            }
        }
    }
}

/// The tray's note about bugs, or None without any: the scene stopped after its frames panicked
/// (`frame_loop::FramePanics`), workers stopped (`stopped`), and the last run ending without
/// quitting (a hard crash, `unclean_exit`). The most pressing first, as the tooltip is short.
pub fn bug_note(scene_stopped: bool, stopped: &[&str], last_run_crashed: bool) -> Option<String> {
    let mut parts = Vec::new();
    if scene_stopped {
        parts.push("A bug stopped this scene; pick another".to_string());
    }
    if !stopped.is_empty() {
        parts.push(format!("A bug stopped {}", stopped.join(" and ")));
    }
    if last_run_crashed {
        parts.push("Deep Field didn't quit normally last time".to_string());
    }
    (!parts.is_empty()).then(|| format!("{} (Troubleshooting: Show Logs)", parts.join("; ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restarts_back_off_then_give_up() {
        let mut r = Restarts::new();
        let t = Instant::now();
        let s = Duration::from_secs;
        assert_eq!(r.panicked(t), AfterPanic::Restart(s(1)));
        assert_eq!(r.panicked(t + s(1)), AfterPanic::Restart(s(2)));
        assert_eq!(r.panicked(t + s(3)), AfterPanic::Restart(s(4)));
        assert_eq!(r.panicked(t + s(7)), AfterPanic::Restart(s(8)));
        assert_eq!(r.panicked(t + s(15)), AfterPanic::GiveUp);
    }

    #[test]
    fn a_quiet_spell_starts_the_count_over() {
        let mut r = Restarts::new();
        let t = Instant::now();
        for i in 0..PANICS - 1 {
            assert!(matches!(r.panicked(t + Duration::from_secs(i as u64)), AfterPanic::Restart(_)));
        }
        // a rare panic, long after the last, waits a second again rather than stopping the worker
        let later = t + QUIET_SPELL + Duration::from_secs(PANICS as u64);
        assert_eq!(r.panicked(later), AfterPanic::Restart(Duration::from_secs(1)));
    }

    #[test]
    fn a_supervisor_runs_again_then_stops_and_records_it() {
        let mut s = Supervisor { feature: "the test worker", restarts: Restarts::starting_at(Duration::ZERO) };
        assert_eq!(s.run(|| 7), Ok(7));
        for _ in 0..PANICS - 1 {
            assert_eq!(s.run(|| -> u32 { panic!("a bug") }), Err(Panicked::Again));
        }
        assert!(!stopped().contains(&"the test worker"));
        assert_eq!(s.run(|| -> u32 { panic!("a bug") }), Err(Panicked::Stop));
        assert!(stopped().contains(&"the test worker"));
    }

    #[test]
    fn the_bug_note_puts_the_scene_first_and_fits() {
        assert_eq!(bug_note(false, &[], false), None);
        assert_eq!(bug_note(false, &[], true).as_deref(),
                   Some("Deep Field didn't quit normally last time (Troubleshooting: Show Logs)"));
        let all = bug_note(true, &[LOCK_SCREEN, PIPE], true).unwrap();
        assert!(all.starts_with("A bug stopped this scene; pick another; A bug stopped the lock screen still and"), "{all}");
        // each alone leaves room in the tooltip after "Deep Field: "
        for note in [bug_note(true, &[], false), bug_note(false, &[LOCK_SCREEN], false), bug_note(false, &[PIPE], false),
                     bug_note(false, &[], true)] {
            let note = note.unwrap();
            assert!(note.len() + "Deep Field: ".len() <= crate::tray_menu::TOOLTIP_MAX, "{note}");
        }
    }

    use crate::lock_screen::FEATURE as LOCK_SCREEN;
    /// The Windows pipe's (`windows/src/control.rs`).
    const PIPE: &str = "the connection to commands and Customize";
}
