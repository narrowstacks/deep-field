//! Live Earth's live feeds for the Mac: the core's feed store (deepfield_core::live_earth_feeds),
//! which picks when to fetch the cloud map and aurora forecast through the Mac's HTTP client,
//! caches them and hands back the image files' bytes, which the Mac decodes with ImageIO.

use std::ffi::c_char;
use std::path::PathBuf;
use std::sync::Arc;

use deepfield_core::fetch::SystemClock;
use deepfield_core::live_earth_feeds::{Feed, FeedStore};

use crate::clouds::{buffer, CFetch, DFBuffer, DFFetch};
use crate::guard::guard;
use crate::{arg, out};

/// A store over the cache folder `dir`, with the bundled copies in `bundled_dir` (NULL when the
/// app can't find them), fetching through `fetch`. NULL for a NULL or non-UTF-8 `dir`;
/// `fetch.release` is called either way, once nothing will call `fetch.get` again.
///
/// # Safety
/// `dir` and `bundled_dir` are NULL or NUL-terminated paths; `fetch`'s callbacks work from any
/// thread until `release`.
#[no_mangle]
pub unsafe extern "C" fn df_feed_store_open(dir: *const c_char, bundled_dir: *const c_char, fetch: DFFetch) -> *mut FeedStore {
    guard("df_feed_store_open", || {
        let fetch = Arc::new(CFetch(fetch));
        match arg(dir) {
            Some(d) => Box::into_raw(Box::new(FeedStore::open(PathBuf::from(d), arg(bundled_dir).map(PathBuf::from), fetch,
                                                              Arc::new(SystemClock)))),
            None => std::ptr::null_mut(),
        }
    })
}

/// Whether the store may fetch (off for command-line renders) and read the cache (off for them
/// too, unless `--live-earth-cache`). Both on at first.
///
/// # Safety
/// `s` is NULL or a live store.
#[no_mangle]
pub unsafe extern "C" fn df_feed_store_set_options(s: *const FeedStore, network: bool, cache: bool) {
    guard("df_feed_store_set_options", || {
        if let Some(s) = s.as_ref() {
            s.set_network(network);
            s.set_cache(cache);
        }
    })
}

/// Feed `feed`'s (0 clouds, 1 aurora) new image file, freed with df_buffer_free, or the empty
/// buffer when there's none (and for a NULL store or another index); see `FeedStore::update`.
///
/// # Safety
/// `s` is NULL or a live store.
#[no_mangle]
pub unsafe extern "C" fn df_feed_store_update(s: *const FeedStore, feed: i32) -> DFBuffer {
    guard("df_feed_store_update", || {
        let (Some(s), Some(feed)) = (s.as_ref(), Feed::from_index(feed)) else { return buffer(None) };
        buffer(s.update(feed))
    })
}

/// After an image the caller couldn't make a texture from (see `FeedStore::reject`).
///
/// # Safety
/// `s` is NULL or a live store.
#[no_mangle]
pub unsafe extern "C" fn df_feed_store_reject(s: *const FeedStore, feed: i32) {
    guard("df_feed_store_reject", || {
        if let (Some(s), Some(feed)) = (s.as_ref(), Feed::from_index(feed)) {
            s.reject(feed);
        }
    })
}

/// Whether the feed's data has been fetched, with when (Unix seconds) into `fetched`; and whether
/// the last attempt to update it failed, into `failed`. Either out pointer may be NULL. False for
/// a NULL store or another index.
///
/// # Safety
/// `s` is NULL or a live store; the out pointers are NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn df_feed_store_status(s: *const FeedStore, feed: i32, fetched: *mut f64, failed: *mut bool) -> bool {
    guard("df_feed_store_status", || {
        let (Some(s), Some(feed)) = (s.as_ref(), Feed::from_index(feed)) else { return false };
        let (when, did_fail) = s.status(feed);
        if !failed.is_null() {
            *failed = did_fail;
        }
        match when {
            Some(t) => {
                if !fetched.is_null() {
                    *fetched = t;
                }
                true
            }
            None => false,
        }
    })
}

/// `--fetch-live-earth`: fetches the feed now and waits; the path it was saved to, or NULL when it
/// failed (and for a NULL store or another index).
///
/// # Safety
/// `s` is NULL or a live store.
#[no_mangle]
pub unsafe extern "C" fn df_feed_store_fetch(s: *const FeedStore, feed: i32) -> *mut c_char {
    guard("df_feed_store_fetch", || {
        let (Some(s), Some(feed)) = (s.as_ref(), Feed::from_index(feed)) else { return std::ptr::null_mut() };
        out(s.fetch(feed).ok().map(|p| p.to_string_lossy().into_owned()))
    })
}

/// # Safety
/// `s` is NULL or came from df_feed_store_open, freed once.
#[no_mangle]
pub unsafe extern "C" fn df_feed_store_free(s: *mut FeedStore) {
    guard("df_feed_store_free", || {
        if !s.is_null() {
            drop(Box::from_raw(s));
        }
    })
}

