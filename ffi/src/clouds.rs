//! Live Earth's data for the Mac: the live feeds (deepfield_core::live_earth_feeds), the cloud
//! history (deepfield_core::cloud_history: which source a moment uses, where its frames are, and
//! turning downloaded bytes into the cached maps and flows) and the star map. The Mac downloads,
//! caches and uploads them itself, as the Windows renderer does.

use std::collections::HashMap;
use std::ffi::c_char;

use deepfield_core::cloud_history as ch;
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

/// The source for a moment (Unix seconds) seen from above the unit vector `home` at `distance`
/// Earth radii: 0 GIBS, 1 GridSat, -1 none (too recent; the live map stands in).
#[no_mangle]
pub extern "C" fn df_clouds_source(date: f64, home_x: f64, home_y: f64, home_z: f64, distance: f64, now: f64) -> i32 {
    guard("df_clouds_source", || {
        match ch::source(date, DVec3::new(home_x, home_y, home_z), distance, now) {
            Some(ch::Source::Gibs) => 0,
            Some(ch::Source::Gridsat) => 1,
            None => -1,
        }
    })
}

#[no_mangle]
pub extern "C" fn df_clouds_gridsat_url(t: f64) -> *mut c_char {
    guard("df_clouds_gridsat_url", || out(Some(ch::gridsat_url(t))))
}

/// Where the frame at `t` from `source` (0 GIBS, 1 GridSat) is cached, relative to the history
/// folder: its map (`map` true) or its flow to the next frame. NULL for another source.
#[no_mangle]
pub extern "C" fn df_clouds_file_name(source: i32, t: f64, map: bool) -> *mut c_char {
    guard("df_clouds_file_name", || {
        let source = match source {
            0 => ch::Source::Gibs,
            1 => ch::Source::Gridsat,
            _ => return std::ptr::null_mut(),
        };
        out(Some(ch::file_name(source, t, map)))
    })
}

/// GridSat's frame at `t`, downloaded from df_clouds_gridsat_url, as the stored gray map.
///
/// # Safety
/// `data` holds `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn df_clouds_gridsat_map(data: *const u8, size: usize, t: f64) -> DFBuffer {
    guard("df_clouds_gridsat_map", || {
        if data.is_null() {
            return buffer(None);
        }
        let bytes = std::slice::from_raw_parts(data, size);
        buffer(ch::gridsat_cover(bytes, t).map(ch::finish_map))
    })
}

/// The GIBS frames at `t`, as JSON [[url, subsatellite longitude]].
#[no_mangle]
pub extern "C" fn df_clouds_gibs_urls(t: f64) -> *mut c_char {
    guard("df_clouds_gibs_urls", || {
        let list: Vec<_> = ch::gibs_urls(t).into_iter().map(|(u, lon)| json!([u, lon])).collect();
        out(serde_json::to_string(&list).ok())
    })
}

#[no_mangle]
pub extern "C" fn df_clouds_colormap_url() -> *const c_char {
    guard("df_clouds_colormap_url", || {
        static URL: std::sync::OnceLock<std::ffi::CString> = std::sync::OnceLock::new();
        URL.get_or_init(|| std::ffi::CString::new(ch::GIBS_COLORMAP_URL).unwrap()).as_ptr()
    })
}

/// The most bytes a download may send: 0 a GridSat frame, 1 a GIBS frame, 2 the GIBS colormap.
/// 0 for another kind.
#[no_mangle]
pub extern "C" fn df_clouds_download_limit(kind: i32) -> usize {
    guard_or("df_clouds_download_limit", 0, || {
        use deepfield_core::download_limits as l;
        match kind {
            0 => l::GRIDSAT_MAX_BYTES,
            1 => l::GIBS_FRAME_MAX_BYTES,
            2 => l::COLORMAP_MAX_BYTES,
            _ => 0,
        }
    })
}

/// Whether an image of this size may be decoded (see download_limits::image_size_ok).
#[no_mangle]
pub extern "C" fn df_image_size_ok(width: u32, height: u32) -> bool {
    guard_or("df_image_size_ok", false, || deepfield_core::download_limits::image_size_ok(width, height))
}

