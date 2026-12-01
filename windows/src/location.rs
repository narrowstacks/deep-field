//! This PC's location for Live Earth, when the place to keep in view follows it
//! (`homeFromDevice`; App/LocationProvider.swift on the Mac). Asked of Windows' location service
//! through WinRT's `Geolocator` once at launch, whenever the option is turned on, and when the
//! Customize window's Update asks, and written into the settings. A city-level fix is plenty
//! for a whole-Earth view, so the coordinates are rounded to about a kilometer.
//!
//! The wallpaper does the asking, since it runs all the time (as the Mac app does). The
//! Customize window shows how it went from `location.json` and asks for an update with a
//! request file, like the lock screen still.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

use serde::{Deserialize, Serialize};

use crate::config::WallpaperConfig;

pub fn state_path() -> PathBuf {
    crate::config_store::dir().join("location.json")
}

/// Written by the Customize window's Update; the wallpaper picks it up within a second.
pub fn request_path() -> PathBuf {
    crate::config_store::dir().join("location-request")
}

const ACCESS_OFF: &str = "Location access is off for Deep Field. Turn it on in Settings > Privacy & security > Location \
                          (Location services, and Let desktop apps access your location).";

/// What the Customize window shows under the place.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LocationState {
    /// a request is in flight
    pub updating: bool,
    /// why the last request didn't give a location
    pub problem: Option<String>,
}

