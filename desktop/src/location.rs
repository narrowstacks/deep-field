//! This computer's location for Live Earth, when the place to keep in view follows it
//! (`homeFromDevice`; App/LocationProvider.swift on the Mac). Asked of the system's location
//! service (the host's `Locate`: WinRT's `Geolocator` on Windows) once at launch, whenever the
//! option is turned on, and when the Customize window's Update asks, and written into the
//! settings. A city-level fix is plenty for a whole-Earth view, so the coordinates are rounded to
//! about a kilometer.
//!
//! The wallpaper does the asking, since it runs all the time (as the Mac app does). The
//! Customize window shows how it went from `location.json` and asks for an update with a
//! request file, like the lock screen still.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use serde::{Deserialize, Serialize};

use deepfield_core::config::WallpaperConfig;

const STATE_FILE: &str = "location.json";
const REQUEST_FILE: &str = "location-request";

pub fn state_path() -> PathBuf {
    deepfield_core::config_store::dir().join(STATE_FILE)
}

/// Written by the Customize window's Update; the wallpaper picks it up within a second.
pub fn request_path() -> PathBuf {
    deepfield_core::config_store::dir().join(REQUEST_FILE)
}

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

    fn save_in(&self, folder: &Path) {
        let path = folder.join(STATE_FILE);
        let written = serde_json::to_string_pretty(self)
            .map_err(std::io::Error::other)
            .and_then(|json| deepfield_core::store::write_atomic(&path, &json));
        if let Err(e) = written {
            log_warn!("couldn't save {}: {e}", path.display());
        }
    }
}

/// One fix from the system's location service, as (latitude, longitude) in degrees, or why there
/// is none in words for the Customize window. It may block for a while; it runs on a thread of
/// its own.
pub type Locate = fn() -> Result<(f64, f64), String>;

/// Asks for the location when the settings follow it, and applies the answers.
pub struct LocationProvider {
    locate: Locate,
    /// the settings folder, where the state and request files are (a scratch folder in tests)
    folder: PathBuf,
    following: bool,
    state: LocationState,
    answer: Option<Receiver<Result<(f64, f64), String>>>,
}

impl LocationProvider {
    pub fn start(locate: Locate) -> LocationProvider {
        let folder = deepfield_core::config_store::dir();
        let p = LocationProvider { locate, folder, following: false, state: LocationState::default(), answer: None };
        // nothing in flight from an earlier run
        p.state.save_in(&p.folder);
        p
    }

    /// Each second: starts a request when the settings newly follow the location or Update was
    /// pressed, and puts a finished request's place into `c`. Returns true when `c` changed.
    pub fn tick(&mut self, c: &mut WallpaperConfig) -> bool {
        let follows = c.home_from_device;
        let asked = std::fs::remove_file(self.folder.join(REQUEST_FILE)).is_ok();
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
        let locate = self.locate;
        std::thread::spawn(move || {
            let _ = tx.send(locate());
        });
    }

    fn set_state(&mut self, s: LocationState) {
        if s != self.state {
            self.state = s;
            self.state.save_in(&self.folder);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch folder for one test's files, rather than the user's settings folder.
    fn scratch(test: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("deepfield-location-{test}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// A provider that asked and got `result`, keeping its files in `folder`.
    fn answered(folder: &Path, result: Result<(f64, f64), String>) -> LocationProvider {
        let (tx, rx) = mpsc::channel();
        tx.send(result).unwrap();
        let folder = folder.to_path_buf();
        LocationProvider { locate: || Err("not asked".into()), folder, following: true, state: LocationState::default(),
                           answer: Some(rx) }
    }

    #[test]
    fn a_fix_is_rounded_into_the_settings() {
        let dir = scratch("rounded");
        let mut c = WallpaperConfig { home_from_device: true, ..Default::default() };
        assert!(answered(&dir, Ok((51.50735, -0.12776))).tick(&mut c));
        assert_eq!((c.home_latitude, c.home_longitude), (51.51, -0.13));
        // the same place again changes nothing
        assert!(!answered(&dir, Ok((51.5101, -0.1349))).tick(&mut c));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_late_fix_after_turning_it_off_is_dropped() {
        let mut c = WallpaperConfig { home_from_device: false, ..Default::default() };
        let before = (c.home_latitude, c.home_longitude);
        let dir = scratch("late");
        let mut p = answered(&dir, Ok((51.5, -0.1)));
        assert!(!p.tick(&mut c));
        assert!(p.answer.is_none());
        assert_eq!((c.home_latitude, c.home_longitude), before);
        let _ = std::fs::remove_dir_all(dir);
    }
}