/// Whether a cached history file's bytes (`size` of them) are whole: a map (`map` true, see
/// cloud_history::map_file_ok) or a flow (cloud_history::flow_file_ok). False for a NULL pointer,
/// which with any `size` is never read; a file that isn't whole is removed and made again.
///
/// # Safety
/// `data` is NULL or holds `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn df_clouds_cache_file_ok(data: *const u8, size: usize, map: bool) -> bool {
    guard_or("df_clouds_cache_file_ok", false, || {
        if data.is_null() {
            return false;
        }
        let bytes = std::slice::from_raw_parts(data, size);
        if map { ch::map_file_ok(bytes) } else { ch::flow_file_ok(bytes) }
    })
}

/// Keeps the history folder `dir` under cloud_history::CACHE_MAX_BYTES (see cloud_history::trim),
/// keeping frames from `keep_from` to `keep_to` (Unix seconds; NaN for none) whatever their age.
/// Returns how many files went; 0 for a NULL or non-UTF-8 `dir`.
///
/// # Safety
/// `dir` is NULL or a NUL-terminated path.
#[no_mangle]
pub unsafe extern "C" fn df_clouds_trim_cache(dir: *const c_char, keep_from: f64, keep_to: f64) -> usize {
    guard_or("df_clouds_trim_cache", 0, || match arg(dir) {
        Some(d) => {
            let keep = (keep_from.is_finite() && keep_to.is_finite()).then_some((keep_from, keep_to));
            ch::trim(std::path::Path::new(d), keep)
        }
        None => 0,
    })
}

/// Where a GIBS map's partial note lives, relative to the history folder (see
/// cloud_history::Partial).
#[no_mangle]
pub extern "C" fn df_clouds_partial_file_name(t: f64) -> *mut c_char {
    guard("df_clouds_partial_file_name", || out(Some(ch::partial_file_name(ch::Source::Gibs, t))))
}

/// The note for a GIBS map missing the satellites in `missing` (bit i for the i-th of
/// df_clouds_gibs_urls), fetched `tries` times. NULL when `missing` is 0: a complete map has no
/// note.
#[no_mangle]
pub extern "C" fn df_clouds_partial_note(missing: u32, tries: u32) -> *mut c_char {
    guard("df_clouds_partial_note", || out((missing != 0).then(|| ch::Partial { missing, tries }.to_text())))
}

/// Reads a saved note into `missing` and `tries`. False, leaving both untouched, for a NULL or
/// unreadable note or a NULL out pointer.
///
/// # Safety
/// `note` is NULL or a NUL-terminated string; `missing` and `tries` are NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn df_clouds_partial_read(note: *const c_char, missing: *mut u32, tries: *mut u32) -> bool {
    guard_or("df_clouds_partial_read", false, || {
        if missing.is_null() || tries.is_null() {
            return false;
        }
        match arg(note).and_then(ch::Partial::parse) {
            Some(p) => {
                *missing = p.missing;
                *tries = p.tries;
                true
            }
            None => false,
        }
    })
}

/// Seconds until a partial map is fetched again, given its note's age; negative when it has been
/// tried enough (and -1 on failure, so a failure never starts a fetch).
#[no_mangle]
pub extern "C" fn df_clouds_partial_retry_in(missing: u32, tries: u32, age_seconds: f64) -> f64 {
    guard_or("df_clouds_partial_retry_in", -1.0, || ch::Partial { missing, tries }.retry_in(age_seconds).unwrap_or(-1.0))
}

/// After fetching a partial map again with `missing_now` satellites not answering (`none_answered`
/// when none did): whether to replace the saved map, and the note to keep in `next_missing` and
/// `next_tries` (`next_missing` 0: the map is complete, remove the note). False, leaving both
/// untouched, for a NULL out pointer.
///
/// # Safety
/// `next_missing` and `next_tries` are NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn df_clouds_partial_retried(missing: u32, tries: u32, missing_now: u32, none_answered: bool,
                                                   next_missing: *mut u32, next_tries: *mut u32) -> bool {
    guard_or("df_clouds_partial_retried", false, || {
        if next_missing.is_null() || next_tries.is_null() {
            return false;
        }
        let (replace, note) = ch::Partial { missing, tries }.retried((!none_answered).then_some(missing_now));
        *next_missing = note.map_or(0, |n| n.missing);
        *next_tries = note.map_or(0, |n| n.tries);
        replace
    })
}

pub struct Colormap(HashMap<u32, f32>);

