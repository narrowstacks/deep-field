//! Whether anyone can see the wallpaper, so it draws only then (the Mac's occlusion state, and
//! Windows' `visibility`): a display is covered when the windows over it leave none of it showing,
//! and every display stops while the screen is locked.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use super::x11::Rect;

/// Draw Under Covering Windows, from the tray's Troubleshooting menu (kept in the app state) or
/// `DEEPFIELD_IGNORE_OCCLUSION=1`.
static IGNORE: OnceLock<AtomicBool> = OnceLock::new();

fn ignore_flag() -> &'static AtomicBool {
    IGNORE.get_or_init(|| {
        let env = std::env::var("DEEPFIELD_IGNORE_OCCLUSION").is_ok_and(|v| v == "1");
        AtomicBool::new(env || crate::app_state::AppState::load().ignore_occlusion)
    })
}

pub fn ignore_occlusion() -> bool {
    ignore_flag().load(Ordering::Relaxed)
}

pub fn set_ignore_occlusion(on: bool) {
    ignore_flag().store(on, Ordering::Relaxed);
    crate::app_state::AppState::update(|s| s.ignore_occlusion = on);
    log_info!("Draw Under Covering Windows {}", if on { "on" } else { "off" });
}

/// For each display, whether any of it shows past `covering` (the windows over it).
pub fn uncovered(monitors: &[Rect], covering: &[Rect]) -> Vec<bool> {
    monitors
        .iter()
        .map(|m| {
            let mut left = vec![*m];
            for c in covering {
                left = left.iter().flat_map(|r| r.minus(c)).collect();
                if left.is_empty() {
                    return false;
                }
            }
            true
        })
        .collect()
}

static LOCKED: AtomicBool = AtomicBool::new(false);

/// Whether the screen is locked (or the screensaver shows), as the desktop's screensaver service
/// last said.
pub fn desktop_hidden() -> bool {
    LOCKED.load(Ordering::Relaxed)
}

/// Follows the screensaver service on the session bus from a thread of its own: GNOME's, then the
/// freedesktop one KDE, Xfce and others offer. Without either, the wallpaper never counts as hidden.
pub fn watch_lock() {
    let spawned = std::thread::Builder::new().name("deepfield-lock-watch".into()).spawn(|| {
        let services = [
            ("org.gnome.ScreenSaver", "/org/gnome/ScreenSaver"),
            ("org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver"),
        ];
        let Ok(conn) = zbus::blocking::Connection::session() else {
            log_info!("no session bus; the wallpaper keeps drawing while the screen is locked");
            return;
        };
        for (name, path) in services {
            match follow(&conn, name, path) {
                Ok(()) => return,
                Err(e) => log_debug!("no screensaver service at {name}: {e}"),
            }
        }
        log_info!("no screensaver service on the session bus; the wallpaper keeps drawing while the screen is locked");
    });
    if let Err(e) = spawned {
        log_warn!("the screen lock isn't followed: {e}");
    }
}

fn follow(conn: &zbus::blocking::Connection, name: &str, path: &str) -> zbus::Result<()> {
    let proxy = zbus::blocking::Proxy::new(conn, name, path, name)?;
    let active: bool = proxy.call("GetActive", &())?;
    LOCKED.store(active, Ordering::Relaxed);
    log_debug!("following the screen lock through {name} (locked: {active})");
    for msg in proxy.receive_signal("ActiveChanged")? {
        if let Ok(active) = msg.body().deserialize::<bool>() {
            if LOCKED.swap(active, Ordering::Relaxed) != active {
                log_debug!("the screen {}", if active { "locked" } else { "unlocked" });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: i32, y: i32, w: u32, h: u32) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn a_display_is_covered_only_when_windows_leave_none_of_it() {
        let screens = [r(0, 0, 100, 100), r(100, 0, 100, 100)];
        assert_eq!(uncovered(&screens, &[]), [true, true]);
        // a maximized window on the first
        assert_eq!(uncovered(&screens, &[r(0, 0, 100, 100)]), [false, true]);
        // two halves together cover the second
        assert_eq!(uncovered(&screens, &[r(100, 0, 50, 100), r(150, 0, 50, 100)]), [true, false]);
        // a gap of a pixel still shows
        assert_eq!(uncovered(&screens, &[r(100, 0, 50, 100), r(151, 0, 49, 100)]), [true, true]);
    }
}
