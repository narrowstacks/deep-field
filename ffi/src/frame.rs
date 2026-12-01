//! Bakes and frames for the Mac's Metal renderer: the buffers `deepfield_core::frame` builds,
//! handed over as bytes in the layouts the shaders read (generated for both languages from
//! shaders/gpu_layouts.def). Configs, event schedules, bakes and frames are opaque handles the
//! caller frees.

use std::ffi::c_char;

use deepfield_core::config::WallpaperConfig;
use deepfield_core::events::{DemoMap, EventSchedule};
use deepfield_core::frame::{self, Bake, Frame};
use deepfield_core::scene_params::DesktopClock;

use crate::guard::{guard, guard_or};

/// Bytes the caller copies out; valid until the handle they came from is freed.
#[repr(C)]
pub struct DFBytes {
    pub data: *const std::ffi::c_void,
    pub size: usize,
}

fn bytes<T: bytemuck::Pod>(items: &[T]) -> DFBytes {
    let b: &[u8] = bytemuck::cast_slice(items);
    DFBytes { data: b.as_ptr().cast(), size: b.len() }
}

fn boxed<T>(v: T) -> *mut T {
    Box::into_raw(Box::new(v))
}

/// The empty answer for a NULL handle or a bad selector.
const NO_BYTES: DFBytes = DFBytes { data: std::ptr::null(), size: 0 };

/// A live handle from C, or None for NULL.
///
/// # Safety
/// `p` is NULL or points to a live `T` that outlives the use.
unsafe fn handle<'a, T>(p: *const T) -> Option<&'a T> {
    p.as_ref()
}

/// # Safety
/// `p` is NULL or came from `boxed` and is freed once.
unsafe fn free<T>(p: *mut T) {
    if !p.is_null() {
        drop(Box::from_raw(p));
    }
}

/// A config the app holds in memory, as JSON in the saved format, read as is (no migrations).
/// NULL when it doesn't parse.
///
/// # Safety
/// `json` is NULL or a NUL-terminated string that lives for the call.
#[no_mangle]
pub unsafe extern "C" fn df_config_new(json: *const c_char) -> *mut WallpaperConfig {
    guard("df_config_new", || {
        match crate::arg(json).and_then(|j| serde_json::from_str::<WallpaperConfig>(j).ok()) {
            Some(c) => boxed(c),
            None => std::ptr::null_mut(),
        }
    })
}

/// # Safety
/// `c` is NULL or came from `df_config_new`, freed once.
#[no_mangle]
pub unsafe extern "C" fn df_config_free(c: *mut WallpaperConfig) {
    guard("df_config_free", || free(c))
}

/// Whether a bake for this config traces the orbit shells, so the app can tell when a bake it
/// holds no longer fits.
///
/// False for a NULL `c`.
///
/// # Safety
/// `c` is NULL or came from `df_config_new` and is live.
#[no_mangle]
pub unsafe extern "C" fn df_config_needs_shells(c: *const WallpaperConfig) -> bool {
    guard_or("df_config_needs_shells", false, || {
        handle(c).is_some_and(deepfield_core::scene_params::needs_shells)
    })
}

#[no_mangle]
pub extern "C" fn df_events_new(seed: u64, enabled: bool) -> *mut EventSchedule {
    guard("df_events_new", || {
        let mut e = EventSchedule::new(seed);
        e.enabled = enabled;
        boxed(e)
    })
}

/// # Safety
/// `e` is NULL or came from `df_events_new`, freed once.
#[no_mangle]
pub unsafe extern "C" fn df_events_free(e: *mut EventSchedule) {
    guard("df_events_free", || free(e))
}

/// Dev (`--earth-timelapse`, `deepfield render`): Live Earth's clock runs `rate` Earth seconds per
/// second of the scene's from its moment; 0 is real time. Process-wide, like the Swift setting.
#[no_mangle]
pub extern "C" fn df_set_earth_time_lapse(rate: f64) {
    guard("df_set_earth_time_lapse", || deepfield_core::scenes::live_earth::set_time_lapse(rate))
}

/// NULL for a NULL `c`.
///
/// # Safety
/// `c` is NULL or came from `df_config_new` and is live.
#[no_mangle]
pub unsafe extern "C" fn df_bake(c: *const WallpaperConfig, width: u32, height: u32) -> *mut Bake {
    guard("df_bake", || match handle(c) {
        Some(c) => boxed(frame::bake(c, width.max(1), height.max(1))),
        None => std::ptr::null_mut(),
    })
}