/// GIBS's colormap XML, read; NULL if it doesn't look like one (100 entries or fewer).
///
/// # Safety
/// `xml` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_clouds_colormap_new(xml: *const c_char) -> *mut Colormap {
    guard("df_clouds_colormap_new", || {
        match arg(xml).and_then(|x| ch::colormap(x.as_bytes())) {
            Some(m) => Box::into_raw(Box::new(Colormap(m))),
            None => std::ptr::null_mut(),
        }
    })
}

/// # Safety
/// `c` is NULL or came from df_clouds_colormap_new, freed once.
#[no_mangle]
pub unsafe extern "C" fn df_clouds_colormap_free(c: *mut Colormap) {
    guard("df_clouds_colormap_free", || {
        if !c.is_null() {
            drop(Box::from_raw(c));
        }
    })
}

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

/// The satellites' frames at `t` that downloaded (each RGBA, map size, with its subsatellite
/// longitude) as the stored gray map. Empty for none, for a NULL handle or pointer, or if
/// `frame_len` isn't a map's RGBA byte count (width * height * 4, `df_clouds_map_size`).
///
/// # Safety
/// `cmap` is NULL or live; `lons` and `frames` hold `count` items, each frame `frame_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn df_clouds_gibs_map(cmap: *const Colormap, t: f64, count: usize, lons: *const f64,
                                            frames: *const *const u8, frame_len: usize) -> DFBuffer {
    guard("df_clouds_gibs_map", || {
        let size = ch::MAP_WIDTH * ch::MAP_HEIGHT * 4;
        if cmap.is_null() || count == 0 || lons.is_null() || frames.is_null() || frame_len != size {
            return buffer(None);
        }
        let lons = std::slice::from_raw_parts(lons, count);
        let ptrs = std::slice::from_raw_parts(frames, count);
        if ptrs.iter().any(|p| p.is_null()) {
            return buffer(None);
        }
        let list: Vec<(f64, &[u8])> = lons.iter().zip(ptrs).map(|(&l, &p)| (l, std::slice::from_raw_parts(p, size))).collect();
        buffer(ch::gibs_cover(&list, &(*cmap).0, t).map(ch::finish_map))
    })
}

/// The motion from gray map `a` to `b` (both map size, `a_len` and `b_len` bytes), as the stored
/// flow: float32 pairs, little-endian, flow size. Empty for a NULL pointer or a length that isn't
/// the map's pixel count.
///
/// # Safety
/// `a` and `b` are NULL or hold `a_len` and `b_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn df_clouds_flow(a: *const u8, a_len: usize, b: *const u8, b_len: usize) -> DFBuffer {
    guard("df_clouds_flow", || {
        let n = ch::MAP_WIDTH * ch::MAP_HEIGHT;
        if a.is_null() || b.is_null() || a_len != n || b_len != n {
            return buffer(None);
        }
        let flow = ch::optical_flow(std::slice::from_raw_parts(a, n), std::slice::from_raw_parts(b, n));
        buffer(Some(flow.iter().flat_map(|v| v.to_le_bytes()).collect()))
    })
}

#[cfg(test)]
mod tests {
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
    fn flow_rejects_null_and_mismatched_lengths() {
        let n = ch::MAP_WIDTH * ch::MAP_HEIGHT;
        let map = vec![0u8; n];
        unsafe {
            assert!(is_empty(df_clouds_flow(std::ptr::null(), n, map.as_ptr(), n)));
            assert!(is_empty(df_clouds_flow(map.as_ptr(), n, std::ptr::null(), n)));
            assert!(is_empty(df_clouds_flow(map.as_ptr(), 0, map.as_ptr(), 0)));
            assert!(is_empty(df_clouds_flow(map.as_ptr(), n - 1, map.as_ptr(), n)));
            assert!(is_empty(df_clouds_flow(map.as_ptr(), n, map.as_ptr(), n + 1)));
            let ok = df_clouds_flow(map.as_ptr(), n, map.as_ptr(), n);
            assert_eq!(ok.size, ch::FLOW_WIDTH * ch::FLOW_HEIGHT * 8);
            df_buffer_free(ok);
        }
    }

