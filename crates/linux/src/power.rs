//! Whether to save power, so the wallpaper draws at 12 frames a second or fewer (Low Power Mode on
//! the Mac, battery power on Windows): the computer runs on its battery, as UPower says, or the
//! power-saver profile is on, as power-profiles-daemon (or tuned-ppd, which stands in for it) says.

use std::sync::atomic::{AtomicBool, Ordering};

use zbus::blocking::{fdo::DBusProxy, proxy, Connection, MessageIterator, Proxy};
use zbus::message::Type;
use zbus::proxy::{CacheProperties, MethodFlags};
use zbus::zvariant::{OwnedValue, Value};
use zbus::MatchRule;

/// A property on the system bus that says whether to save power.
struct Source {
    /// The service's name, which its interface has too.
    name: &'static str,
    path: &'static str,
    property: &'static str,
    /// Whether the first read may start the service. Reading UPower changes nothing, but a power
    /// profile service sets the hardware's profile as it starts, so that one is only listened for.
    start: bool,
}

/// power-profiles-daemon took its freedesktop.org name in 0.20 and answers to both since. Older
/// versions have only the first.
const SOURCES: [Source; 3] = [
    Source { name: "org.freedesktop.UPower", path: "/org/freedesktop/UPower", property: "OnBattery", start: true },
    Source { name: "net.hadess.PowerProfiles", path: "/net/hadess/PowerProfiles", property: "ActiveProfile", start: false },
    Source {
        name: "org.freedesktop.UPower.PowerProfiles",
        path: "/org/freedesktop/UPower/PowerProfiles",
        property: "ActiveProfile",
        start: false,
    },
];

static SAVING: AtomicBool = AtomicBool::new(false);

/// Whether the computer is on battery power or in its power-saver profile, as last heard.
pub fn power_saving() -> bool {
    SAVING.load(Ordering::Relaxed)
}

/// Follows `SOURCES` from a thread of its own. Without any of them the wallpaper keeps its rate.
pub fn watch() {
    let run = || {
        if let Err(e) = follow() {
            log_info!("not following battery power: {e}");
        }
        SAVING.store(false, Ordering::Relaxed);
    };
    if let Err(e) = std::thread::Builder::new().name("deepfield-power-watch".into()).spawn(run) {
        log_warn!("battery power isn't followed: {e}");
    }
}

fn follow() -> zbus::Result<()> {
    // The signals and the reads have a connection each, so a read never waits behind signals
    // that this thread has yet to take.
    let signals = Connection::system()?;
    let reads = Connection::system()?;
    // Subscribe before the first read, so a change in between isn't missed.
    let messages = MessageIterator::from(&signals);
    let bus = DBusProxy::new(&signals)?;
    for s in &SOURCES {
        bus.add_match_rule(
            MatchRule::builder()
                .msg_type(Type::Signal)
                .sender(s.name)?
                .path(s.path)?
                .interface("org.freedesktop.DBus.Properties")?
                .member("PropertiesChanged")?
                .build(),
        )?;
        // a service that starts, restarts or stops
        bus.add_match_rule(
            MatchRule::builder()
                .msg_type(Type::Signal)
                .sender("org.freedesktop.DBus")?
                .member("NameOwnerChanged")?
                .arg(0, s.name)?
                .build(),
        )?;
    }
    update(&SOURCES.map(|s| read(&reads, &s, s.start)));
    for message in messages {
        if message?.message_type() == Type::Signal {
            // a service that has stopped stays stopped: a read must not start it again
            update(&SOURCES.map(|s| read(&reads, &s, false)));
        }
    }
    Ok(())
}

/// What `source` says now, or None while its service isn't running.
fn read(conn: &Connection, source: &Source, start: bool) -> Option<OwnedValue> {
    let get = || -> zbus::Result<Option<OwnedValue>> {
        let proxy: Proxy = proxy::Builder::new(conn)
            .destination(source.name)?
            .path(source.path)?
            .interface("org.freedesktop.DBus.Properties")?
            .cache_properties(CacheProperties::No)
            .build()?;
        let flags = if start { Default::default() } else { MethodFlags::NoAutoStart.into() };
        proxy.call_with_flags("Get", flags, &(source.name, source.property))
    };
    get().unwrap_or_else(|e| {
        log_debug!("no {} from {}: {e}", source.property, source.name);
        None
    })
}

fn update(values: &[Option<OwnedValue>]) {
    let saving = values.iter().flatten().any(|v| saves_power(v));
    if SAVING.swap(saving, Ordering::Relaxed) != saving {
        log_info!("{}", if saving { "on battery power or power saver: 12 fps at most" } else { "off battery power and power saver" });
    }
}

/// `OnBattery` is a boolean and `ActiveProfile` one of power-saver, balanced and performance.
fn saves_power(value: &Value) -> bool {
    match value {
        Value::Bool(on_battery) => *on_battery,
        Value::Str(profile) => profile.as_str() == "power-saver",
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_power_or_the_power_saver_profile_saves_power() {
        assert!(saves_power(&Value::from(true)));
        assert!(!saves_power(&Value::from(false)));
        assert!(saves_power(&Value::from("power-saver")));
        assert!(!saves_power(&Value::from("balanced")));
        assert!(!saves_power(&Value::from("performance")));
        assert!(!saves_power(&Value::from(1u32)));
    }
}
