//! Events started by hand ("Show Me", ConfigStore.demoEvents on the Mac). The Customize window
//! and the wallpaper are separate programs with their own clocks, so a start is written to
//! demo.json in `config_store::dir()` (%APPDATA%\DeepField on Windows) as wall-clock time, and each turns it into its own elapsed time:
//! the event then plays in the preview and on every screen at once.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::SystemTime;

use crate::config_store::dir;
use crate::events::{self, DemoMap};

/// Starts are forgotten after the longest event has long finished (the eclipse's eruption runs
/// about 13 minutes).
const KEEP_SECONDS: f64 = 3600.0;

fn unix_now() -> f64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

pub fn path() -> PathBuf {
    dir().join("demo.json")
}

/// Event kind id to the wall-clock second it was started.
fn read() -> HashMap<u64, f64> {
    let Ok(text) = std::fs::read_to_string(path()) else { return HashMap::new() };
    let map: HashMap<String, f64> = serde_json::from_str(&text).unwrap_or_default();
    map.into_iter().filter_map(|(k, v)| Some((k.parse().ok()?, v))).collect()
}

/// Starts event `kind` now, wherever Deep Field is drawing.
pub fn request(kind: u64) {
    let now = unix_now();
    let mut starts = read();
    starts.retain(|_, t| now - *t < KEEP_SECONDS);
    starts.insert(kind, now);
    let text: HashMap<String, f64> = starts.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    let _ = std::fs::create_dir_all(dir());
    let tmp = path().with_extension("json.tmp");
    if std::fs::write(&tmp, serde_json::to_string(&text).unwrap_or_default()).is_ok() {
        let _ = std::fs::rename(&tmp, path());
    }
}

/// Merger scenes play their whole cycle from a demo start, so dropping one would jump the scene to
/// another phase; a running program keeps the ones it holds. A program starting up still ignores
/// one older than KEEP_SECONDS, so a launch opens on the remnant as it does without a Show Me.
fn expires(kind: u64) -> bool {
    kind != events::NEUTRON_MERGER.id && kind != events::BLACK_HOLE_MERGER.id
}

/// Watches demo.json and gives the starts on this program's clock.
///
/// The wall clock is read once, when a start first shows up in the file, and turned into elapsed
/// time then. Converting on every frame would mix the wall clock with the elapsed clock, so the
/// two drifting apart would move a start by milliseconds and change the event's random seed.
#[derive(Default)]
pub struct DemoWatcher {
    modified: Option<SystemTime>,
    /// kind id -> (wall-clock start as read from the file, start on the elapsed clock)
    starts: HashMap<u64, (f64, f64)>,
}

impl DemoWatcher {
    /// True when the file changed since the last look. `elapsed` is this program's clock now.
    pub fn poll(&mut self, elapsed: f64) -> bool {
        let m = std::fs::metadata(path()).and_then(|m| m.modified()).ok();
        if m == self.modified {
            return false;
        }
        self.modified = m;
        self.adopt(read(), unix_now(), elapsed);
        true
    }

    /// Takes the file's starts. A start already held keeps its converted time; a new one is
    /// converted with this one reading of the wall clock `now`, and skipped if older than
    /// KEEP_SECONDS. Held merger starts outlive the file's entry for them.
    fn adopt(&mut self, file: HashMap<u64, f64>, now: f64, elapsed: f64) {
        let old = std::mem::take(&mut self.starts);
        for (&kind, &held) in &old {
            if !expires(kind) {
                self.starts.insert(kind, held);
            }
        }
        for (kind, wall) in file {
            match old.get(&kind) {
                Some(&(w, _)) if w == wall => {
                    self.starts.insert(kind, old[&kind]);
                }
                _ if now - wall >= KEEP_SECONDS => {}
                _ => {
                    self.starts.insert(kind, (wall, elapsed - (now - wall)));
                }
            }
        }
    }

    /// The starts as times on the clock that reads `elapsed` now.
    pub fn demo(&self, elapsed: f64) -> DemoMap {
        self.starts.iter()
            .filter(|(&k, &(_, t))| !expires(k) || elapsed - t < KEEP_SECONDS)
            .map(|(&k, &(_, t))| (k, t))
            .collect()
    }
}

fn clock_path() -> PathBuf {
    dir().join("wallpaper-clock")
}

/// Called as the wallpaper starts: when its clock read 0, so the Customize window can tell what
/// moment the wallpaper is showing (for whether a Show Me event would be hidden).
pub fn record_wallpaper_clock(elapsed_now: f64) {
    let _ = std::fs::create_dir_all(dir());
    let _ = std::fs::write(clock_path(), format!("{}", unix_now() - elapsed_now));
}

