//! Live Earth's two live layers, the latest global cloud map and NOAA's aurora forecast, and the
//! store that keeps them (`FeedStore`). Each is fetched while the scene is showing and its layer is
//! on, saved to Live Earth's cache folder, and read back from there on later launches, so the scene
//! keeps its last clouds and aurora with no connection. Before the first fetch ever succeeds, a
//! copy bundled with the app stands in.
//!
//! Sources (both free, no key):
//! - clouds: https://clouds.matteason.co.uk, a global infrared cloud composite from geostationary
//!   weather satellites, refreshed every 3 hours (centered on 0 degrees, like our maps)
//! - aurora: NOAA SWPC's OVATION model, the chance of aurora overhead on a 1 degree grid for the
//!   next half hour or so, refreshed every few minutes
//!
//! An app gives the store its HTTP client (a `Fetch`) and its folders, and keeps only the texture:
//! it calls `update` on each frame the layer is on, and makes the texture from the image file's
//! bytes when there are new ones. The Mac reaches it through ffi/src/feeds.rs (df_feed_store_*).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::download_limits::image_size_ok;
use crate::fetch::{unix, Clock, Fetch};

/// Live Earth's two live layers: the latest global cloud map and NOAA's aurora forecast.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Feed {
    Clouds = 0,
    Aurora = 1,
}

pub const FEEDS: [Feed; 2] = [Feed::Clouds, Feed::Aurora];

impl Feed {
    pub fn from_index(i: i32) -> Option<Feed> {
        FEEDS.get(usize::try_from(i).ok()?).copied()
    }
    pub fn url(self) -> &'static str {
        match self {
            Feed::Clouds => "https://clouds.matteason.co.uk/images/2048x1024/clouds.jpg",
            Feed::Aurora => "https://services.swpc.noaa.gov/json/ovation_aurora_latest.json",
        }
    }
    /// The image kept on disk (the aurora's JSON is turned into an image first).
    pub fn file_name(self) -> &'static str {
        if self == Feed::Clouds { "clouds.jpg" } else { "aurora.png" }
    }
    /// The copy bundled in Resources/Earth that stands in before the first fetch succeeds.
    pub fn fallback_name(self) -> &'static str {
        if self == Feed::Clouds { "clouds-fallback.jpg" } else { "aurora-fallback.png" }
    }
    /// The most bytes the feed's answer may have (see `download_limits`).
    pub fn max_bytes(self) -> usize {
        if self == Feed::Clouds { crate::download_limits::CLOUDS_MAX_BYTES } else { crate::download_limits::AURORA_MAX_BYTES }
    }
    /// How often the source changes, so how often it's worth asking, in seconds.
    pub fn refresh_seconds(self) -> u64 {
        if self == Feed::Clouds { 3 * 3600 } else { 20 * 60 }
    }
    pub fn name(self) -> &'static str {
        if self == Feed::Clouds { "clouds" } else { "aurora" }
    }
}

/// NOAA's OVATION JSON as a 360x181 grid: column i is longitude i degrees east, row j latitude
/// 90 - j, value the percent chance of aurora overhead scaled to 0...255 (as in
/// make_earth_maps.py's aurora_fallback).
pub fn aurora_grid(data: &[u8]) -> Option<Vec<u8>> {
    let json: serde_json::Value = serde_json::from_slice(data).ok()?;
    let coords = json.get("coordinates")?.as_array()?;
    if coords.len() <= 1000 {
        return None;
    }
    let mut grid = vec![0u8; 360 * 181];
    for c in coords {
        let Some(c) = c.as_array() else { continue };
        if c.len() < 3 {
            continue;
        }
        let (Some(lon), Some(lat), Some(v)) = (c[0].as_f64(), c[1].as_f64(), c[2].as_f64()) else { continue };
        // Swift's rounded() rounds half away from zero, like Rust's round()
        let lon = ((lon.round() as i64) % 360 + 360) % 360;
        let lat = lat.round() as i64;
        if !(-90..=90).contains(&lat) {
            continue;
        }
        grid[((90 - lat) * 360 + lon) as usize] = (v * 2.55 + 0.5).max(0.0).min(255.0) as u8;
    }
    Some(grid)
}

