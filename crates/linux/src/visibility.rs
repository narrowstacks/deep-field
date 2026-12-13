//! Whether anyone can see the wallpaper, so it draws only then (the Mac's occlusion state, and
//! Windows' `visibility`): a display is covered when the windows over it leave none of it showing,
//! and every display stops while the screen is locked.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use super::rect::Rect;

/// Draw When Windows Cover the Desktop, from the tray's Troubleshooting menu (kept in the app state) or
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
    log_info!("Draw When Windows Cover the Desktop {}", if on { "on" } else { "off" });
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

/// What the desktop's screensaver service on the session bus last said (locked or blanked).
static SCREENSAVER_ACTIVE: AtomicBool = AtomicBool::new(false);
/// What logind's `LockedHint` for this session last said.
static LOCKED_HINT: AtomicBool = AtomicBool::new(false);

/// Whether the screen is locked (or the screensaver shows), as the desktop's screensaver service
/// or logind last said.
pub fn desktop_hidden() -> bool {
    hidden(SCREENSAVER_ACTIVE.load(Ordering::Relaxed), LOCKED_HINT.load(Ordering::Relaxed))
}

/// Both sources are followed at once and either one hides the wallpaper. Neither covers the
/// other: some desktops own a screensaver name only to take inhibitors and never report a lock
/// through it (xfce4-power-manager's `org.freedesktop.ScreenSaver`), which `LockedHint` catches,
/// while a screensaver that blanks the screen without locking leaves `LockedHint` false.
fn hidden(screensaver_active: bool, locked_hint: bool) -> bool {
    screensaver_active || locked_hint
}

/// The screensaver services tried on the session bus, in order, with their object paths (each
/// one's interface has its service's name). The desktop-specific ones come first, since another
/// program can own the freedesktop name only for inhibitors.
const SCREENSAVERS: [(&str, &str); 4] = [
    ("org.gnome.ScreenSaver", "/org/gnome/ScreenSaver"),
    ("org.cinnamon.ScreenSaver", "/org/cinnamon/ScreenSaver"),
    ("org.mate.ScreenSaver", "/org/mate/ScreenSaver"),
    ("org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver"),
];

const LOGIND: &str = "org.freedesktop.login1";
const LOGIND_SESSION: &str = "org.freedesktop.login1.Session";

/// Follows the screen lock from two threads of its own: the first screensaver service in
/// `SCREENSAVERS` that answers on the session bus, and the session's `LockedHint` in logind on the
/// system bus, which most lockers set (GNOME, KDE, light-locker, xfce4-screensaver). Without
/// either, the wallpaper never counts as hidden.
pub fn watch_lock() {
    spawn("deepfield-lock-watch", watch_screensaver);
    spawn("deepfield-logind-watch", watch_logind);
}

fn spawn(name: &str, f: fn()) {
    if let Err(e) = std::thread::Builder::new().name(name.into()).spawn(f) {
        log_warn!("the screen lock isn't followed ({name}): {e}");
    }
}

fn watch_screensaver() {
    let Ok(conn) = zbus::blocking::Connection::session() else {
        log_info!("no session bus; the screen lock is followed through logind only");
        return;
    };
    for (name, path) in SCREENSAVERS {
        match follow_screensaver(&conn, name, path) {
            Ok(()) => return,
            Err(e) => log_debug!("no screensaver service at {name}: {e}"),
        }
    }
    log_info!("no screensaver service on the session bus; the screen lock is followed through logind only");
}

fn follow_screensaver(conn: &zbus::blocking::Connection, name: &str, path: &str) -> zbus::Result<()> {
    let proxy = zbus::blocking::Proxy::new(conn, name, path, name)?;
    let active: bool = proxy.call("GetActive", &())?;
    SCREENSAVER_ACTIVE.store(active, Ordering::Relaxed);
    log_info!("following the screen lock through {name} (active: {active})");
    for msg in proxy.receive_signal("ActiveChanged")? {
        if let Ok(active) = msg.body().deserialize::<bool>() {
            if SCREENSAVER_ACTIVE.swap(active, Ordering::Relaxed) != active {
                log_debug!("the screensaver {}", if active { "came on" } else { "went off" });
            }
        }
    }
    Ok(())
}

fn watch_logind() {
    if let Err(e) = follow_logind() {
        log_info!("not following logind's LockedHint: {e}");
    }
}