/// Empty (NULL, 0) for a NULL `b`.
///
/// # Safety
/// `b` is NULL or came from `df_bake` and is live.
#[no_mangle]
pub unsafe extern "C" fn df_bake_params(b: *const Bake) -> DFBytes {
    guard("df_bake_params", || handle(b).map_or(NO_BYTES, |b| bytes(std::slice::from_ref(&b.params))))
}

/// Empty (NULL, 0) for a NULL `b`.
///
/// # Safety
/// `b` is NULL or came from `df_bake` and is live.
#[no_mangle]
pub unsafe extern "C" fn df_bake_scene(b: *const Bake) -> DFBytes {
    guard("df_bake_scene", || handle(b).map_or(NO_BYTES, |b| bytes(std::slice::from_ref(&b.scene))))
}

/// False for a NULL `b`.
///
/// # Safety
/// `b` is NULL or came from `df_bake` and is live.
#[no_mangle]
pub unsafe extern "C" fn df_bake_shells(b: *const Bake) -> bool {
    guard_or("df_bake_shells", false, || handle(b).is_some_and(|b| b.shells))
}

/// # Safety
/// `b` is NULL or came from `df_bake`, freed once.
#[no_mangle]
pub unsafe extern "C" fn df_bake_free(b: *mut Bake) {
    guard("df_bake_free", || free(b))
}

/// A desktop's shader clock (`DesktopClock`): where its looks' clocks count from, restarted only
/// where nobody sees the jump.
#[no_mangle]
pub extern "C" fn df_clock_new() -> *mut DesktopClock {
    guard("df_clock_new", || boxed(DesktopClock::default()))
}

/// # Safety
/// `k` is NULL or came from `df_clock_new`, freed once.
#[no_mangle]
pub unsafe extern "C" fn df_clock_free(k: *mut DesktopClock) {
    guard("df_clock_free", || free(k))
}

/// The base the look on screen counts its clock from (`df_frame`'s `clock_base`).
///
/// 0 (the base of a render) for a NULL `k`.
///
/// # Safety
/// `k` is NULL or came from `df_clock_new` and is live.
#[no_mangle]
pub unsafe extern "C" fn df_clock_base(k: *const DesktopClock) -> f64 {
    guard_or("df_clock_base", 0.0, || handle(k).map_or(0.0, DesktopClock::base))
}

/// At `now`, whether any of the desktop's screens shows, and whether the displays sleep or the
/// session isn't active.
///
/// Does nothing for a NULL `k`.
///
/// # Safety
/// `k` is NULL or came from `df_clock_new` and is live.
#[no_mangle]
pub unsafe extern "C" fn df_clock_seen(k: *mut DesktopClock, now: f64, any_shows: bool, asleep: bool) {
    guard("df_clock_seen", || {
        if let Some(k) = k.as_mut() {
            k.seen(now, any_shows, asleep)
        }
    })
}

/// `c`'s scene cutting in at `now` (nothing if the clock last restarted for that scene).
///
/// Does nothing if either handle is NULL.
///
/// # Safety
/// `k` and `c` are NULL or came from `df_clock_new` and `df_config_new`; both are live.
#[no_mangle]
pub unsafe extern "C" fn df_clock_cut(k: *mut DesktopClock, now: f64, c: *const WallpaperConfig) {
    guard("df_clock_cut", || {
        if let (Some(k), Some(c)) = (k.as_mut(), handle(c)) {
            k.cut(now, c.scene)
        }
    })
}

/// Transition `id` to `c`'s look starting at `start`: the incoming look's base, and the outgoing
/// look's in `before`. The same for every screen asking with the same id. If either handle is
/// NULL, the answer is 0 for both and the clock is left alone.
///
/// # Safety
/// `k` and `c` are NULL or came from `df_clock_new` and `df_config_new`, both live; `before`
/// points to a double or is NULL.
#[no_mangle]
pub unsafe extern "C" fn df_clock_transition(k: *mut DesktopClock, id: u64, start: f64, c: *const WallpaperConfig,
                                             before: *mut f64) -> f64 {
    guard_or("df_clock_transition", 0.0, || {
        let (old, new) = match (k.as_mut(), handle(c)) {
            (Some(k), Some(c)) => k.transition(id, start, c.scene),
            _ => (0.0, 0.0),
        };
        if !before.is_null() {
            *before = old;
        }
        new
    })
}

