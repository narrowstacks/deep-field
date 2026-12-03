//! Live Earth's data for the Mac: the live feeds (deepfield_core::live_earth_feeds), the star map,
//! and the cloud history store (deepfield_core::cloud_history::store), which fetches, caches and
//! retries the past clouds through the Mac's HTTP client and hands back the bytes to upload.

use std::collections::VecDeque;
use std::ffi::{c_char, c_void, CString};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use deepfield_core::cloud_history::store::{self, Change, Fetch, FetchError, Layer, SystemClock};
use deepfield_core::cloud_history::{self as ch, Source};
use glam::DVec3;
use serde_json::json;

use crate::guard::{guard, guard_or};
use crate::{arg, out};

/// Bytes the caller owns, freed with df_buffer_free; empty (NULL, 0) for none.
#[repr(C)]
pub struct DFBuffer {
    pub data: *mut u8,
    pub size: usize,
}

fn buffer(v: Option<Vec<u8>>) -> DFBuffer {
    match v {
        Some(v) if !v.is_empty() => {
            let b = v.into_boxed_slice();
            let size = b.len();
            DFBuffer { data: Box::into_raw(b).cast(), size }
        }
        _ => DFBuffer { data: std::ptr::null_mut(), size: 0 },
    }
}

/// # Safety
/// `b` came from this library and is freed once.
#[no_mangle]
pub unsafe extern "C" fn df_buffer_free(b: DFBuffer) {
    guard("df_buffer_free", || {
        if !b.data.is_null() {
            drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(b.data, b.size)));
        }
    })
}

/// The live feed at `feed` (0 clouds, 1 aurora) as JSON {"url", "file_name", "fallback_name",
/// "refresh_seconds", "max_bytes"}; NULL for another index.
#[no_mangle]
pub extern "C" fn df_live_earth_feed(feed: i32) -> *mut c_char {
    guard("df_live_earth_feed", || {
        out(deepfield_core::live_earth_feeds::Feed::from_index(feed).map(|f| {
            json!({ "url": f.url(), "file_name": f.file_name(), "fallback_name": f.fallback_name(),
                    "refresh_seconds": f.refresh_seconds(), "max_bytes": f.max_bytes() })
            .to_string()
        }))
    })
}

/// The star map's width; it's half as tall.
#[no_mangle]
pub extern "C" fn df_star_map_width() -> usize {
    guard_or("df_star_map_width", deepfield_core::star_map::STAR_MAP_WIDTH, || deepfield_core::star_map::STAR_MAP_WIDTH)
}

/// The star catalog (Resources/Earth/stars.bin) as the RGBA star map, 4096x2048; empty if it's
/// too short to hold a star.
///
/// # Safety
/// `data` holds `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn df_star_map(data: *const u8, size: usize) -> DFBuffer {
    guard("df_star_map", || {
        if data.is_null() {
            return buffer(None);
        }
        buffer(deepfield_core::star_map::star_pixels(std::slice::from_raw_parts(data, size)))
    })
}

/// NOAA's OVATION aurora JSON as the 360x181 gray grid the shader reads; empty if it isn't one.
///
/// # Safety
/// `data` holds `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn df_aurora_grid(data: *const u8, size: usize) -> DFBuffer {
    guard("df_aurora_grid", || {
        if data.is_null() {
            return buffer(None);
        }
        buffer(deepfield_core::live_earth_feeds::aurora_grid(std::slice::from_raw_parts(data, size)))
    })
}

/// Whether an image of this size may be decoded (see download_limits::image_size_ok).
#[no_mangle]
pub extern "C" fn df_image_size_ok(width: u32, height: u32) -> bool {
    guard_or("df_image_size_ok", false, || deepfield_core::download_limits::image_size_ok(width, height))
}

// MARK: the cloud history store

/// The map's size in pixels, so callers needn't keep a copy of it. Each out pointer may be NULL.
///
/// # Safety
/// The out pointers are NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn df_clouds_map_size(width: *mut usize, height: *mut usize) {
    guard("df_clouds_map_size", || write_size(width, height, ch::MAP_WIDTH, ch::MAP_HEIGHT))
}