    #[test]
    fn gibs_map_rejects_null_and_mismatched_lengths() {
        let size = ch::MAP_WIDTH * ch::MAP_HEIGHT * 4;
        let lons = [0.0f64];
        let frame = vec![0u8; size];
        let frames = [frame.as_ptr()];
        let null_frames = [std::ptr::null::<u8>()];
        unsafe {
            // every rejection below happens before the colormap is read, so a dangling handle is never used
            let c = std::ptr::NonNull::<Colormap>::dangling().as_ptr().cast_const();
            assert!(is_empty(df_clouds_gibs_map(std::ptr::null(), 0.0, 1, lons.as_ptr(), frames.as_ptr(), size)));
            assert!(is_empty(df_clouds_gibs_map(c, 0.0, 0, lons.as_ptr(), frames.as_ptr(), size)));
            assert!(is_empty(df_clouds_gibs_map(c, 0.0, 1, std::ptr::null(), frames.as_ptr(), size)));
            assert!(is_empty(df_clouds_gibs_map(c, 0.0, 1, lons.as_ptr(), std::ptr::null(), size)));
            assert!(is_empty(df_clouds_gibs_map(c, 0.0, 1, lons.as_ptr(), null_frames.as_ptr(), size)));
            assert!(is_empty(df_clouds_gibs_map(c, 0.0, 1, lons.as_ptr(), frames.as_ptr(), 0)));
            assert!(is_empty(df_clouds_gibs_map(c, 0.0, 1, lons.as_ptr(), frames.as_ptr(), size - 4)));
        }
    }

    #[test]
    fn zero_length_and_null_inputs_are_empty() {
        let byte = [0u8; 1];
        unsafe {
            assert!(is_empty(df_star_map(byte.as_ptr(), 0)));
            assert!(is_empty(df_star_map(std::ptr::null(), 16)));
            assert!(is_empty(df_aurora_grid(byte.as_ptr(), 0)));
            assert!(is_empty(df_aurora_grid(std::ptr::null(), 16)));
            assert!(is_empty(df_clouds_gridsat_map(byte.as_ptr(), 0, 0.0)));
            assert!(is_empty(df_clouds_gridsat_map(std::ptr::null(), 16, 0.0)));
        }
    }

    #[test]
    fn partial_notes_round_trip_and_decide_the_retry() {
        let p = df_clouds_partial_note(0b010, 3);
        let (mut missing, mut tries) = (0, 0);
        assert!(unsafe { df_clouds_partial_read(p, &mut missing, &mut tries) });
        assert_eq!((missing, tries), (0b010, 3));
        unsafe { crate::df_string_free(p) };
        assert_eq!(df_clouds_partial_retry_in(0b010, 3, 600.0), 3000.0);
        assert!(df_clouds_partial_retry_in(0b010, ch::PARTIAL_MAX_TRIES, 1e9) < 0.0);
        let (mut nm, mut nt) = (9, 9);
        assert!(unsafe { df_clouds_partial_retried(0b010, 3, 0, false, &mut nm, &mut nt) });
        assert_eq!((nm, nt), (0, 0));
        assert!(!unsafe { df_clouds_partial_retried(0b010, 3, 0, true, &mut nm, &mut nt) });
        assert_eq!((nm, nt), (0b010, 4));
    }

    #[test]
    fn cache_and_partial_calls_refuse_null_and_bad_input() {
        let (mut missing, mut tries) = (7u32, 7u32);
        let junk = std::ffi::CString::new("<html>").unwrap();
        let note = df_clouds_partial_note(0b001, 1);
        unsafe {
            assert!(!df_clouds_cache_file_ok(std::ptr::null(), 16, true));
            assert!(!df_clouds_cache_file_ok([0u8; 4].as_ptr(), 0, false));
            assert!(!df_clouds_cache_file_ok([0u8; 4].as_ptr(), 4, true));
            assert_eq!(df_clouds_trim_cache(std::ptr::null(), f64::NAN, f64::NAN), 0);
            assert!(!df_clouds_partial_read(std::ptr::null(), &mut missing, &mut tries));
            assert!(!df_clouds_partial_read(junk.as_ptr(), &mut missing, &mut tries));
            assert!(!df_clouds_partial_read(note, std::ptr::null_mut(), &mut tries));
            assert!(!df_clouds_partial_read(note, &mut missing, std::ptr::null_mut()));
            assert_eq!((missing, tries), (7, 7));
            assert!(!df_clouds_partial_retried(1, 1, 0, false, std::ptr::null_mut(), &mut tries));
            assert!(!df_clouds_partial_retried(1, 1, 0, false, &mut missing, std::ptr::null_mut()));
            assert_eq!((missing, tries), (7, 7));
            crate::df_string_free(note);
        }
        assert!(df_clouds_partial_note(0, 1).is_null());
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
}