/// The running wallpaper's clock now, if it has recorded one.
pub fn wallpaper_elapsed() -> Option<f64> {
    let start: f64 = std::fs::read_to_string(clock_path()).ok()?.trim().parse().ok()?;
    Some(unix_now() - start)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{COMET, NEUTRON_MERGER, BLACK_HOLE_MERGER};

    fn watcher(kinds: &[u64], wall: f64, now: f64, elapsed: f64) -> DemoWatcher {
        let mut w = DemoWatcher::default();
        w.adopt(kinds.iter().map(|&k| (k, wall)).collect(), now, elapsed);
        w
    }

    #[test]
    fn reread_keeps_converted_start_and_converts_new_ones_once() {
        let mut w = watcher(&[COMET.id], 1000.0, 1010.0, 500.0);
        // the file changes because another event was requested; the comet's wall time is the same
        // but this reading's clocks disagree by 3 ms
        let file: HashMap<u64, f64> = [(COMET.id, 1000.0), (NEUTRON_MERGER.id, 1020.0)].into_iter().collect();
        w.adopt(file, 1020.003, 510.0);
        let d = w.demo(510.0);
        assert_eq!(d[&COMET.id], 490.0);
        assert!((d[&NEUTRON_MERGER.id] - 510.0).abs() < 0.01);
    }

    #[test]
    fn expiry_runs_on_the_elapsed_clock_and_spares_mergers() {
        let w = watcher(&[COMET.id, NEUTRON_MERGER.id, BLACK_HOLE_MERGER.id], 1000.0, 1000.0, 100.0);
        assert_eq!(w.demo(100.0 + KEEP_SECONDS - 1.0).len(), 3);
        let late = w.demo(100.0 + KEEP_SECONDS + 1.0);
        assert!(!late.contains_key(&COMET.id));
        assert_eq!(late[&NEUTRON_MERGER.id], 100.0);
        assert_eq!(late[&BLACK_HOLE_MERGER.id], 100.0);
    }

    #[test]
    fn relaunch_ignores_old_starts_but_a_running_watcher_keeps_its_merger() {
        // a fresh watcher reading yesterday's entries ignores all of them
        let w = watcher(&[COMET.id, NEUTRON_MERGER.id], 0.0, KEEP_SECONDS + 5.0, 50.0);
        assert!(w.demo(50.0).is_empty());
        // a running watcher keeps a merger past an hour, after the file has dropped it too
        let mut w = watcher(&[NEUTRON_MERGER.id], 1000.0, 1000.0, 100.0);
        w.adopt(HashMap::new(), 1000.0 + KEEP_SECONDS + 60.0, 100.0 + KEEP_SECONDS + 60.0);
        assert_eq!(w.demo(100.0 + KEEP_SECONDS + 61.0)[&NEUTRON_MERGER.id], 100.0);
        // and one requested again replaces it
        let file: HashMap<u64, f64> = [(NEUTRON_MERGER.id, 9000.0)].into_iter().collect();
        w.adopt(file, 9010.0, 8000.0);
        assert_eq!(w.demo(8000.0)[&NEUTRON_MERGER.id], 7990.0);
    }

    /// Both merger scenes read their demo start for as long as the program runs: no frame across
    /// start + 3600 s differs from its neighbour more than the one frame of motion does.
    #[test]
    fn mergers_have_no_pop_an_hour_after_show_me() {
        use crate::{camera::Camera, config::{SceneKind, WallpaperConfig}, events::EventSchedule, scene_params};
        for (scene, kind) in [(SceneKind::NeutronMerger, NEUTRON_MERGER), (SceneKind::BlackHoleMerger, BLACK_HOLE_MERGER)] {
            let mut c = WallpaperConfig::default();
            c.scene = scene;
            let cam = Camera::new(&c, 1720.0 / 720.0);
            let ev = EventSchedule::new(1);
            let w = watcher(&[kind.id], 1000.0, 1000.0, 400.0);
            let frame = |t: f64| {
                let p = scene_params::build(&c, t, Default::default(), 0.0, &cam, 1720, 720, &ev, &w.demo(t));
                bytemuck::bytes_of(&p).chunks(4).map(|b| f32::from_ne_bytes(b.try_into().unwrap())).collect::<Vec<f32>>()
            };
            let edge = 400.0 + KEEP_SECONDS;
            let (before, after) = (frame(edge - 0.01), frame(edge + 0.01));
            let (b0, b1) = (frame(edge - 20.01), frame(edge - 19.99));
            let moving = b0.iter().zip(&b1).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
            let jump = before.iter().zip(&after).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
            assert!(jump <= moving * 4.0 + 1e-3, "{scene:?}: jump {jump} vs ordinary step {moving}");
        }
    }
}