/// The flow's size in vectors, each two float32s. Each out pointer may be NULL.
///
/// # Safety
/// The out pointers are NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn df_clouds_flow_size(width: *mut usize, height: *mut usize) {
    guard("df_clouds_flow_size", || write_size(width, height, ch::FLOW_WIDTH, ch::FLOW_HEIGHT))
}

unsafe fn write_size(width: *mut usize, height: *mut usize, w: usize, h: usize) {
    if !width.is_null() {
        *width = w;
    }
    if !height.is_null() {
        *height = h;
    }
}

/// The app's HTTP client for the store (see the header).
#[repr(C)]
pub struct DFFetch {
    pub ctx: *mut c_void,
    pub get: extern "C" fn(ctx: *mut c_void, url: *const c_char, max_bytes: usize, timeout: f64, body: *mut c_void,
                           put: extern "C" fn(body: *mut c_void, data: *const u8, size: usize)) -> i32,
    pub release: extern "C" fn(ctx: *mut c_void),
}

/// `DFFetch` as the store's Fetch. It lives as long as the store's workers, which may outlast the
/// handle, so `ctx` is released only when the last of them is done.
struct CFetch(DFFetch);

// the header asks for callbacks that work from any thread
unsafe impl Send for CFetch {}
unsafe impl Sync for CFetch {}

impl Fetch for CFetch {
    fn get(&self, url: &str, max_bytes: usize, timeout: f64) -> Result<Vec<u8>, FetchError> {
        let Ok(c_url) = CString::new(url) else { return Err(FetchError::Failed("an address with a NUL in it".into())) };
        let mut body: Vec<u8> = Vec::new();
        let status = (self.0.get)(self.0.ctx, c_url.as_ptr(), max_bytes, timeout, (&mut body as *mut Vec<u8>).cast(), put_body);
        match status {
            0 if body.len() > max_bytes => Err(FetchError::TooLarge(max_bytes)),
            0 => Ok(body),
            1 => Err(FetchError::TooLarge(max_bytes)),
            _ if body.is_empty() => Err(FetchError::Failed("the request failed".into())),
            _ => Err(FetchError::Failed(String::from_utf8_lossy(&body).into_owned())),
        }
    }
}

impl Drop for CFetch {
    fn drop(&mut self) {
        (self.0.release)(self.0.ctx);
    }
}

/// The `put` a fetch hands its answer to: appends the bytes to the body being read.
extern "C" fn put_body(body: *mut c_void, data: *const u8, size: usize) {
    if body.is_null() || data.is_null() {
        return;
    }
    unsafe { (*body.cast::<Vec<u8>>()).extend_from_slice(std::slice::from_raw_parts(data, size)) }
}

/// A store and the changes it gave that the caller hasn't taken yet.
pub struct CloudStore {
    store: store::CloudStore,
    changes: Mutex<VecDeque<Change>>,
}

/// Names a texture the store hands out (see `store::Frame`).
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct DFCloudFrame {
    pub layer: i32,
    pub source: i32,
    pub t: i64,
}

impl From<store::Frame> for DFCloudFrame {
    fn from(f: store::Frame) -> Self {
        DFCloudFrame {
            layer: if f.layer == Layer::Map { 0 } else { 1 },
            source: if f.source == Source::Gibs { 0 } else { 1 },
            t: f.t,
        }
    }
}

/// What to draw for a moment (see `store::Moment`).
#[repr(C)]
#[derive(Default)]
pub struct DFCloudMoment {
    pub a: DFCloudFrame,
    pub b: DFCloudFrame,
    pub flow: DFCloudFrame,
    pub fraction: f32,
}