/// The frame at `elapsed` over `bake`, its shaders' clock counted from `clock_base`. `demo_ids`
/// and `demo_starts` (`demo_count` each, or NULL) are the events started by hand: kind id and
/// start time. A negative `orbit_time` means none. NULL if `c`, `bake` or `events` is NULL; if
/// either demo array is NULL there are no demo events.
///
/// # Safety
/// `c`, `bake` and `events` are NULL or live handles; the demo arrays hold `demo_count` items or
/// are NULL.
#[no_mangle]
pub unsafe extern "C" fn df_frame(c: *const WallpaperConfig, elapsed: f64, clock_base: f64, width: u32, height: u32,
                                  bake: *const Bake, events: *const EventSchedule, demo_ids: *const u64,
                                  demo_starts: *const f64, demo_count: usize, orbit_time: f64,
                                  bloom_on: bool) -> *mut Frame {
    guard("df_frame", || {
        let (Some(c), Some(bake), Some(events)) = (handle(c), handle(bake), handle(events)) else {
            return std::ptr::null_mut();
        };
        let demo: DemoMap = if demo_count == 0 || demo_ids.is_null() || demo_starts.is_null() {
            DemoMap::new()
        } else {
            let ids = std::slice::from_raw_parts(demo_ids, demo_count);
            let starts = std::slice::from_raw_parts(demo_starts, demo_count);
            ids.iter().copied().zip(starts.iter().copied()).collect()
        };
        let orbit = (orbit_time >= 0.0).then_some(orbit_time);
        boxed(frame::frame(c, elapsed, clock_base, width.max(1), height.max(1), &bake.camera, bake.shells, events,
                           &demo, orbit, bloom_on))
    })
}

/// Which of a frame's buffers `df_frame_buffer` returns; the lists may be empty. The C side
/// passes the number as a `uint32_t`, since receiving a C enum value outside these as a Rust enum
/// is undefined behavior.
#[derive(Clone, Copy)]
enum FrameBuffer {
    Frame,
    Palette,
    Events,
    Galaxy,
    Scene,
    Planets,
    Stars,
    Lights,
    SkyPlanets,
    Labels,
}

impl FrameBuffer {
    fn from_raw(n: u32) -> Option<Self> {
        use FrameBuffer::*;
        [Frame, Palette, Events, Galaxy, Scene, Planets, Stars, Lights, SkyPlanets, Labels].get(n as usize).copied()
    }
}

/// Empty (NULL, 0) for a NULL `f` or a `which` that names no buffer.
///
/// # Safety
/// `f` is NULL or came from `df_frame` and is live.
#[no_mangle]
pub unsafe extern "C" fn df_frame_buffer(f: *const Frame, which: u32) -> DFBytes {
    guard("df_frame_buffer", || {
        let (Some(f), Some(which)) = (handle(f), FrameBuffer::from_raw(which)) else { return NO_BYTES };
        match which {
            FrameBuffer::Frame => bytes(std::slice::from_ref(&f.frame)),
            FrameBuffer::Palette => bytes(std::slice::from_ref(&f.palette)),
            FrameBuffer::Events => bytes(std::slice::from_ref(&f.events)),
            FrameBuffer::Galaxy => bytes(std::slice::from_ref(&f.galaxy)),
            FrameBuffer::Scene => bytes(std::slice::from_ref(&f.scene)),
            FrameBuffer::Planets => bytes(&f.planets),
            FrameBuffer::Stars => bytes(&f.stars),
            FrameBuffer::Lights => bytes(&f.lights),
            FrameBuffer::SkyPlanets => bytes(&f.sky_planets),
            FrameBuffer::Labels => bytes(&f.labels),
        }
    })
}

/// # Safety
/// `f` is NULL or came from `df_frame`, freed once.
#[no_mangle]
pub unsafe extern "C" fn df_frame_free(f: *mut Frame) {
    guard("df_frame_free", || free(f))
}

#[cfg(test)]
mod tests {
    use super::*;
    use deepfield_core::gpu_types::*;