impl LocationState {
    pub fn load() -> LocationState {
        std::fs::read(state_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn save(&self) {
        let written = serde_json::to_string_pretty(self)
            .map_err(std::io::Error::other)
            .and_then(|json| crate::store::write_atomic(&state_path(), &json));
        if let Err(e) = written {
            log_warn!("couldn't save {}: {e}", state_path().display());
        }
    }
}

/// Asks for the location when the settings follow it, and applies the answers.
pub struct LocationProvider {
    following: bool,
    state: LocationState,
    answer: Option<Receiver<Result<(f64, f64), String>>>,
}

impl LocationProvider {
    pub fn start() -> LocationProvider {
        let p = LocationProvider { following: false, state: LocationState::default(), answer: None };
        // nothing in flight from an earlier run
        p.state.save();
        p
    }

    /// Each second: starts a request when the settings newly follow the location or Update was
    /// pressed, and puts a finished request's place into `c`. Returns true when `c` changed.
    pub fn tick(&mut self, c: &mut WallpaperConfig) -> bool {
        let follows = c.home_from_device;
        let asked = std::fs::remove_file(request_path()).is_ok();
        if follows && (!self.following || asked) && self.answer.is_none() {
            self.request();
        }
        if !follows && self.following {
            // nothing to wait for or report now, and a late answer is dropped
            self.answer = None;
            self.set_state(LocationState::default());
        }
        self.following = follows;

        let Some(rx) = &self.answer else { return false };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return false,
            // the request's thread ended without an answer (it panicked): a failed request, not
            // one waited on forever
            Err(mpsc::TryRecvError::Disconnected) => Err("the location request stopped without an answer".to_string()),
        };
        self.answer = None;
        match result {
            Ok((lat, lon)) => {
                self.set_state(LocationState::default());
                // rounded to about a kilometer: no need to store more than the view can show
                let (lat, lon) = ((lat * 100.0).round() / 100.0, (lon * 100.0).round() / 100.0);
                if follows && (c.home_latitude != lat || c.home_longitude != lon) {
                    c.home_latitude = lat;
                    c.home_longitude = lon;
                    return true;
                }
                false
            }
            Err(problem) => {
                log_warn!("no location: {problem}");
                self.set_state(LocationState { updating: false, problem: Some(problem) });
                false
            }
        }
    }

    fn request(&mut self) {
        let (tx, rx) = mpsc::channel();
        self.answer = Some(rx);
        self.set_state(LocationState { updating: true, problem: None });
        std::thread::spawn(move || {
            let _ = tx.send(locate());
        });
    }

    fn set_state(&mut self, s: LocationState) {
        if s != self.state {
            self.state = s;
            self.state.save();
        }
    }
}

/// One fix from Windows' location service, as (latitude, longitude) in degrees. Blocks for up to
/// half a minute; run it off the main thread.
pub fn locate() -> Result<(f64, f64), String> {
    use windows::Devices::Geolocation::{GeolocationAccessStatus, Geolocator, PositionAccuracy};
    use windows::Foundation::TimeSpan;
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

    let failed = |e: windows::core::Error| {
        // E_ACCESSDENIED: location services, or desktop apps' access to them, is off
        let message = e.message();
        let message = message.trim().trim_end_matches('.');
        match e.code().0 as u32 {
            0x8007_0005 => ACCESS_OFF.to_string(),
            // WinINet's errors: Windows locates a PC by asking a Microsoft service about the
            // networks around it, so no connection (or a DNS blocker) means no fix
            code @ 0x8007_2EE0..=0x8007_2F8F => format!(
                "Windows couldn't reach its location service (error {code:#010x}). Check the network, or turn this off \
                 and set the place by hand."
            ),
            _ if message.is_empty() => format!("Couldn't find this PC's location (error {:#010x}).", e.code().0 as u32),
            _ => format!("Couldn't find this PC's location ({message})."),
        }
    };
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    // Asks the first time on Windows 11 24H2 and later, which prompt desktop apps too; earlier
    // versions answer from the privacy settings.
    let access = Geolocator::RequestAccessAsync().and_then(|op| op.get()).map_err(failed)?;
    if access == GeolocationAccessStatus::Denied {
        return Err(ACCESS_OFF.to_string());
    }
    let g = Geolocator::new().map_err(failed)?;
    // Wi-Fi and IP positioning is enough; no need to wake a GPS
    let _ = g.SetDesiredAccuracy(PositionAccuracy::Default);
    // a fix up to ten minutes old will do; give up after 30 seconds (TimeSpan is in 100 ns)
    let pos = g
        .GetGeopositionAsyncWithAgeAndTimeout(TimeSpan { Duration: 600 * 10_000_000 }, TimeSpan { Duration: 30 * 10_000_000 })
        .and_then(|op| op.get())
        .and_then(|p| p.Coordinate())
        .and_then(|c| c.Point())
        .and_then(|p| p.Position())
        .map_err(failed)?;
    Ok((pos.Latitude, pos.Longitude))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answered(result: Result<(f64, f64), String>) -> LocationProvider {
        let (tx, rx) = mpsc::channel();
        tx.send(result).unwrap();
        LocationProvider { following: true, state: LocationState::default(), answer: Some(rx) }
    }

    #[test]
    fn a_fix_is_rounded_into_the_settings() {
        let mut c = WallpaperConfig { home_from_device: true, ..Default::default() };
        assert!(answered(Ok((51.50735, -0.12776))).tick(&mut c));
        assert_eq!((c.home_latitude, c.home_longitude), (51.51, -0.13));
        // the same place again changes nothing
        assert!(!answered(Ok((51.5101, -0.1349))).tick(&mut c));
    }

    #[test]
    fn a_late_fix_after_turning_it_off_is_dropped() {
        let mut c = WallpaperConfig { home_from_device: false, ..Default::default() };
        let before = (c.home_latitude, c.home_longitude);
        let mut p = answered(Ok((51.5, -0.1)));
        assert!(!p.tick(&mut c));
        assert!(p.answer.is_none());
        assert_eq!((c.home_latitude, c.home_longitude), before);
    }

    /// Asks Windows for this PC's location (it may prompt):
    /// `cargo test --lib -- --ignored --nocapture this_pc_location`
    #[test]
    #[ignore]
    fn this_pc_location() {
        println!("{:?}", super::locate());
    }
}