/// A store over the history folder `dir`, fetching through `fetch`. NULL for a NULL or non-UTF-8
/// `dir`; `fetch.release` is called either way, once nothing will call `fetch.get` again.
///
/// # Safety
/// `dir` is NULL or a NUL-terminated path; `fetch`'s callbacks work from any thread until
/// `release`.
#[no_mangle]
pub unsafe extern "C" fn df_cloud_store_open(dir: *const c_char, fetch: DFFetch) -> *mut CloudStore {
    guard("df_cloud_store_open", || {
        let fetch = Arc::new(CFetch(fetch));
        match arg(dir) {
            Some(d) => Box::into_raw(Box::new(CloudStore {
                store: store::CloudStore::open(PathBuf::from(d), fetch, Arc::new(SystemClock)),
                changes: Mutex::default(),
            })),
            None => std::ptr::null_mut(),
        }
    })
}

/// Whether `df_cloud_store_request` waits for downloads (command-line renders) or makes them in
/// the background (the app). Off at first.
///
/// # Safety
/// `s` is NULL or a live store.
#[no_mangle]
pub unsafe extern "C" fn df_cloud_store_set_wait(s: *const CloudStore, wait: bool) {
    guard("df_cloud_store_set_wait", || {
        if let Some(s) = s.as_ref() {
            s.store.set_wait(wait);
        }
    })
}

/// The frames for `date` (Unix seconds) seen from above the unit vector `home` at `distance` Earth
/// radii at wall-clock `now`, into `out`; false when the moment is too recent for past clouds or
/// its frames are still coming (and for a NULL store or `out`). Apply every change
/// `df_cloud_store_change` gives after this call, in order, and the three frames named are loaded.
///
/// # Safety
/// `s` is NULL or a live store; `out` is NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn df_cloud_store_request(s: *const CloudStore, date: f64, home_x: f64, home_y: f64, home_z: f64,
                                                distance: f64, now: f64, out: *mut DFCloudMoment) -> bool {
    guard("df_cloud_store_request", || {
        let Some(s) = s.as_ref() else { return false };
        if out.is_null() {
            return false;
        }
        let Some(m) = s.store.request(date, DVec3::new(home_x, home_y, home_z), distance, now) else { return false };
        *out = DFCloudMoment { a: m.a.into(), b: m.b.into(), flow: m.flow.into(), fraction: m.fraction };
        true
    })
}

/// The next change to make to the caller's textures, in order: an upload (`bytes` set, freed with
/// df_buffer_free) or a drop (`bytes` empty) of `frame`. False when there are none left (and for
/// a NULL argument).
///
/// # Safety
/// `s` is NULL or a live store; `frame` and `bytes` are NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn df_cloud_store_change(s: *const CloudStore, frame: *mut DFCloudFrame, bytes: *mut DFBuffer) -> bool {
    guard("df_cloud_store_change", || {
        let Some(s) = s.as_ref() else { return false };
        if frame.is_null() || bytes.is_null() {
            return false;
        }
        let mut queue = s.changes.lock().unwrap();
        if queue.is_empty() {
            queue.extend(s.store.changes());
        }
        match queue.pop_front() {
            Some(Change::Upload(f, data)) => {
                *frame = f.into();
                *bytes = buffer(Some(data));
            }
            Some(Change::Drop(f)) => {
                *frame = f.into();
                *bytes = buffer(None);
            }
            None => return false,
        }
        true
    })
}

/// For an upload the caller couldn't make a texture from: `frame` no longer counts as loaded and
/// is handed out again after the usual wait for a failure. Nothing for a NULL store or a frame
/// with another layer or source.
///
/// # Safety
/// `s` is NULL or a live store.
#[no_mangle]
pub unsafe extern "C" fn df_cloud_store_forget(s: *const CloudStore, frame: DFCloudFrame) {
    guard("df_cloud_store_forget", || {
        let Some(s) = s.as_ref() else { return };
        let layer = match frame.layer {
            0 => Layer::Map,
            1 => Layer::Flow,
            _ => return,
        };
        let source = match frame.source {
            0 => Source::Gibs,
            1 => Source::Gridsat,
            _ => return,
        };
        s.store.forget(store::Frame { layer, source, t: frame.t });
    })
}