    #[test]
    fn needs_shells_for_lensed_scenes_with_planets() {
        let shells = |json: &str| unsafe {
            let j = std::ffi::CString::new(json).unwrap();
            let c = df_config_new(j.as_ptr());
            assert!(!c.is_null());
            let s = df_config_needs_shells(c);
            df_config_free(c);
            s
        };
        assert!(shells(r#"{"scene":"blackHole","planetCount":3}"#));
        assert!(!shells(r#"{"scene":"blackHole","planetCount":0}"#));
        assert!(!shells(r#"{"scene":"galaxy","planetCount":3}"#));
        assert!(!shells(r#"{"scene":"tidalDisruption","planetCount":3}"#));
    }

    fn empty(b: DFBytes) -> bool {
        b.data.is_null() && b.size == 0
    }

    #[test]
    fn null_handles_get_the_failure_value() {
        let cfg = std::ffi::CString::new(r#"{"scene":"galaxy"}"#).unwrap();
        unsafe {
            let c = df_config_new(cfg.as_ptr());
            let e = df_events_new(1, true);
            let k = df_clock_new();
            let b = df_bake(c, 64, 64);
            assert!(!c.is_null() && !b.is_null());

            assert!(!df_config_needs_shells(std::ptr::null()));
            assert!(df_bake(std::ptr::null(), 64, 64).is_null());
            assert!(empty(df_bake_params(std::ptr::null())));
            assert!(empty(df_bake_scene(std::ptr::null())));
            assert!(!df_bake_shells(std::ptr::null()));
            assert_eq!(df_clock_base(std::ptr::null()), 0.0);
            df_clock_seen(std::ptr::null_mut(), 1.0, true, false);
            df_clock_cut(std::ptr::null_mut(), 1.0, c);
            df_clock_cut(k, 1.0, std::ptr::null());
            let mut before = 5.0;
            assert_eq!(df_clock_transition(std::ptr::null_mut(), 1, 0.0, c, &mut before), 0.0);
            assert_eq!(before, 0.0);
            assert_eq!(df_clock_transition(k, 1, 0.0, std::ptr::null(), std::ptr::null_mut()), 0.0);

            assert!(df_frame(std::ptr::null(), 1.0, 0.0, 64, 64, b, e, std::ptr::null(), std::ptr::null(), 0, -1.0, false)
                .is_null());
            assert!(df_frame(c, 1.0, 0.0, 64, 64, std::ptr::null(), e, std::ptr::null(), std::ptr::null(), 0, -1.0, false)
                .is_null());
            assert!(df_frame(c, 1.0, 0.0, 64, 64, b, std::ptr::null(), std::ptr::null(), std::ptr::null(), 0, -1.0, false)
                .is_null());
            assert!(empty(df_frame_buffer(std::ptr::null(), FrameBuffer::Scene as u32)));

            df_bake_free(b);
            df_clock_free(k);
            df_events_free(e);
            df_config_free(c);
        }
    }

    #[test]
    fn a_buffer_selector_out_of_range_is_empty() {
        let cfg = std::ffi::CString::new(r#"{"scene":"galaxy"}"#).unwrap();
        unsafe {
            let c = df_config_new(cfg.as_ptr());
            let e = df_events_new(1, false);
            let b = df_bake(c, 64, 64);
            let f = df_frame(c, 1.0, 0.0, 64, 64, b, e, std::ptr::null(), std::ptr::null(), 0, -1.0, false);
            assert!(!f.is_null());
            for which in [10, 99, u32::MAX] {
                assert!(empty(df_frame_buffer(f, which)), "selector {which}");
            }
            assert!(!empty(df_frame_buffer(f, FrameBuffer::Frame as u32)));
            // a demo array that is NULL means no demo events, not a read from NULL
            let f2 = df_frame(c, 1.0, 0.0, 64, 64, b, e, std::ptr::null(), std::ptr::null(), 3, -1.0, false);
            assert!(!f2.is_null());
            df_frame_free(f2);
            df_frame_free(f);
            df_bake_free(b);
            df_events_free(e);
            df_config_free(c);
        }
    }

    #[test]
    fn a_frame_through_the_handles_matches_the_core() {
        let json = std::ffi::CString::new(r#"{"scene":"liveEarth","earthFreezeTime":true}"#).unwrap();
        unsafe {
            let c = df_config_new(json.as_ptr());
            assert!(!c.is_null());
            let e = df_events_new(7, true);
            let b = df_bake(c, 800, 400);
            let ids = [1u64];
            let starts = [10.0];
            let f = df_frame(c, 12.0, 0.0, 800, 400, b, e, ids.as_ptr(), starts.as_ptr(), 1, -1.0, false);

            let direct = frame::frame(&*c, 12.0, 0.0, 800, 400, &(*b).camera, (*b).shells, &*e,
                                      &[(1, 10.0)].into_iter().collect(), None, false);
            let got = df_frame_buffer(f, FrameBuffer::Scene as u32);
            assert_eq!(got.size, std::mem::size_of::<SceneParamsGpu>());
            assert_eq!(std::slice::from_raw_parts(got.data.cast::<u8>(), got.size), bytemuck::bytes_of(&direct.scene));
            let sky = df_frame_buffer(f, FrameBuffer::SkyPlanets as u32);
            assert_eq!(sky.size, direct.sky_planets.len() * std::mem::size_of::<SkyPlanetGpu>());

            df_frame_free(f);
            df_bake_free(b);
            df_events_free(e);
            df_config_free(c);
        }
    }
}