// MARK: the store

/// How long after an attempt to wait before the next one, seconds: a minute after one that worked
/// (the source may be late with its next copy), ten after a failure.
const RETRY_WAIT: f64 = 60.0;
const FAILED_WAIT: f64 = 600.0;
/// How long a fetch may take, seconds.
const TIMEOUT: f64 = 60.0;

/// Where an image `update` handed out came from, so `reject` knows what to fall back to.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Origin {
    Cache,
    Bundled,
    /// Fetched just now, replacing data fetched at `before`.
    Fetched { before: Option<f64> },
}

/// One feed's state, shared by the caller and the fetch running in the background.
#[derive(Default)]
struct State {
    /// Whether `update` has read the cache (or the bundled copy) yet.
    loaded: bool,
    /// When the data on disk was fetched (Unix seconds); None while showing the bundled copy.
    fetched: Option<f64>,
    last_attempt: Option<f64>,
    in_flight: bool,
    failed: bool,
    /// An image file's bytes waiting for `update` to hand them out.
    ready: Option<(Vec<u8>, Origin)>,
    /// Where the last image handed out came from.
    given: Option<Origin>,
}

pub struct FeedStore {
    inner: Arc<Inner>,
    network: AtomicBool,
    cache: AtomicBool,
}

struct Inner {
    dir: PathBuf,
    bundled: Option<PathBuf>,
    fetch: Arc<dyn Fetch>,
    clock: Arc<dyn Clock>,
    states: Mutex<[State; 2]>,
}

impl FeedStore {
    /// A store over the cache folder `dir` (created when first written to), with the bundled
    /// copies in `bundled` (None when the app can't find them).
    pub fn open(dir: PathBuf, bundled: Option<PathBuf>, fetch: Arc<dyn Fetch>, clock: Arc<dyn Clock>) -> FeedStore {
        FeedStore {
            inner: Arc::new(Inner { dir, bundled, fetch, clock, states: Mutex::default() }),
            network: AtomicBool::new(true),
            cache: AtomicBool::new(true),
        }
    }

    /// Off for command-line renders, so a snapshot never reaches the network.
    pub fn set_network(&self, on: bool) {
        self.network.store(on, Ordering::Relaxed);
    }

    /// Off for command-line renders too (unless `--live-earth-cache`), so they read the bundled
    /// copies and come out the same every time. Takes effect at the first `update`.
    pub fn set_cache(&self, on: bool) {
        self.cache.store(on, Ordering::Relaxed);
    }

    pub fn dir(&self) -> &Path {
        &self.inner.dir
    }

    /// The feed's image file (a JPEG or PNG) when there is a new one to make the texture from:
    /// the first call gives the cached copy (or the bundled one), later ones a freshly fetched
    /// copy, each once. Also starts a fetch in the background when the data is out of date; what
    /// it gets comes from a later call.
    pub fn update(&self, feed: Feed) -> Option<Vec<u8>> {
        let inner = &self.inner;
        let now = inner.clock.now();
        let mut states = inner.states.lock().unwrap();
        let st = &mut states[feed as usize];
        // (a copy `fetch` got before the first call is newer than the cache)
        if !st.loaded && st.ready.is_none() {
            let path = inner.path(feed);
            let cached = if self.cache.load(Ordering::Relaxed) { std::fs::read(&path).ok().filter(|b| readable(b)) } else { None };
            match cached {
                Some(bytes) => {
                    st.fetched = modified(&path);
                    st.ready = Some((bytes, Origin::Cache));
                }
                None => st.ready = inner.bundled(feed),
            }
        }
        st.loaded = true;
        // a time more than a minute ahead was stamped before the clock was set back: taken as long
        // ago, so the feed isn't held off for the size of the jump
        let stale = st.fetched.is_none_or(|f| !(-60.0..=feed.refresh_seconds() as f64).contains(&(now - f)));
        let wait = if st.failed { FAILED_WAIT } else { RETRY_WAIT };
        let retry_ok = st.last_attempt.is_none_or(|t| !(0.0..=wait).contains(&(now - t)));
        if self.network.load(Ordering::Relaxed) && stale && retry_ok && !st.in_flight {
            st.in_flight = true;
            st.last_attempt = Some(now);
            let inner = inner.clone();
            std::thread::spawn(move || {
                let _ = inner.refresh(feed);
            });
        }
        let (bytes, origin) = st.ready.take()?;
        st.given = Some(origin);
        Some(bytes)
    }

