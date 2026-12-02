//! The words for things going wrong behind the Customize window: a render thread that died, an
//! export that can't run, a save that failed. Plain functions of strings and durations, so they
//! are tested without the window.

use std::any::Any;
use std::time::Duration;

/// What a panic carried: the text of `panic!("...")` or `panic!("{x}")`, else a stand-in.
pub fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "no message".to_string()
    }
}

/// The preview's own line when its renderer stopped: the reason, and whether it will try again.
pub fn failure_text(reason: &str, gave_up: bool) -> String {
    if gave_up {
        format!("{reason}. Closing and opening Customize again will try once more.")
    } else {
        format!("{reason}. Starting it again.")
    }
}

/// An export's error while there is no renderer.
pub fn export_unavailable(reason: &str) -> String {
    format!("the renderer isn't running ({reason}), so nothing was written")
}

/// The line for a settings save that failed and will be tried again.
pub fn save_failure_text(error: &str, retry_in: Duration) -> String {
    format!("Couldn't save the settings: {error}. Trying again in {}.", seconds(retry_in))
}

/// The message box for edits that still couldn't be saved as the window closes, after its last
/// tries: no "trying again", since either the window is going away or it stays open to keep
/// trying on its own.
pub fn close_failure_text(path: &str, error: &str, stays_open: bool) -> String {
    let then = if stays_open {
        "The window stays open and keeps trying."
    } else {
        "They were lost when the window closed."
    };
    format!("Your latest changes couldn't be saved to {path}: {error}.\n\n{then}")
}

/// The message box for a panic that ended the window, with where its log is.
pub fn crash_text(what: &str, log: Option<&str>) -> String {
    let at = log.map_or_else(String::new, |p| format!("\n\nThe log, for a bug report, is {p}"));
    format!("Customize stopped after an internal error.\n\n{what}{at}")
}

/// Whole seconds, at least one: "1 second", "30 seconds".
fn seconds(d: Duration) -> String {
    let n = d.as_secs_f64().ceil().max(1.0) as u64;
    if n == 1 { "1 second".to_string() } else { format!("{n} seconds") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panic_text_comes_from_either_payload_type() {
        let a = std::panic::catch_unwind(|| panic!("literal")).unwrap_err();
        assert_eq!(panic_message(a.as_ref()), "literal");
        let n = 3;
        let b = std::panic::catch_unwind(|| panic!("formatted {n}")).unwrap_err();
        assert_eq!(panic_message(b.as_ref()), "formatted 3");
        let c = std::panic::catch_unwind(|| std::panic::panic_any(7u8)).unwrap_err();
        assert_eq!(panic_message(c.as_ref()), "no message");
    }

    #[test]
    fn a_failed_renderer_says_whether_it_will_try_again() {
        assert!(failure_text("no adapter", false).ends_with("Starting it again."));
        assert!(failure_text("no adapter", true).contains("Closing and opening Customize"));
        assert!(export_unavailable("no adapter").contains("no adapter"));
    }

    #[test]
    fn a_failed_save_shows_the_real_error_and_never_says_saved() {
        let t = save_failure_text("Access is denied. (os error 5)", Duration::from_millis(1));
        assert_eq!(t, "Couldn't save the settings: Access is denied. (os error 5). Trying again in 1 second.");
        assert!(!t.contains("Saved"));
        assert!(save_failure_text("x", Duration::from_secs(30)).ends_with("in 30 seconds."));
        assert!(save_failure_text("x", Duration::from_millis(1500)).ends_with("in 2 seconds."));
    }

    #[test]
    fn a_save_failing_at_close_never_promises_a_retry_that_wont_come() {
        let gone = close_failure_text("C:\\cfg.json", "Deep Field is busy; try again", false);
        assert_eq!(gone, "Your latest changes couldn't be saved to C:\\cfg.json: Deep Field is busy; try again.\n\n\
                          They were lost when the window closed.");
        let open = close_failure_text("C:\\cfg.json", "Access is denied", true);
        assert!(open.ends_with("The window stays open and keeps trying."));
        for t in [gone, open] {
            assert!(!t.contains("in 1 second"), "{t}");
        }
    }

    #[test]
    fn a_crash_says_where_the_log_is() {
        assert_eq!(crash_text("boom", Some("C:\\log.txt")),
                   "Customize stopped after an internal error.\n\nboom\n\nThe log, for a bug report, is C:\\log.txt");
        assert_eq!(crash_text("boom", None), "Customize stopped after an internal error.\n\nboom");
    }
}
