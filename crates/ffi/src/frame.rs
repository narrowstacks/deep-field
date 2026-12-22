//! Bakes and frames for the Mac's Metal renderer: the buffers `deepfield_core::frame` builds,
//! handed over as bytes in the layouts the shaders read (generated for both languages from
//! shaders/gpu_layouts.def). Configs, event schedules, bakes and frames are opaque handles the
//! caller frees.

use std::ffi::c_char;

use deepfield_core::config::WallpaperConfig;
use deepfield_core::events::{DemoMap, EventSchedule};
use deepfield_core::frame::{self, Bake, Frame};
use deepfield_core::motion::Motion;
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
    guard("df_config_new", || crate::live_config(json).map_or(std::ptr::null_mut(), boxed))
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

/// The camera's elevation for the config's scene (WallpaperConfig::camera_tilt), part of the key
/// the app keeps its bake under. NaN for a NULL `c`.
///
/// # Safety
/// `c` is NULL or came from `df_config_new` and is live.
#[no_mangle]
pub unsafe extern "C" fn df_config_camera_tilt(c: *const WallpaperConfig) -> f64 {
    guard_or("df_config_camera_tilt", f64::NAN, || handle(c).map_or(f64::NAN, WallpaperConfig::camera_tilt))
}

/// What the wallpaper does about reduced motion (`motion::Motion`), as C receives it.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DFMotion {
    pub rate: f64,
    pub calm: bool,
    pub still: bool,
}

impl DFMotion {
    const FULL: DFMotion = DFMotion { rate: Motion::FULL.rate, calm: false, still: false };
}