    /// For an image `update` gave that the app couldn't make a texture from: a cached copy gives
    /// way to the bundled one (from the next `update`), and a fetched one counts as a failed fetch,
    /// tried again after the wait for a failure.
    pub fn reject(&self, feed: Feed) {
        let mut states = self.inner.states.lock().unwrap();
        let st = &mut states[feed as usize];
        match st.given.take() {
            // a fetched copy that arrived meanwhile is newer than either, so it stays
            Some(Origin::Cache) if !matches!(st.ready, Some((_, Origin::Fetched { .. }))) => {
                st.fetched = None;
                st.ready = self.inner.bundled(feed);
            }
            Some(Origin::Fetched { before }) => {
                st.fetched = before;
                st.failed = true;
            }
            Some(Origin::Cache | Origin::Bundled) | None => {}
        }
    }

    /// When the feed's data was fetched (Unix seconds; None for the bundled copy before the first
    /// fetch), and whether the last attempt to update it failed.
    pub fn status(&self, feed: Feed) -> (Option<f64>, bool) {
        let states = self.inner.states.lock().unwrap();
        let st = &states[feed as usize];
        (st.fetched.or_else(|| modified(&self.inner.path(feed))), st.failed)
    }

    /// `--fetch-live-earth`: fetches the feed now and waits; the file it was saved to, or why not.
    pub fn fetch(&self, feed: Feed) -> Result<PathBuf, String> {
        self.inner.states.lock().unwrap()[feed as usize].in_flight = true;
        self.inner.refresh(feed)
    }
}

impl Inner {
    fn path(&self, feed: Feed) -> PathBuf {
        self.dir.join(feed.file_name())
    }

    fn bundled(&self, feed: Feed) -> Option<(Vec<u8>, Origin)> {
        let bytes = std::fs::read(self.bundled.as_ref()?.join(feed.fallback_name())).ok()?;
        Some((bytes, Origin::Bundled))
    }

    /// Fetches a feed and saves it, for `update` to hand out.
    fn refresh(&self, feed: Feed) -> Result<PathBuf, String> {
        let saved = self.fetch.get(feed.url(), feed.max_bytes(), TIMEOUT).map_err(|e| e.to_string())
            .and_then(|data| self.save(feed, &data).ok_or_else(|| "bad data".to_string()));
        let now = self.clock.now();
        let mut states = self.states.lock().unwrap();
        let st = &mut states[feed as usize];
        st.in_flight = false;
        st.failed = saved.is_err();
        match saved {
            Ok(bytes) => {
                st.ready = Some((bytes, Origin::Fetched { before: st.fetched }));
                st.fetched = Some(now);
                Ok(self.path(feed))
            }
            Err(why) => {
                crate::log_warn!("couldn't update the Live Earth {} map: {why}", feed.name());
                Err(why)
            }
        }
    }

    /// Saves fetched data to the cache as an image, replacing the old one only when the new one
    /// is good; the file's bytes. Written through its own temporary file, so the app and a
    /// command-line fetch saving at once can't mix their files.
    fn save(&self, feed: Feed, data: &[u8]) -> Option<Vec<u8>> {
        let bytes = match feed {
            Feed::Clouds => {
                let (w, h) = image_size(data)?;
                if !image_size_ok(w, h) || w < 512 {
                    return None;
                }
                data.to_vec()
            }
            Feed::Aurora => crate::png_codec::encode_gray(360, 181, &aurora_grid(data)?)?,
        };
        crate::store::write_atomic_bytes(&self.path(feed), &bytes).ok()?;
        Some(bytes)
    }
}