/// This process's logind session: the one it runs in, or, for a process outside any session (a
/// systemd user service, say), the user's graphical one, which `session/auto` stands for.
/// `PropertiesChanged` comes from the session's own path, never `session/auto`, so that is
/// resolved to its id first.
fn logind_session(sys: &zbus::blocking::Connection) -> zbus::Result<zbus::zvariant::OwnedObjectPath> {
    let manager = zbus::blocking::Proxy::new(sys, LOGIND, "/org/freedesktop/login1", "org.freedesktop.login1.Manager")?;
    match manager.call("GetSessionByPID", &(std::process::id())) {
        Ok(path) => Ok(path),
        Err(e) => {
            log_debug!("logind has no session for this process ({e}); trying session/auto");
            let auto = zbus::blocking::Proxy::new(sys, LOGIND, "/org/freedesktop/login1/session/auto", LOGIND_SESSION)?;
            let id: String = auto.get_property("Id")?;
            manager.call("GetSession", &(id.as_str()))
        }
    }
}

fn follow_logind() -> zbus::Result<()> {
    use zbus::blocking::fdo::PropertiesProxy;
    use zbus::names::InterfaceName;

    let sys = zbus::blocking::Connection::system()?;
    let session = logind_session(&sys)?;
    let props = PropertiesProxy::builder(&sys).destination(LOGIND)?.path(session.clone())?.build()?;
    let iface = InterfaceName::from_static_str_unchecked(LOGIND_SESSION);
    let read = || -> zbus::Result<bool> { Ok(bool::try_from(props.get(iface.clone(), "LockedHint")?)?) };
    // Subscribe before the first read, so a lock in between isn't missed.
    let changes = props.receive_properties_changed()?;
    let locked = read()?;
    LOCKED_HINT.store(locked, Ordering::Relaxed);
    log_info!("following the screen lock through logind's LockedHint on {} (locked: {locked})", session.as_str());
    for signal in changes {
        let Ok(args) = signal.args() else { continue };
        let locked = match hint_change(args.interface_name.as_str(), &args.changed_properties, &args.invalidated_properties) {
            HintChange::Set(locked) => locked,
            HintChange::Reread => match read() {
                Ok(locked) => locked,
                Err(e) => {
                    log_debug!("couldn't reread LockedHint: {e}");
                    continue;
                }
            },
            HintChange::Unchanged => continue,
        };
        if LOCKED_HINT.swap(locked, Ordering::Relaxed) != locked {
            log_debug!("the screen {}", if locked { "locked" } else { "unlocked" });
        }
    }
    Ok(())
}

#[derive(Debug, PartialEq)]
enum HintChange {
    Set(bool),
    /// The signal says `LockedHint` changed without its value, so it has to be read again.
    Reread,
    Unchanged,
}

/// What one `PropertiesChanged` signal from the session object says of `LockedHint`.
fn hint_change(
    interface: &str,
    changed: &std::collections::HashMap<&str, zbus::zvariant::Value<'_>>,
    invalidated: &[&str],
) -> HintChange {
    if interface != LOGIND_SESSION {
        return HintChange::Unchanged;
    }
    match changed.get("LockedHint") {
        Some(zbus::zvariant::Value::Bool(locked)) => HintChange::Set(*locked),
        Some(_) => HintChange::Reread,
        None if invalidated.contains(&"LockedHint") => HintChange::Reread,
        None => HintChange::Unchanged,
    }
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

    #[test]
    fn either_source_hides_the_wallpaper() {
        assert!(!hidden(false, false));
        assert!(hidden(true, false));
        assert!(hidden(false, true));
        assert!(hidden(true, true));
    }

    #[test]
    fn the_desktop_screensavers_come_before_the_freedesktop_one() {
        let names: Vec<_> = SCREENSAVERS.iter().map(|(name, _)| *name).collect();
        assert_eq!(names.last(), Some(&"org.freedesktop.ScreenSaver"));
        assert!(names.contains(&"org.cinnamon.ScreenSaver") && names.contains(&"org.mate.ScreenSaver"));
    }

    #[test]
    fn locked_hint_is_read_from_the_session_signal() {
        use std::collections::HashMap;
        use zbus::zvariant::Value;

        let none = HashMap::new();
        let locked = HashMap::from([("LockedHint", Value::Bool(true))]);
        let unlocked = HashMap::from([("LockedHint", Value::Bool(false)), ("IdleHint", Value::Bool(true))]);
        let idle = HashMap::from([("IdleHint", Value::Bool(true))]);
        assert_eq!(hint_change(LOGIND_SESSION, &locked, &[]), HintChange::Set(true));
        assert_eq!(hint_change(LOGIND_SESSION, &unlocked, &[]), HintChange::Set(false));
        assert_eq!(hint_change(LOGIND_SESSION, &idle, &[]), HintChange::Unchanged);
        // only named as changed: read it again
        assert_eq!(hint_change(LOGIND_SESSION, &none, &["LockedHint"]), HintChange::Reread);
        assert_eq!(hint_change(LOGIND_SESSION, &none, &["Active"]), HintChange::Unchanged);
        // another interface on the same object
        assert_eq!(hint_change("org.freedesktop.DBus.Peer", &locked, &[]), HintChange::Unchanged);
    }
}