/// What the wallpaper does about reduced motion for config `c` while the system's setting is
/// `system_reduce_motion` (`Motion::effective`). Full motion (rate 1, neither calm nor still) for
/// a NULL `c`.
///
/// # Safety
/// `c` is NULL or came from `df_config_new` and is live.
#[no_mangle]
pub unsafe extern "C" fn df_motion(c: *const WallpaperConfig, system_reduce_motion: bool) -> DFMotion {
    guard_or("df_motion", DFMotion::FULL, || {
        handle(c).map_or(DFMotion::FULL, |c| {
            let m = Motion::effective(c, system_reduce_motion);
            DFMotion { rate: m.rate, calm: m.calm, still: m.still }
        })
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

/// The moment Live Earth shows (Unix seconds) at `elapsed` on the scene's clock: `wall_clock`, or
/// the time `c` freezes it at, run forward `time_lapse` Earth seconds per scene second. The
/// frames' own formula, for the parts of the app outside them.
///
/// `wall_clock` for a NULL `c`.
///
/// # Safety
/// `c` is NULL or came from `df_config_new` and is live.
#[no_mangle]
pub unsafe extern "C" fn df_live_earth_date(c: *const WallpaperConfig, elapsed: f64, wall_clock: f64,
                                            time_lapse: f64) -> f64 {
    guard_or("df_live_earth_date", wall_clock, || {
        handle(c).map_or(wall_clock, |c| deepfield_core::scenes::live_earth::date(c, elapsed, wall_clock, time_lapse))
    })
}

/// Where `c`'s scene looks at Earth from at `date` (Unix seconds): the unit point below the
/// camera in `point` (x, y, z) and the distance from Earth's center in Earth radii, returned.
/// Live Earth's chosen place and distance, or the Moon's for Earth from the Moon. 0 and
/// `point` untouched for a NULL `c`.
///
/// # Safety
/// `c` is NULL or came from `df_config_new` and is live; `point` is NULL or has room for 3 doubles.
#[no_mangle]
pub unsafe extern "C" fn df_live_earth_viewpoint(c: *const WallpaperConfig, date: f64, point: *mut f64) -> f64 {
    guard_or("df_live_earth_viewpoint", 0.0, || {
        let Some(c) = handle(c) else { return 0.0 };
        let (p, distance) = deepfield_core::scenes::live_earth::viewpoint(c, date);
        if !point.is_null() {
            std::slice::from_raw_parts_mut(point, 3).copy_from_slice(&[p.x, p.y, p.z]);
        }
        distance
    })
}

/// The Time footer of Live Earth, Earth from the Moon and Live Moon for `c`'s scene, for the
/// moment it shows at `now` (Unix seconds): `catalog::live_earth_sky_note`. Freed with
/// `df_string_free`; NULL for a NULL `c`.
///
/// # Safety
/// `c` is NULL or came from `df_config_new` and is live.
#[no_mangle]
pub unsafe extern "C" fn df_live_earth_sky_note(c: *const WallpaperConfig, now: f64) -> *mut c_char {
    guard("df_live_earth_sky_note", || {
        let Some(c) = handle(c) else { return std::ptr::null_mut() };
        crate::out(Some(deepfield_core::catalog::live_earth_sky_note(c, now)))
    })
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

/// A frame's inputs (`FrameInput`) as C passes them. `size` is `sizeof(DFFrameInput)` where the
/// caller was built, so a field added at the end later is never read past a shorter struct.
#[repr(C)]
pub struct DFFrameInput {
    pub size: usize,
    pub elapsed: f64,
    pub clock_base: f64,
    pub width: u32,
    pub height: u32,
    pub events: *const EventSchedule,
    pub demo_ids: *const u64,
    pub demo_starts: *const f64,
    pub demo_count: usize,
    pub orbit_time: f64,
    pub wall_clock: f64,
    pub earth_time_lapse: f64,
    pub bloom_on: bool,
    pub calm: bool,
}

/// The frame `input` describes, over `bake`. The demo arrays (`demo_count` each) are the events
/// started by hand: kind id and start time; if either is NULL there are none. A negative
/// `orbit_time` means none. NULL if `c`, `bake`, `input` or `input.events` is NULL, or if
/// `input.size` is smaller than this library's `DFFrameInput`.
///
/// # Safety
/// `c` and `bake` are NULL or live handles; `input` is NULL or points to a `DFFrameInput` whose
/// `events` is NULL or live and whose demo arrays hold `demo_count` items or are NULL.
#[no_mangle]
pub unsafe extern "C" fn df_frame(c: *const WallpaperConfig, bake: *const Bake, input: *const DFFrameInput) -> *mut Frame {
    guard("df_frame", || {
        // the size alone first: a shorter struct from an older caller has nothing past it
        if input.is_null() || input.cast::<usize>().read() < std::mem::size_of::<DFFrameInput>() {
            return std::ptr::null_mut();
        }
        let (Some(c), Some(bake), Some(i)) = (handle(c), handle(bake), handle(input)) else {
            return std::ptr::null_mut();
        };
        let Some(events) = handle(i.events) else { return std::ptr::null_mut() };
        let demo: DemoMap = if i.demo_count == 0 || i.demo_ids.is_null() || i.demo_starts.is_null() {
            DemoMap::new()
        } else {
            let ids = std::slice::from_raw_parts(i.demo_ids, i.demo_count);
            let starts = std::slice::from_raw_parts(i.demo_starts, i.demo_count);
            ids.iter().copied().zip(starts.iter().copied()).collect()
        };
        let input = frame::FrameInput {
            elapsed: i.elapsed,
            clock_base: i.clock_base,
            width: i.width.max(1),
            height: i.height.max(1),
            events,
            demo: &demo,
            orbit_time: (i.orbit_time >= 0.0).then_some(i.orbit_time),
            bloom_on: i.bloom_on,
            wall_clock: i.wall_clock,
            earth_time_lapse: i.earth_time_lapse,
            calm: i.calm,
        };
        boxed(frame::frame(c, bake, &input))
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

    #[test]
    fn camera_tilt_by_scene() {
        let tilt = |json: &str| unsafe {
            let j = std::ffi::CString::new(json).unwrap();
            let c = df_config_new(j.as_ptr());
            assert!(!c.is_null());
            let t = df_config_camera_tilt(c);
            df_config_free(c);
            t
        };
        assert_eq!(tilt(r#"{"scene":"comet","tilt":20}"#), 20.0);
        assert_eq!(tilt(r#"{"scene":"galaxy","tilt":20,"galaxyView":35}"#), 35.0);
        assert_eq!(tilt(r#"{"scene":"liveEarth","tilt":20}"#), deepfield_core::config::DEFAULT_TILT);
        assert!(unsafe { df_config_camera_tilt(std::ptr::null()) }.is_nan());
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

            let at = |e| input(e, 64, 64, 1.0);
            assert!(df_frame(std::ptr::null(), b, &at(e)).is_null());
            assert!(df_frame(c, std::ptr::null(), &at(e)).is_null());
            assert!(df_frame(c, b, std::ptr::null()).is_null());
            assert!(df_frame(c, b, &at(std::ptr::null())).is_null());
            // a caller built against a shorter DFFrameInput
            let short = DFFrameInput { size: std::mem::size_of::<DFFrameInput>() - 8, ..at(e) };
            assert!(df_frame(c, b, &short).is_null());
            assert!(empty(df_frame_buffer(std::ptr::null(), FrameBuffer::Scene as u32)));
            assert_eq!(df_live_earth_date(std::ptr::null(), 10.0, 1.7e9, 60.0), 1.7e9);

            df_bake_free(b);
            df_clock_free(k);
            df_events_free(e);
            df_config_free(c);
        }
    }

    /// A frame's inputs at `elapsed` for a `w` by `h` target: no demo events, no orbit time, bloom
    /// off, a fixed wall clock and no time-lapse.
    fn input(events: *const EventSchedule, w: u32, h: u32, elapsed: f64) -> DFFrameInput {
        DFFrameInput {
            size: std::mem::size_of::<DFFrameInput>(),
            elapsed,
            clock_base: 0.0,
            width: w,
            height: h,
            events,
            demo_ids: std::ptr::null(),
            demo_starts: std::ptr::null(),
            demo_count: 0,
            orbit_time: -1.0,
            wall_clock: 1.7e9,
            earth_time_lapse: 0.0,
            bloom_on: false,
            calm: false,
        }
    }

    #[test]
    fn a_buffer_selector_out_of_range_is_empty() {
        let cfg = std::ffi::CString::new(r#"{"scene":"galaxy"}"#).unwrap();
        unsafe {
            let c = df_config_new(cfg.as_ptr());
            let e = df_events_new(1, false);
            let b = df_bake(c, 64, 64);
            let f = df_frame(c, b, &input(e, 64, 64, 1.0));
            assert!(!f.is_null());
            for which in [10, 99, u32::MAX] {
                assert!(empty(df_frame_buffer(f, which)), "selector {which}");
            }
            assert!(!empty(df_frame_buffer(f, FrameBuffer::Frame as u32)));
            // a demo array that is NULL means no demo events, not a read from NULL
            let f2 = df_frame(c, b, &DFFrameInput { demo_count: 3, ..input(e, 64, 64, 1.0) });
            assert!(!f2.is_null());
            df_frame_free(f2);
            df_frame_free(f);
            df_bake_free(b);
            df_events_free(e);
            df_config_free(c);
        }
    }

    #[test]
    fn motion_crosses_and_calm_reaches_the_frame() {
        let json = std::ffi::CString::new(r#"{"scene":"galaxy","reduceMotion":"still"}"#).unwrap();
        unsafe {
            let c = df_config_new(json.as_ptr());
            assert_eq!(df_motion(c, false), DFMotion { rate: 1.0, calm: false, still: false });
            assert_eq!(df_motion(c, true), DFMotion { rate: deepfield_core::motion::CALM_RATE, calm: true, still: true });
            assert_eq!(df_motion(std::ptr::null(), true), DFMotion { rate: 1.0, calm: false, still: false });
            // calm turns the twinkles off in the frame's parameters
            let e = df_events_new(1, true);
            let b = df_bake(c, 64, 64);
            let twinkle = |calm: bool| {
                let f = df_frame(c, b, &DFFrameInput { calm, ..input(e, 64, 64, 1.0) });
                let p = df_frame_buffer(f, FrameBuffer::Frame as u32);
                let v = (*p.data.cast::<deepfield_core::gpu_types::FrameParams>()).twinkle;
                df_frame_free(f);
                v
            };
            assert_eq!((twinkle(false), twinkle(true)), (1.0, 0.0));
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
            let scene = |lapse: f64| {
                let i = DFFrameInput { demo_ids: ids.as_ptr(), demo_starts: starts.as_ptr(), demo_count: 1,
                                       earth_time_lapse: lapse, ..input(e, 800, 400, 12.0) };
                let f = df_frame(c, b, &i);
                let demo = [(1, 10.0)].into_iter().collect();
                let direct = frame::frame(&*c, &*b, &frame::FrameInput {
                    elapsed: 12.0, clock_base: 0.0, width: 800, height: 400, events: &*e, demo: &demo, orbit_time: None,
                    bloom_on: false, wall_clock: 1.7e9, earth_time_lapse: lapse, calm: false,
                });
                let got = df_frame_buffer(f, FrameBuffer::Scene as u32);
                assert_eq!(got.size, std::mem::size_of::<SceneParamsGpu>());
                let got = std::slice::from_raw_parts(got.data.cast::<u8>(), got.size).to_vec();
                assert_eq!(got, bytemuck::bytes_of(&direct.scene));
                let sky = df_frame_buffer(f, FrameBuffer::SkyPlanets as u32);
                assert_eq!(sky.size, direct.sky_planets.len() * std::mem::size_of::<SkyPlanetGpu>());
                df_frame_free(f);
                got
            };
            // the time-lapse moves the frozen moment on: the sun is elsewhere 12 scene seconds in
            assert_ne!(scene(0.0), scene(600.0));
            let frozen = (*c).earth_frozen_time;
            assert_eq!(df_live_earth_date(c, 12.0, 1.7e9, 600.0), frozen + 7200.0);

            df_bake_free(b);
            df_events_free(e);
            df_config_free(c);
        }
    }
}