/// Fetches every frame and flow a span of `seconds` from `start` needs (`--prefetch-history`), as
/// JSON {"source", "ready", "pairs"}: the frame pairs ready of those the span has. NULL when the
/// span's start is too recent for past clouds (and for a NULL store).
///
/// # Safety
/// `s` is NULL or a live store.
#[no_mangle]
pub unsafe extern "C" fn df_cloud_store_prefetch(s: *const CloudStore, start: f64, seconds: f64, home_x: f64, home_y: f64,
                                                 home_z: f64, distance: f64, now: f64) -> *mut c_char {
    guard("df_cloud_store_prefetch", || {
        let Some(s) = s.as_ref() else { return std::ptr::null_mut() };
        let done = s.store.prefetch(start, seconds, DVec3::new(home_x, home_y, home_z), distance, now);
        out(done.map(|p| json!({ "source": p.source.raw(), "ready": p.ready, "pairs": p.pairs }).to_string()))
    })
}

/// # Safety
/// `s` is NULL or came from df_cloud_store_open, freed once.
#[no_mangle]
pub unsafe extern "C" fn df_cloud_store_free(s: *mut CloudStore) {
    guard("df_cloud_store_free", || {
        if !s.is_null() {
            drop(Box::from_raw(s));
        }
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[test]
    fn feeds_as_json() {
        let read = |i: i32| unsafe {
            let p = df_live_earth_feed(i);
            assert!(!p.is_null());
            let v: serde_json::Value = serde_json::from_str(std::ffi::CStr::from_ptr(p).to_str().unwrap()).unwrap();
            crate::df_string_free(p);
            v
        };
        let clouds = read(0);
        assert_eq!(clouds["url"], "https://clouds.matteason.co.uk/images/2048x1024/clouds.jpg");
        assert_eq!(clouds["file_name"], "clouds.jpg");
        assert_eq!(clouds["fallback_name"], "clouds-fallback.jpg");
        assert_eq!(clouds["refresh_seconds"], 10800);
        assert_eq!(clouds["max_bytes"], 8 << 20);
        let aurora = read(1);
        assert_eq!(aurora["file_name"], "aurora.png");
        assert_eq!(aurora["refresh_seconds"], 1200);
        assert!(df_live_earth_feed(2).is_null());
        assert!(df_live_earth_feed(-1).is_null());
    }

    #[test]
    fn map_and_flow_sizes_come_from_the_core() {
        let (mut w, mut h) = (0usize, 0usize);
        unsafe { df_clouds_map_size(&mut w, &mut h) };
        assert_eq!((w, h), (ch::MAP_WIDTH, ch::MAP_HEIGHT));
        unsafe { df_clouds_flow_size(&mut w, &mut h) };
        assert_eq!((w, h), (ch::FLOW_WIDTH, ch::FLOW_HEIGHT));
        unsafe {
            df_clouds_map_size(std::ptr::null_mut(), std::ptr::null_mut());
            df_clouds_flow_size(std::ptr::null_mut(), &mut h);
        }
    }

    fn is_empty(b: DFBuffer) -> bool {
        b.data.is_null() && b.size == 0
    }

    #[test]
    fn zero_length_and_null_inputs_are_empty() {
        let byte = [0u8; 1];
        unsafe {
            assert!(is_empty(df_star_map(byte.as_ptr(), 0)));
            assert!(is_empty(df_star_map(std::ptr::null(), 16)));
            assert!(is_empty(df_aurora_grid(byte.as_ptr(), 0)));
            assert!(is_empty(df_aurora_grid(std::ptr::null(), 16)));
        }
    }

    #[test]
    fn star_map_is_the_advertised_size() {
        let rec: Vec<u8> = [1.0f32, 0.2, 3.0, 0.6].iter().flat_map(|f| f.to_le_bytes()).collect();
        let b = unsafe { df_star_map(rec.as_ptr(), rec.len()) };
        let w = df_star_map_width();
        assert_eq!(b.size, w * (w / 2) * 4);
        unsafe { df_buffer_free(b) };
        let none = unsafe { df_star_map(rec.as_ptr(), 15) };
        assert!(none.data.is_null() && none.size == 0);
    }

    /// What a test's fetch saw: the addresses asked for, and whether it was released.
    #[derive(Default)]
    struct Seen {
        urls: Mutex<Vec<String>>,
        released: AtomicUsize,
        /// The status every fetch answers with, and the body it puts.
        status: i32,
        body: Vec<u8>,
    }

    extern "C" fn test_get(ctx: *mut c_void, url: *const c_char, _max: usize, _timeout: f64, body: *mut c_void,
                           put: extern "C" fn(body: *mut c_void, data: *const u8, size: usize)) -> i32 {
        let seen = unsafe { &*ctx.cast::<Seen>() };
        seen.urls.lock().unwrap().push(unsafe { std::ffi::CStr::from_ptr(url) }.to_string_lossy().into_owned());
        // in two parts, as a download arrives
        let (head, tail) = seen.body.split_at(seen.body.len() / 2);
        put(body, head.as_ptr(), head.len());
        put(body, tail.as_ptr(), tail.len());
        seen.status
    }

    extern "C" fn test_release(ctx: *mut c_void) {
        unsafe { &*ctx.cast::<Seen>() }.released.fetch_add(1, Ordering::SeqCst);
    }

    fn fetch(seen: &Seen) -> DFFetch {
        DFFetch { ctx: (seen as *const Seen).cast_mut().cast(), get: test_get, release: test_release }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("deepfield-ffi-clouds-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn open(dir: &std::path::Path, seen: &Seen) -> *mut CloudStore {
        let path = CString::new(dir.to_str().unwrap()).unwrap();
        let s = unsafe { df_cloud_store_open(path.as_ptr(), fetch(seen)) };
        assert!(!s.is_null());
        s
    }

    /// Takes every change the store has, as (frame, bytes length; 0 for a drop).
    fn changes(s: *const CloudStore) -> Vec<(i32, i32, i64, usize)> {
        let mut list = vec![];
        let mut frame = DFCloudFrame::default();
        let mut bytes = buffer(None);
        while unsafe { df_cloud_store_change(s, &mut frame, &mut bytes) } {
            list.push((frame.layer, frame.source, frame.t, bytes.size));
            unsafe { df_buffer_free(std::mem::replace(&mut bytes, buffer(None))) };
        }
        list
    }

    // the moments below are seen from above California (37 N, 120 W), which GIBS covers
    const NOW: f64 = 1_800_000_000.0;
    const HOME: (f64, f64, f64) = (-0.399_317, -0.691_637, 0.601_815);

    fn request(s: *const CloudStore, date: f64) -> Option<DFCloudMoment> {
        let mut m = DFCloudMoment::default();
        unsafe { df_cloud_store_request(s, date, HOME.0, HOME.1, HOME.2, 4.2, NOW, &mut m) }.then_some(m)
    }

    #[test]
    fn a_cached_moment_comes_through_the_c_interface() {
        let dir = temp_dir("cached");
        let step = Source::Gibs.step();
        let t0 = ((NOW - 5.0 * 86400.0) / step).floor() * step;
        let gray = vec![128u8; ch::MAP_WIDTH * ch::MAP_HEIGHT];
        let png = deepfield_core::png_codec::encode_gray(ch::MAP_WIDTH as u32, ch::MAP_HEIGHT as u32, &gray).unwrap();
        for t in [t0, t0 + step] {
            let path = dir.join(ch::file_name(Source::Gibs, t, true));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, &png).unwrap();
        }
        let flow = vec![0u8; ch::FLOW_WIDTH * ch::FLOW_HEIGHT * 8];
        std::fs::write(dir.join(ch::file_name(Source::Gibs, t0, false)), &flow).unwrap();

        let seen = Seen::default();
        let s = open(&dir, &seen);
        let m = request(s, t0 + step / 4.0).expect("the cached moment");
        assert_eq!((m.a.layer, m.a.source, m.a.t), (0, 0, t0 as i64));
        assert_eq!((m.b.layer, m.b.source, m.b.t), (0, 0, (t0 + step) as i64));
        assert_eq!((m.flow.layer, m.flow.source, m.flow.t), (1, 0, t0 as i64));
        assert_eq!(m.fraction, 0.25);
        let n = ch::MAP_WIDTH * ch::MAP_HEIGHT;
        assert_eq!(changes(s), [(0, 0, t0 as i64, n), (0, 0, (t0 + step) as i64, n), (1, 0, t0 as i64, flow.len())]);
        assert!(changes(s).is_empty(), "each change is given once");
        assert!(request(s, t0 + step / 4.0).is_some(), "still loaded");
        // a texture the caller couldn't make: no longer loaded, and left for a while
        unsafe { df_cloud_store_forget(s, m.b) };
        assert!(request(s, t0 + step / 4.0).is_none());
        assert!(changes(s).is_empty());
        unsafe { df_cloud_store_forget(s, DFCloudFrame { layer: 7, source: 0, t: 0 }) };
        assert!(seen.urls.lock().unwrap().is_empty(), "nothing fetched");
        unsafe { df_cloud_store_free(s) };
        assert_eq!(seen.released.load(Ordering::SeqCst), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_waiting_store_fetches_through_the_callback() {
        let dir = temp_dir("fetch");
        // the colormap is the first thing a GIBS map needs; an answer too large isn't asked again
        let seen = Seen { status: 1, body: b"too much".to_vec(), ..Seen::default() };
        let s = open(&dir, &seen);
        unsafe { df_cloud_store_set_wait(s, true) };
        assert!(request(s, NOW - 3600.0).is_none());
        assert!(seen.urls.lock().unwrap().is_empty(), "too recent: no source, nothing fetched");
        assert!(request(s, NOW - 5.0 * 86400.0).is_none());
        assert_eq!(*seen.urls.lock().unwrap(), [ch::GIBS_COLORMAP_URL]);
        assert!(changes(s).is_empty());
        unsafe { df_cloud_store_free(s) };
        assert_eq!(seen.released.load(Ordering::SeqCst), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_fetch_answer_becomes_the_body_or_the_reason() {
        let ok = Seen { status: 0, body: b"hello there".to_vec(), ..Seen::default() };
        let f = CFetch(fetch(&ok));
        assert_eq!(f.get("https://example.com/a", 64, 90.0).unwrap(), b"hello there");
        assert!(matches!(f.get("https://example.com/a", 4, 90.0), Err(FetchError::TooLarge(4))), "longer than allowed");
        assert!(matches!(f.get("https://exa\0mple.com", 64, 90.0), Err(FetchError::Failed(_))));
        drop(f);
        assert_eq!(ok.released.load(Ordering::SeqCst), 1);
        let failed = Seen { status: 2, body: b"503 Service Unavailable".to_vec(), ..Seen::default() };
        let f = CFetch(fetch(&failed));
        assert!(matches!(f.get("https://example.com/a", 64, 90.0), Err(FetchError::Failed(why)) if why == "503 Service Unavailable"));
    }

    #[test]
    fn store_calls_refuse_null() {
        let seen = Seen::default();
        let s = unsafe { df_cloud_store_open(std::ptr::null(), fetch(&seen)) };
        assert!(s.is_null());
        assert_eq!(seen.released.load(Ordering::SeqCst), 1, "released though no store was made");
        let mut frame = DFCloudFrame::default();
        let mut bytes = buffer(None);
        unsafe {
            df_cloud_store_set_wait(std::ptr::null(), true);
            df_cloud_store_forget(std::ptr::null(), frame);
            assert!(request(std::ptr::null(), NOW).is_none());
            assert!(!df_cloud_store_change(std::ptr::null(), &mut frame, &mut bytes));
            assert!(df_cloud_store_prefetch(std::ptr::null(), NOW, 600.0, HOME.0, HOME.1, HOME.2, 4.2, NOW).is_null());
            df_cloud_store_free(std::ptr::null_mut());
        }
        let dir = temp_dir("null");
        let s = open(&dir, &seen);
        unsafe {
            assert!(!df_cloud_store_request(s, NOW, HOME.0, HOME.1, HOME.2, 4.2, NOW, std::ptr::null_mut()));
            assert!(!df_cloud_store_change(s, std::ptr::null_mut(), &mut bytes));
            assert!(!df_cloud_store_change(s, &mut frame, std::ptr::null_mut()));
            df_cloud_store_free(s);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