#[cfg(test)]
mod tests {
    use std::ffi::{CStr, CString};
    use std::sync::atomic::Ordering;

    use super::*;
    use crate::clouds::df_buffer_free;
    use crate::clouds::tests::{fetch, Seen};

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("deepfield-ffi-feeds-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn open(dir: &std::path::Path, bundled: Option<&std::path::Path>, seen: &Seen) -> *mut FeedStore {
        let path = CString::new(dir.to_str().unwrap()).unwrap();
        let bundled = bundled.map(|b| CString::new(b.to_str().unwrap()).unwrap());
        let s = unsafe { df_feed_store_open(path.as_ptr(), bundled.as_ref().map_or(std::ptr::null(), |b| b.as_ptr()), fetch(seen)) };
        assert!(!s.is_null());
        s
    }

    fn take(b: DFBuffer) -> Vec<u8> {
        let v = if b.data.is_null() { vec![] } else { unsafe { std::slice::from_raw_parts(b.data, b.size) }.to_vec() };
        unsafe { df_buffer_free(b) };
        v
    }

    /// The Earth maps folder in the repo, as the app finds it.
    fn earth() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../Resources/Earth")
    }

    #[test]
    fn the_bundled_copy_then_a_fetched_one_through_the_c_interface() {
        let dir = temp_dir("fetch");
        let coords: Vec<_> = (0..360).flat_map(|lon| (-90..=90).map(move |lat| serde_json::json!([lon, lat, 0.0]))).collect();
        let seen = Seen { status: 0, body: serde_json::json!({ "coordinates": coords }).to_string().into_bytes(), ..Seen::default() };
        let s = open(&dir, Some(&earth()), &seen);
        unsafe {
            df_feed_store_set_options(s, false, true);
            let bundled = take(df_feed_store_update(s, 1));
            assert_eq!(bundled, std::fs::read(earth().join("aurora-fallback.png")).unwrap());
            assert!(take(df_feed_store_update(s, 1)).is_empty(), "handed out once");
            let (mut when, mut failed) = (0.0, true);
            assert!(!df_feed_store_status(s, 1, &mut when, &mut failed), "nothing fetched yet");
            assert!(!failed);
            assert!(seen.urls.lock().unwrap().is_empty(), "the network is off");

            let path = df_feed_store_fetch(s, 1);
            assert!(!path.is_null());
            let saved = PathBuf::from(CStr::from_ptr(path).to_str().unwrap());
            crate::df_string_free(path);
            assert_eq!(saved, dir.join("aurora.png"));
            assert_eq!(*seen.urls.lock().unwrap(), [Feed::Aurora.url()]);
            assert_eq!(take(df_feed_store_update(s, 1)), std::fs::read(&saved).unwrap());
            assert!(df_feed_store_status(s, 1, &mut when, std::ptr::null_mut()));
            assert!(when > 1.7e9);
            df_feed_store_reject(s, 1);
            assert!(df_feed_store_status(s, 1, std::ptr::null_mut(), &mut failed) && failed, "a rejected fetch is a failed one");
            // the clouds' answer isn't a JPEG: nothing saved
            assert!(df_feed_store_fetch(s, 0).is_null());
            assert!(!dir.join("clouds.jpg").exists());
            df_feed_store_free(s);
        }
        assert_eq!(seen.released.load(Ordering::SeqCst), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn feed_calls_refuse_null_and_unknown_feeds() {
        let seen = Seen::default();
        let s = unsafe { df_feed_store_open(std::ptr::null(), std::ptr::null(), fetch(&seen)) };
        assert!(s.is_null());
        assert_eq!(seen.released.load(Ordering::SeqCst), 1, "released though no store was made");
        let (mut when, mut failed) = (0.0, false);
        unsafe {
            df_feed_store_set_options(std::ptr::null(), false, false);
            assert!(take(df_feed_store_update(std::ptr::null(), 0)).is_empty());
            df_feed_store_reject(std::ptr::null(), 0);
            assert!(!df_feed_store_status(std::ptr::null(), 0, &mut when, &mut failed));
            assert!(df_feed_store_fetch(std::ptr::null(), 0).is_null());
            df_feed_store_free(std::ptr::null_mut());
        }
        let dir = temp_dir("null");
        let s = open(&dir, None, &seen);
        unsafe {
            df_feed_store_set_options(s, false, true);
            for feed in [-1, 2] {
                assert!(take(df_feed_store_update(s, feed)).is_empty());
                df_feed_store_reject(s, feed);
                assert!(!df_feed_store_status(s, feed, &mut when, &mut failed));
                assert!(df_feed_store_fetch(s, feed).is_null());
            }
            assert!(take(df_feed_store_update(s, 0)).is_empty(), "no cache and no bundled copies");
            df_feed_store_free(s);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