fn modified(path: &Path) -> Option<f64> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok().map(unix)
}

/// Whether an image file's header gives a size the apps may decode. The pixels are decoded by the
/// app (the Mac with ImageIO, as it always has), which says so with `reject` when it can't.
fn readable(bytes: &[u8]) -> bool {
    image_size(bytes).is_some_and(|(w, h)| image_size_ok(w, h))
}

/// A PNG's or JPEG's width and height, read from its header.
fn image_size(b: &[u8]) -> Option<(u32, u32)> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        let be = |i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?));
        return (b.get(12..16)? == b"IHDR").then_some((be(16)?, be(20)?));
    }
    if !b.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    // the segments up to the frame header, which holds the size: SOF0 to SOF15, less DHT, JPG and
    // DAC, which share the range
    let mut i = 2;
    while i + 4 <= b.len() {
        if b[i] != 0xFF {
            return None;
        }
        let marker = b[i + 1];
        match marker {
            // a fill byte before a marker
            0xFF => i += 1,
            // markers with no length
            0x01 | 0xD0..=0xD7 => i += 2,
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                let s = b.get(i + 5..i + 9)?;
                return Some((u16::from_be_bytes([s[2], s[3]]) as u32, u16::from_be_bytes([s[0], s[1]]) as u32));
            }
            // the image data, with no frame header before it
            0xDA => return None,
            _ => i += 2 + u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feed_sources_and_files() {
        assert_eq!(Feed::from_index(0), Some(Feed::Clouds));
        assert_eq!(Feed::from_index(1), Some(Feed::Aurora));
        assert_eq!(Feed::from_index(2), None);
        assert_eq!(Feed::from_index(-1), None);
        assert_eq!(Feed::Clouds.url(), "https://clouds.matteason.co.uk/images/2048x1024/clouds.jpg");
        assert_eq!(Feed::Aurora.url(), "https://services.swpc.noaa.gov/json/ovation_aurora_latest.json");
        assert_eq!((Feed::Clouds.file_name(), Feed::Clouds.fallback_name()), ("clouds.jpg", "clouds-fallback.jpg"));
        assert_eq!((Feed::Aurora.file_name(), Feed::Aurora.fallback_name()), ("aurora.png", "aurora-fallback.png"));
        assert_eq!(Feed::Clouds.refresh_seconds(), 3 * 3600);
        assert_eq!(Feed::Aurora.refresh_seconds(), 20 * 60);
    }

    #[test]
    fn ovation_json_to_grid() {
        let mut coords = Vec::new();
        for lon in 0..360 {
            for lat in -90..=90 {
                let v = if lon == 10 && lat == 65 { 50.0 } else { 0.0 };
                coords.push(serde_json::json!([lon, lat, v]));
            }
        }
        let json = serde_json::json!({ "coordinates": coords }).to_string();
        let g = aurora_grid(json.as_bytes()).unwrap();
        // 50 * 2.55 + 0.5 is a hair under 128 in floating point, and truncates (as in Swift)
        assert_eq!(g[(90 - 65) * 360 + 10], 127);
        assert_eq!(g.iter().filter(|&&v| v > 0).count(), 1);
    }

    // MARK: the store

    use crate::fetch::{FetchError, SystemClock};
    use std::collections::HashMap;
    use std::time::{Duration, Instant};

    /// A fetch from a table of answers, counting the requests; anything not in it fails.
    #[derive(Default)]
    struct Table {
        answers: Mutex<HashMap<String, Vec<u8>>>,
        asked: Mutex<Vec<String>>,
    }

    impl Table {
        fn answer(&self, feed: Feed, body: Vec<u8>) {
            self.answers.lock().unwrap().insert(feed.url().to_string(), body);
        }
        fn asked(&self) -> usize {
            self.asked.lock().unwrap().len()
        }
    }

    impl Fetch for Table {
        fn get(&self, url: &str, _max_bytes: usize, timeout: f64) -> Result<Vec<u8>, FetchError> {
            assert_eq!(timeout, TIMEOUT);
            self.asked.lock().unwrap().push(url.to_string());
            self.answers.lock().unwrap().get(url).cloned().ok_or_else(|| FetchError::Failed("not in the table".into()))
        }
    }

    /// The real time plus an offset the test moves on (files keep their real modified times).
    #[derive(Default)]
    struct FakeClock {
        ahead: Mutex<f64>,
    }

    impl FakeClock {
        fn advance(&self, seconds: f64) {
            *self.ahead.lock().unwrap() += seconds;
        }
    }

    impl Clock for FakeClock {
        fn now(&self) -> f64 {
            SystemClock.now() + *self.ahead.lock().unwrap()
        }
        fn sleep(&self, seconds: f64) {
            self.advance(seconds);
        }
    }

    /// A JPEG's header up to its frame header (enough for the store, which leaves decoding to the
    /// app), after an APP0 segment as a real file has.
    fn jpeg(w: u16, h: u16) -> Vec<u8> {
        let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, b'J', b'F', 0xFF, 0xFF, 0xC0, 0, 11, 8];
        b.extend(h.to_be_bytes());
        b.extend(w.to_be_bytes());
        b.extend([1, 1, 0x11, 0, 0xFF, 0xD9]);
        b
    }

    fn ovation(bright: f64) -> Vec<u8> {
        let coords: Vec<_> = (0..360).flat_map(|lon| (-90..=90).map(move |lat| serde_json::json!([lon, lat, if lon == 10 && lat == 65 { bright } else { 0.0 }]))).collect();
        serde_json::json!({ "coordinates": coords }).to_string().into_bytes()
    }

    struct Setup {
        cache: PathBuf,
        bundled: PathBuf,
        table: Arc<Table>,
        clock: Arc<FakeClock>,
    }

    impl Setup {
        /// Empty cache and bundled folders under the system's temp folder (never the real cache),
        /// with bundled copies that say which they are.
        fn new(name: &str) -> Setup {
            let root = std::env::temp_dir().join(format!("deepfield-feeds-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let bundled = root.join("Earth");
            std::fs::create_dir_all(&bundled).unwrap();
            std::fs::write(bundled.join("clouds-fallback.jpg"), jpeg(2048, 1)).unwrap();
            std::fs::write(bundled.join("aurora-fallback.png"), crate::png_codec::encode_gray(360, 181, &[1; 360 * 181]).unwrap()).unwrap();
            Setup { cache: root.join("LiveEarth"), bundled, table: Arc::default(), clock: Arc::default() }
        }

        fn open(&self) -> FeedStore {
            FeedStore::open(self.cache.clone(), Some(self.bundled.clone()), self.table.clone(), self.clock.clone())
        }

        fn bundled(&self, feed: Feed) -> Vec<u8> {
            std::fs::read(self.bundled.join(feed.fallback_name())).unwrap()
        }

        fn cache(&self, feed: Feed, bytes: &[u8]) {
            std::fs::create_dir_all(&self.cache).unwrap();
            std::fs::write(self.cache.join(feed.file_name()), bytes).unwrap();
        }
    }

    impl Drop for Setup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(self.cache.parent().unwrap());
        }
    }

    /// Calls `update` until the background fetch's image arrives (or a few seconds pass).
    fn next_update(store: &FeedStore, feed: Feed) -> Option<Vec<u8>> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            if let Some(b) = store.update(feed) {
                return Some(b);
            }
            if !store.inner.states.lock().unwrap()[feed as usize].in_flight {
                return None;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }

    #[test]
    fn image_sizes_come_from_the_header() {
        assert_eq!(image_size(&jpeg(2048, 1024)), Some((2048, 1024)));
        let earth = Path::new(env!("CARGO_MANIFEST_DIR")).join("../Resources/Earth");
        assert_eq!(image_size(&std::fs::read(earth.join("clouds-fallback.jpg")).unwrap()), Some((2048, 1024)));
        assert_eq!(image_size(&std::fs::read(earth.join("aurora-fallback.png")).unwrap()), Some((360, 181)));
        // a forged header is read but not allowed
        assert_eq!(image_size(&jpeg(60000, 60000)), Some((60000, 60000)));
        assert!(!readable(&jpeg(60000, 60000)));
        assert!(readable(&jpeg(2048, 1024)));
        for junk in [&b""[..], b"GIF89a", &[0xFF, 0xD8], &[0xFF, 0xD8, 0xFF, 0xDA, 0, 2], &[0xFF, 0xD8, 0x00, 0x00, 0, 0], &[0xFF, 0xD8, 0xFF, 0xC0, 0, 11, 8]] {
            assert_eq!(image_size(junk), None, "{junk:?}");
        }
    }

    #[test]
    fn a_fresh_cache_is_handed_out_once_and_not_fetched_again() {
        let s = Setup::new("fresh");
        s.cache(Feed::Clouds, &jpeg(2048, 1024));
        let store = s.open();
        assert_eq!(store.update(Feed::Clouds), Some(jpeg(2048, 1024)));
        assert_eq!(store.update(Feed::Clouds), None, "handed out once");
        assert_eq!(s.table.asked(), 0, "the cache is under 3 hours old");
        let (fetched, failed) = store.status(Feed::Clouds);
        assert!((s.clock.now() - fetched.unwrap()).abs() < 60.0 && !failed);
        // three hours on, it is fetched again
        s.clock.advance(3.0 * 3600.0 + 1.0);
        s.table.answer(Feed::Clouds, jpeg(2048, 1000));
        assert_eq!(next_update(&store, Feed::Clouds), Some(jpeg(2048, 1000)));
        assert_eq!(s.table.asked(), 1);
        assert_eq!(std::fs::read(s.cache.join("clouds.jpg")).unwrap(), jpeg(2048, 1000));
        assert!((store.status(Feed::Clouds).0.unwrap() - s.clock.now()).abs() < 1.0);
    }

    #[test]
    fn with_no_cache_the_bundled_copy_shows_until_the_fetch_arrives() {
        let s = Setup::new("bundled");
        s.table.answer(Feed::Aurora, ovation(50.0));
        let store = s.open();
        assert_eq!(store.status(Feed::Aurora), (None, false));
        assert_eq!(store.update(Feed::Aurora), Some(s.bundled(Feed::Aurora)));
        let png = next_update(&store, Feed::Aurora).expect("the fetched aurora");
        // saved as the gray PNG both apps read, the bytes handed out
        assert_eq!(std::fs::read(s.cache.join("aurora.png")).unwrap(), png);
        let (w, h, px) = crate::png_codec::decode(&png, false).unwrap();
        assert_eq!((w, h, px[(90 - 65) * 360 + 10]), (360, 181, 127));
        assert!(store.status(Feed::Aurora).0.is_some());
        // a minute on it isn't stale yet: 20 minutes for the aurora
        s.clock.advance(61.0);
        assert_eq!(store.update(Feed::Aurora), None);
        assert_eq!(s.table.asked(), 1);
    }

    #[test]
    fn a_failed_fetch_keeps_the_old_map_and_waits_ten_minutes() {
        let s = Setup::new("failed");
        let store = s.open();
        assert_eq!(store.update(Feed::Clouds), Some(s.bundled(Feed::Clouds)));
        assert_eq!(next_update(&store, Feed::Clouds), None);
        assert_eq!(store.status(Feed::Clouds), (None, true));
        assert_eq!(s.table.asked(), 1);
        s.clock.advance(599.0);
        assert_eq!(store.update(Feed::Clouds), None);
        assert_eq!(s.table.asked(), 1, "not before ten minutes");
        // answers that aren't a usable map aren't saved: too narrow, not an image
        s.table.answer(Feed::Clouds, jpeg(256, 128));
        s.clock.advance(2.0);
        assert_eq!(next_update(&store, Feed::Clouds), None);
        assert_eq!(s.table.asked(), 2);
        assert!(store.status(Feed::Clouds).1);
        assert!(!s.cache.join("clouds.jpg").exists());
        s.table.answer(Feed::Aurora, b"{\"coordinates\": []}".to_vec());
        assert_eq!(store.fetch(Feed::Aurora), Err("bad data".into()));
        assert!(!s.cache.join("aurora.png").exists());
    }

    #[test]
    fn a_clock_set_back_doesnt_hold_off_the_next_fetch() {
        let s = Setup::new("clock");
        s.table.answer(Feed::Clouds, jpeg(2048, 1024));
        let store = s.open();
        store.update(Feed::Clouds);
        assert!(next_update(&store, Feed::Clouds).is_some());
        assert_eq!(s.table.asked(), 1);
        // a day back: the fetch and the attempt are now in the future
        s.clock.advance(-86400.0);
        assert!(next_update(&store, Feed::Clouds).is_some());
        assert_eq!(s.table.asked(), 2);
    }

    #[test]
    fn a_rejected_image_falls_back() {
        let s = Setup::new("reject");
        s.cache(Feed::Clouds, &jpeg(2048, 1024));
        let store = s.open();
        store.set_network(false);
        assert_eq!(store.update(Feed::Clouds), Some(jpeg(2048, 1024)));
        // the app couldn't decode the cached copy: the bundled one, and the data counts as unfetched
        store.reject(Feed::Clouds);
        assert_eq!(store.update(Feed::Clouds), Some(s.bundled(Feed::Clouds)));
        store.reject(Feed::Clouds);
        assert_eq!(store.update(Feed::Clouds), None, "nothing behind the bundled copy");
        assert_eq!(store.inner.states.lock().unwrap()[0].fetched, None);
        // a fetched one it couldn't decode is a failed fetch
        s.table.answer(Feed::Clouds, jpeg(2048, 1000));
        assert!(store.fetch(Feed::Clouds).is_ok());
        assert_eq!(store.update(Feed::Clouds), Some(jpeg(2048, 1000)));
        store.reject(Feed::Clouds);
        assert_eq!(store.inner.states.lock().unwrap()[0].fetched, None);
        assert!(store.status(Feed::Clouds).1);
    }

    #[test]
    fn rejecting_the_cache_keeps_a_fetched_copy_that_arrived_meanwhile() {
        let s = Setup::new("reject-race");
        s.cache(Feed::Clouds, &jpeg(2048, 1024));
        s.table.answer(Feed::Clouds, jpeg(2048, 1000));
        let store = s.open();
        store.set_network(false);
        assert_eq!(store.update(Feed::Clouds), Some(jpeg(2048, 1024)));
        // the fetch lands while the app is still decoding the cached copy, which then fails
        assert!(store.fetch(Feed::Clouds).is_ok());
        store.reject(Feed::Clouds);
        assert_eq!(store.update(Feed::Clouds), Some(jpeg(2048, 1000)), "the fetched copy, not the bundled one");
        assert!(store.status(Feed::Clouds).0.is_some());
        assert!(!store.status(Feed::Clouds).1);
    }

    #[test]
    fn command_line_renders_read_the_bundled_copies_and_never_fetch() {
        let s = Setup::new("offline");
        s.cache(Feed::Clouds, &jpeg(2048, 1024));
        s.cache(Feed::Aurora, b"not an image");
        let store = s.open();
        store.set_network(false);
        store.set_cache(false);
        assert_eq!(store.update(Feed::Clouds), Some(s.bundled(Feed::Clouds)));
        // with the cache on, one that doesn't read gives way to the bundled copy
        let cached = s.open();
        cached.set_network(false);
        assert_eq!(cached.update(Feed::Aurora), Some(s.bundled(Feed::Aurora)));
        assert_eq!(cached.update(Feed::Clouds), Some(jpeg(2048, 1024)));
        assert_eq!(s.table.asked(), 0);
    }
}
