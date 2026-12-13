//! The Linux archive's notice of a newer version, since it can't update itself: once a day (and
//! from the tray's Check for Updates) it fetches the release appcast on a thread of its own, and
//! when a newer version is out it shows a desktop notification and a tray item that opens the
//! release page. What is due, newer and shown is `deepfield_desktop::update_check`'s; this side
//! fetches, keeps the state in the app state file, and talks to the notification service.

use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime};

use deepfield_desktop::update_check::{self as check, Found};

use crate::app_state::AppState;

use super::Waker;

/// How long after a failed automatic check (offline, say) the next one runs: soon enough that a
/// laptop that started offline still checks that day, rarely enough to stay quiet.
const RETRY_AFTER: Duration = Duration::from_secs(60 * 60);

pub struct Updates {
    results: Sender<Found>,
    received: Receiver<Found>,
    wake: Waker,
    checking: bool,
    /// A check from the tray is underway, so its result is answered whatever it is.
    manual: bool,
    retry_at: Option<Instant>,
}

fn now() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Updates {
    pub fn new(wake: Waker) -> Updates {
        let (results, received) = channel();
        Updates { results, received, wake, checking: false, manual: false, retry_at: None }
    }

    /// Whether the daily check is on (Check for Updates Automatically).
    pub fn automatic() -> bool {
        AppState::load().check_for_updates
    }

    pub fn set_automatic(on: bool) {
        AppState::update(|s| s.check_for_updates = on);
        log_info!("Check for Updates Automatically {}", if on { "on" } else { "off" });
    }

    /// The newer version an earlier check found, offered in the tray from the start.
    pub fn remembered() -> Option<String> {
        AppState::load().latest_version.filter(|v| check::is_newer(v, deepfield_desktop::version()))
    }

    /// Starts the automatic check when it's on and due.
    pub fn tick(&mut self) {
        if self.checking || self.retry_at.is_some_and(|t| Instant::now() < t) {
            return;
        }
        let s = AppState::load();
        if s.check_for_updates && check::due(s.last_update_check, now()) {
            self.start();
        }
    }

    /// The tray's Check for Updates, which answers even when there's nothing new.
    pub fn check_now(&mut self) {
        self.manual = true;
        if !self.checking {
            self.start();
        }
    }

    fn start(&mut self) {
        self.checking = true;
        let (results, wake) = (self.results.clone(), self.wake.clone());
        let spawned = std::thread::Builder::new().name("deepfield-update-check".into()).spawn(move || {
            let found = match deepfield_render::http::download(
                check::APPCAST_URL, Duration::from_secs(check::TIMEOUT_SECS), check::MAX_FEED_BYTES,
            ) {
                Ok(body) => match check::feed_version(&String::from_utf8_lossy(&body)) {
                    Some(v) => Found::Latest(v),
                    None => Found::Failed("the appcast names no version".into()),
                },
                Err(e) => Found::Failed(e.to_string()),
            };
            if results.send(found).is_ok() {
                wake.wake();
            }
        });
        if let Err(e) = spawned {
            log_warn!("couldn't start the update check: {e}");
            self.checking = false;
            self.manual = false;
        }
    }

    /// A finished check's result: the newer version the tray offers (None for none), after
    /// saving what it found and showing a notification where one is due. None while nothing new
    /// came in.
    pub fn poll(&mut self) -> Option<Option<String>> {
        let found = self.received.try_recv().ok()?;
        let manual = std::mem::take(&mut self.manual);
        self.checking = false;
        let current = deepfield_desktop::version();
        let state = AppState::load();
        let mut out = check::outcome(&found, current, state.latest_version.as_deref(), manual);
        // a Homebrew copy updates through brew, not from the release page
        if let (Found::Latest(_), Some(_), Some((_, body))) = (&found, &out.available, &mut out.notify) {
            if super::homebrew::installed() {
                *body = deepfield_core::tr!("update-available-body-homebrew", current = current);
            }
        }
        match &found {
            Found::Latest(v) => {
                log_info!("update check: the newest version is {v} (this is {current})");
                self.retry_at = None;
                let latest = out.latest.clone();
                AppState::update(|s| {
                    s.last_update_check = Some(now());
                    s.latest_version = latest;
                });
            }
            // offline or GitHub unreachable: quiet, and tried again later
            Found::Failed(why) => {
                log_info!("update check failed: {why}");
                self.retry_at = Some(Instant::now() + RETRY_AFTER);
            }
        }
        if let Some((summary, body)) = out.notify {
            notify(summary, body, out.available.as_deref().map(check::release_page));
        }
        Some(out.available)
    }
}

/// Opens the newer version's release page in the browser.
pub fn open_release(version: &str) {
    super::open(Path::new(&check::release_page(version)));
}

/// A desktop notification (org.freedesktop.Notifications), from a thread of its own since the
/// service can be slow or missing. With `open`, clicking it opens that page; the thread waits for
/// the click or the notification closing.
fn notify(summary: String, body: String, open: Option<String>) {
    let spawned = std::thread::Builder::new().name("deepfield-notify".into()).spawn(move || {
        if let Err(e) = show(&summary, &body, open.as_deref()) {
            log_info!("no notification ({e}): {summary}");
        }
    });
    if let Err(e) = spawned {
        log_warn!("couldn't show a notification: {e}");
    }
}

fn show(summary: &str, body: &str, open: Option<&str>) -> zbus::Result<()> {
    const NAME: &str = "org.freedesktop.Notifications";
    let conn = zbus::blocking::Connection::session()?;
    let proxy = zbus::blocking::Proxy::new(&conn, NAME, "/org/freedesktop/Notifications", NAME)?;
    // subscribed before the notification goes up, so a quick click isn't missed
    let signals = match open {
        Some(_) => Some(proxy.receive_all_signals()?),
        None => None,
    };
    // "default" is the click on the notification itself; servers that show actions as buttons
    // show its label
    let actions: Vec<&str> = if open.is_some() { vec!["default", deepfield_core::text::text("host-linux-open-release-page")] } else { Vec::new() };
    let hints: HashMap<&str, zbus::zvariant::Value> = HashMap::new();
    let id: u32 = proxy.call("Notify", &("Deep Field", 0u32, "", summary, body, actions, hints, -1i32))?;
    let (Some(signals), Some(url)) = (signals, open) else { return Ok(()) };
    for msg in signals {
        let header = msg.header();
        match header.member().map(|m| m.as_str()) {
            Some("ActionInvoked") if msg.body().deserialize::<(u32, String)>().is_ok_and(|(n, _)| n == id) => {
                super::open(Path::new(url));
                break;
            }
            Some("NotificationClosed") if msg.body().deserialize::<(u32, u32)>().is_ok_and(|(n, _)| n == id) => break,
            _ => {}
        }
    }
    Ok(())
}
