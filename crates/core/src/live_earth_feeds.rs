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
//! it calls `update` on each frame the layer is on, makes the texture from the image file's bytes
//! when there are new ones, and answers each with `accept` or `reject`. A fetched copy replaces
//! the cached one only once accepted, so one the app can't decode never costs the good cache. The
//! Mac reaches it through crates/ffi/src/feeds.rs (df_feed_store_*).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::download_limits::image_size_ok;
use crate::fetch::{unix, Clock, Fetch};
use crate::store::Staged;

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
/// How many images handed out may wait for `accept` or `reject` at once; an older one is
/// forgotten (and a fetched one never saved).
const AWAITING: usize = 4;

/// An image file's bytes (a JPEG or PNG) to make a texture from, and the id to answer with:
/// `accept` once the texture is made, `reject` when it can't be.
#[derive(Debug, PartialEq)]
pub struct Image {
    pub id: u64,
    pub bytes: Vec<u8>,
}

/// Where an image came from, so `accept` and `reject` know what to do.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Origin {
    Cache,
    Bundled,
    /// Fetched just now, replacing data fetched at `before`.
    Fetched { before: Option<f64> },
}

/// An image waiting to be handed out, or handed out and waiting for the app's answer. A fetched
/// one's file is written beside the cache, and only renamed into place once the app accepts it.
struct Pending {
    id: u64,
    bytes: Option<Vec<u8>>,
    origin: Origin,
    staged: Option<Staged>,
}

impl Pending {
    fn fetched(&self) -> bool {
        matches!(self.origin, Origin::Fetched { .. })
    }
}

/// One feed's state, shared by the caller and the fetch running in the background.
#[derive(Default)]
struct State {
    /// Whether `update` has read the cache (or the bundled copy) yet.
    loaded: bool,
    /// When the data showing was fetched (Unix seconds); None while showing the bundled copy.
    fetched: Option<f64>,
    last_attempt: Option<f64>,
    in_flight: bool,
    failed: bool,
    /// An image waiting for `update` to hand it out.
    ready: Option<Pending>,
    /// Images handed out and not yet accepted or rejected, oldest first.
    given: Vec<Pending>,
    /// The newest image accepted, so one older answered late can't replace it (in the cache, or
    /// with the bundled copy).
    accepted: u64,
}

impl State {
    /// Whether newer data than image `id` has been accepted, or a fetched copy is waiting or
    /// handed out.
    fn superseded(&self, id: u64) -> bool {
        self.accepted > id || self.ready.iter().chain(&self.given).any(|p| p.id > id && p.fetched())
    }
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
    next_id: AtomicU64,
    /// Held per feed while an accepted copy is renamed into the cache, so two accepts can't
    /// finish out of order.
    saving: [Mutex<()>; 2],
}

impl FeedStore {
    /// A store over the cache folder `dir` (created when first written to), with the bundled
    /// copies in `bundled` (None when the app can't find them).
    pub fn open(dir: PathBuf, bundled: Option<PathBuf>, fetch: Arc<dyn Fetch>, clock: Arc<dyn Clock>) -> FeedStore {
        FeedStore {
            inner: Arc::new(Inner { dir, bundled, fetch, clock, states: Mutex::default(), next_id: AtomicU64::new(1),
                                 saving: Default::default() }),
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

    /// The feed's image when there is a new one to make the texture from: the first call gives
    /// the cached copy (or the bundled one), later ones a freshly fetched copy, each once. Also
    /// starts a fetch in the background when the data is out of date; what it gets comes from a
    /// later call. Answer each image with `accept` or `reject`; a fetched one reaches the cache
    /// only when accepted. Calling again before answering is fine: each answer names its image.
    pub fn update(&self, feed: Feed) -> Option<Image> {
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
                    st.ready = Some(inner.pending(bytes, Origin::Cache, None));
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
        let ready = st.ready.take()?;
        Some(st.give(ready))
    }

    /// For image `id`, made into a texture: a fetched copy is saved to the cache now (unless a
    /// newer one already was). The cache file now holding the image, or None when none does (the
    /// bundled copy, an id that isn't waiting for an answer, or a save that failed).
    pub fn accept(&self, feed: Feed, id: u64) -> Option<PathBuf> {
        let path = self.inner.path(feed);
        let mut states = self.inner.states.lock().unwrap();
        let st = &mut states[feed as usize];
        let i = st.given.iter().position(|p| p.id == id)?;
        let p = st.given.remove(i);
        let newest = id > st.accepted;
        st.accepted = st.accepted.max(id);
        match p.origin {
            Origin::Cache => Some(path),
            Origin::Bundled => None,
            Origin::Fetched { before } => {
                if !newest {
                    return None;
                }
                // renamed outside the states lock (on Windows a rename can wait for another
                // program to let go of the file), under the feed's saving lock, and only if no
                // newer copy was accepted meanwhile
                drop(states);
                let _saving = self.inner.saving[feed as usize].lock().unwrap();
                if self.inner.states.lock().unwrap()[feed as usize].accepted != id {
                    return None;
                }
                match p.staged?.commit() {
                    Ok(()) => Some(path),
                    Err(e) => {
                        crate::log_warn!("couldn't save the Live Earth {} map: {e}", feed.name());
                        // the cache still holds the older data, so it is fetched again as due for that
                        let mut states = self.inner.states.lock().unwrap();
                        let st = &mut states[feed as usize];
                        if st.accepted == id && !st.superseded(id) {
                            st.fetched = before;
                        }
                        None
                    }
                }
            }
        }
    }

    /// For image `id`, which the app couldn't make a texture from: a cached copy gives way to the
    /// bundled one (from the next `update`), and a fetched one counts as a failed fetch, tried again
    /// after the wait for a failure, and isn't saved. Newer data than the image stays.
    pub fn reject(&self, feed: Feed, id: u64) {
        let mut states = self.inner.states.lock().unwrap();
        let st = &mut states[feed as usize];
        let Some(i) = st.given.iter().position(|p| p.id == id) else { return };
        // dropping it removes a fetched copy's file
        let p = st.given.remove(i);
        if st.superseded(id) {
            return;
        }
        match p.origin {
            Origin::Cache => {
                st.fetched = None;
                st.ready = self.inner.bundled(feed);
            }
            Origin::Fetched { before } => {
                st.fetched = before;
                st.failed = true;
            }
            Origin::Bundled => {}
        }
    }

    /// When the feed's data was fetched (Unix seconds; None for the bundled copy before the first
    /// fetch), and whether the last attempt to update it failed.
    pub fn status(&self, feed: Feed) -> (Option<f64>, bool) {
        let states = self.inner.states.lock().unwrap();
        let st = &states[feed as usize];
        (st.fetched.or_else(|| modified(&self.inner.path(feed))), st.failed)
    }

    /// `--fetch-live-earth`: fetches the feed now and waits; the image, or why not. Like one from
    /// `update`, it is saved to the cache only once the caller has decoded it and calls `accept`.
    pub fn fetch(&self, feed: Feed) -> Result<Image, String> {
        self.inner.states.lock().unwrap()[feed as usize].in_flight = true;
        self.inner.refresh(feed)?;
        let mut states = self.inner.states.lock().unwrap();
        let st = &mut states[feed as usize];
        let ready = st.ready.take().ok_or_else(|| "handed out meanwhile".to_string())?;
        Ok(st.give(ready))
    }
}

impl State {
    /// Hands out an image, keeping it to answer for.
    fn give(&mut self, mut p: Pending) -> Image {
        let image = Image { id: p.id, bytes: p.bytes.take().unwrap_or_default() };
        self.given.push(p);
        if self.given.len() > AWAITING {
            self.given.remove(0);
        }
        image
    }
}

impl Inner {
    fn path(&self, feed: Feed) -> PathBuf {
        self.dir.join(feed.file_name())
    }

    fn pending(&self, bytes: Vec<u8>, origin: Origin, staged: Option<Staged>) -> Pending {
        Pending { id: self.next_id.fetch_add(1, Ordering::Relaxed), bytes: Some(bytes), origin, staged }
    }

    fn bundled(&self, feed: Feed) -> Option<Pending> {
        let bytes = std::fs::read(self.bundled.as_ref()?.join(feed.fallback_name())).ok()?;
        Some(self.pending(bytes, Origin::Bundled, None))
    }

    /// Fetches a feed and writes it beside the cache, for `update` to hand out.
    fn refresh(&self, feed: Feed) -> Result<(), String> {
        self.remove_leftovers(feed);
        let got = self.fetch.get(feed.url(), feed.max_bytes(), TIMEOUT).map_err(|e| e.to_string())
            .and_then(|data| image_file(feed, &data).ok_or_else(|| "bad data".to_string()))
            .and_then(|bytes| match Staged::write(&self.path(feed), &bytes) {
                Ok(staged) => Ok((bytes, staged)),
                Err(e) => Err(format!("couldn't write it: {e}")),
            });
        let now = self.clock.now();
        let mut states = self.states.lock().unwrap();
        let st = &mut states[feed as usize];
        st.in_flight = false;
        st.failed = got.is_err();
        match got {
            Ok((bytes, staged)) => {
                // one never handed out is replaced, and what it replaced is what this replaces
                let before = match st.ready.as_ref().map(|p| p.origin) {
                    Some(Origin::Fetched { before }) => before,
                    _ => st.fetched,
                };
                st.ready = Some(self.pending(bytes, Origin::Fetched { before }, Some(staged)));
                st.fetched = Some(now);
                Ok(())
            }
            Err(why) => {
                crate::log_warn!("couldn't update the Live Earth {} map: {why}", feed.name());
                Err(why)
            }
        }
    }

    /// Removes the files of fetched copies another process never accepted before it quit. This
    /// process's own are never touched (one may be waiting or handed out for any length of time,
    /// and the rest are removed as they're dropped), and another's only once an hour old, since a
    /// younger one may still be waiting for its decode.
    fn remove_leftovers(&self, feed: Feed) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else { return };
        let prefix = format!(".{}.", feed.file_name());
        let ours = format!("{prefix}{}-", std::process::id());
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !name.starts_with(&prefix) || !name.ends_with(".tmp") || name.starts_with(&ours) {
                continue;
            }
            let old = entry.metadata().and_then(|m| m.modified()).ok()
                .and_then(|m| m.elapsed().ok()).is_some_and(|age| age.as_secs() > 3600);
            if old {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// Whether a JPEG's end marker is in its last few bytes (a server may pad the file after it).
fn jpeg_ends(data: &[u8]) -> bool {
    data[data.len().saturating_sub(32)..].windows(2).any(|w| w == [0xFF, 0xD9])
}

/// Fetched data as the image file the cache keeps, when it looks like a usable one: the cloud
/// map's JPEG as it came (its header and ending checked; the app decodes the pixels, and answers
/// with `accept` or `reject`), or the aurora's JSON drawn as a gray PNG. The ending is checked
/// here because ImageIO decodes a JPEG cut short without complaint, filling in the missing rows.
fn image_file(feed: Feed, data: &[u8]) -> Option<Vec<u8>> {
    match feed {
        Feed::Clouds => {
            let (w, h) = image_size(data)?;
            (image_size_ok(w, h) && w >= 512 && jpeg_ends(data)).then(|| data.to_vec())
        }
        Feed::Aurora => crate::png_codec::encode_gray(360, 181, &aurora_grid(data)?),
    }
}

fn modified(path: &Path) -> Option<f64> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok().map(unix)
}

/// Whether an image file's header gives a size the apps may decode. The pixels are decoded by the
/// app (the Mac with ImageIO, as it always has), which answers with `accept` or `reject`.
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
    fn next_update(store: &FeedStore, feed: Feed) -> Option<Image> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            if let Some(image) = store.update(feed) {
                return Some(image);
            }
            if !store.inner.states.lock().unwrap()[feed as usize].in_flight {
                return None;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }

    fn bytes(image: Option<Image>) -> Option<Vec<u8>> {
        image.map(|i| i.bytes)
    }

    /// The files in the cache folder, temporary ones included.
    fn files(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
        names.sort();
        names
    }

    #[test]
    fn image_sizes_come_from_the_header() {
        assert_eq!(image_size(&jpeg(2048, 1024)), Some((2048, 1024)));
        let earth = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Resources/Earth");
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
        let cached = store.update(Feed::Clouds).unwrap();
        assert_eq!(cached.bytes, jpeg(2048, 1024));
        assert_eq!(store.accept(Feed::Clouds, cached.id), Some(s.cache.join("clouds.jpg")));
        assert_eq!(store.update(Feed::Clouds), None, "handed out once");
        assert_eq!(s.table.asked(), 0, "the cache is under 3 hours old");
        let (fetched, failed) = store.status(Feed::Clouds);
        assert!((s.clock.now() - fetched.unwrap()).abs() < 60.0 && !failed);
        // three hours on, it is fetched again, and saved once the app has made its texture
        s.clock.advance(3.0 * 3600.0 + 1.0);
        s.table.answer(Feed::Clouds, jpeg(2048, 1000));
        let fresh = next_update(&store, Feed::Clouds).unwrap();
        assert_eq!(fresh.bytes, jpeg(2048, 1000));
        assert_eq!(s.table.asked(), 1);
        assert_eq!(std::fs::read(s.cache.join("clouds.jpg")).unwrap(), jpeg(2048, 1024), "not saved before it's accepted");
        assert_eq!(store.accept(Feed::Clouds, fresh.id), Some(s.cache.join("clouds.jpg")));
        assert_eq!(std::fs::read(s.cache.join("clouds.jpg")).unwrap(), jpeg(2048, 1000));
        assert_eq!(files(&s.cache), ["clouds.jpg"], "no temporary file left");
        assert!((store.status(Feed::Clouds).0.unwrap() - s.clock.now()).abs() < 1.0);
        assert_eq!(store.accept(Feed::Clouds, fresh.id), None, "answered once");
    }

    #[test]
    fn with_no_cache_the_bundled_copy_shows_until_the_fetch_arrives() {
        let s = Setup::new("bundled");
        s.table.answer(Feed::Aurora, ovation(50.0));
        let store = s.open();
        assert_eq!(store.status(Feed::Aurora), (None, false));
        let bundled = store.update(Feed::Aurora).unwrap();
        assert_eq!(bundled.bytes, s.bundled(Feed::Aurora));
        assert_eq!(store.accept(Feed::Aurora, bundled.id), None, "not in the cache");
        let png = next_update(&store, Feed::Aurora).expect("the fetched aurora");
        assert!(store.accept(Feed::Aurora, png.id).is_some());
        // saved as the gray PNG both apps read, the bytes handed out
        assert_eq!(std::fs::read(s.cache.join("aurora.png")).unwrap(), png.bytes);
        let (w, h, px) = crate::png_codec::decode(&png.bytes, false).unwrap();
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
        assert_eq!(bytes(store.update(Feed::Clouds)), Some(s.bundled(Feed::Clouds)));
        assert_eq!(next_update(&store, Feed::Clouds), None);
        assert_eq!(store.status(Feed::Clouds), (None, true));
        assert_eq!(s.table.asked(), 1);
        s.clock.advance(599.0);
        assert_eq!(store.update(Feed::Clouds), None);
        assert_eq!(s.table.asked(), 1, "not before ten minutes");
        // answers that aren't a usable map aren't handed out: too narrow, not an image
        s.table.answer(Feed::Clouds, jpeg(256, 128));
        s.clock.advance(2.0);
        assert_eq!(next_update(&store, Feed::Clouds), None);
        assert_eq!(s.table.asked(), 2);
        assert!(store.status(Feed::Clouds).1);
        assert!(!s.cache.join("clouds.jpg").exists());
        s.table.answer(Feed::Aurora, b"{\"coordinates\": []}".to_vec());
        assert_eq!(store.fetch(Feed::Aurora), Err("bad data".into()));
        assert_eq!(files(&s.cache), Vec::<String>::new());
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
        let cached = store.update(Feed::Clouds).unwrap();
        assert_eq!(cached.bytes, jpeg(2048, 1024));
        // the app couldn't decode the cached copy: the bundled one, and the data counts as unfetched
        store.reject(Feed::Clouds, cached.id);
        let bundled = store.update(Feed::Clouds).unwrap();
        assert_eq!(bundled.bytes, s.bundled(Feed::Clouds));
        store.reject(Feed::Clouds, bundled.id);
        assert_eq!(store.update(Feed::Clouds), None, "nothing behind the bundled copy");
        assert_eq!(store.inner.states.lock().unwrap()[0].fetched, None);
        // a fetched one it couldn't decode is a failed fetch
        s.table.answer(Feed::Clouds, jpeg(2048, 1000));
        let fetched = store.fetch(Feed::Clouds).unwrap();
        assert_eq!(fetched.bytes, jpeg(2048, 1000));
        store.reject(Feed::Clouds, fetched.id);
        assert_eq!(store.inner.states.lock().unwrap()[0].fetched, None);
        assert!(store.status(Feed::Clouds).1);
        // an answer for an image that isn't waiting for one changes nothing
        store.reject(Feed::Clouds, cached.id);
        store.reject(Feed::Clouds, 999);
        assert_eq!(store.update(Feed::Clouds), None);
    }

    #[test]
    fn a_fetched_map_the_app_cant_decode_never_replaces_the_cache() {
        let s = Setup::new("undecodable");
        s.cache(Feed::Clouds, &jpeg(2048, 1024));
        // a JPEG's header and ending around no image data: it passes the store's checks, and the
        // app's decode fails
        let bad = jpeg(2048, 1000);
        s.table.answer(Feed::Clouds, bad.clone());
        let store = s.open();
        let cached = store.update(Feed::Clouds).unwrap();
        assert!(store.accept(Feed::Clouds, cached.id).is_some());
        s.clock.advance(3.0 * 3600.0 + 1.0);
        let fetched = next_update(&store, Feed::Clouds).unwrap();
        assert_eq!(fetched.bytes, bad);
        store.reject(Feed::Clouds, fetched.id);
        assert_eq!(std::fs::read(s.cache.join("clouds.jpg")).unwrap(), jpeg(2048, 1024));
        assert_eq!(files(&s.cache), ["clouds.jpg"], "its temporary file removed");
        assert!(store.status(Feed::Clouds).1, "a failed fetch");
        // `--fetch-live-earth` the same: nothing saved until the caller has decoded it
        let fetched = store.fetch(Feed::Clouds).unwrap();
        assert_eq!(std::fs::read(s.cache.join("clouds.jpg")).unwrap(), jpeg(2048, 1024));
        store.reject(Feed::Clouds, fetched.id);
        assert_eq!(std::fs::read(s.cache.join("clouds.jpg")).unwrap(), jpeg(2048, 1024));
        assert_eq!(files(&s.cache), ["clouds.jpg"]);
        // so the next launch still starts from the good cache
        let next = s.open();
        next.set_network(false);
        assert_eq!(bytes(next.update(Feed::Clouds)), Some(jpeg(2048, 1024)));
    }

    #[test]
    fn a_fetched_copy_waiting_over_an_hour_is_still_saved_when_accepted() {
        let s = Setup::new("long-wait");
        s.table.answer(Feed::Clouds, jpeg(2048, 1000));
        let store = s.open();
        let image = store.fetch(Feed::Clouds).unwrap();
        // the layer was off for a while, and its file looks old; the next fetch leaves it alone
        for f in files(&s.cache) {
            crate::store::tests::set_mtime(&s.cache.join(f), std::time::SystemTime::now() - Duration::from_secs(7200));
        }
        let _ = store.inner.refresh(Feed::Clouds);
        assert_eq!(store.accept(Feed::Clouds, image.id), Some(s.cache.join("clouds.jpg")));
        assert_eq!(std::fs::read(s.cache.join("clouds.jpg")).unwrap(), jpeg(2048, 1000));
    }

    #[test]
    fn a_copy_that_cant_be_saved_is_fetched_again_as_due_for_the_old_data() {
        let s = Setup::new("unsaved");
        s.table.answer(Feed::Clouds, jpeg(2048, 1000));
        // something in the cache file's place that a file can't be renamed over
        std::fs::create_dir_all(s.cache.join("clouds.jpg").join("in the way")).unwrap();
        let store = s.open();
        let image = store.fetch(Feed::Clouds).unwrap();
        assert!(store.status(Feed::Clouds).0.is_some());
        assert_eq!(store.accept(Feed::Clouds, image.id), None);
        assert_eq!(store.inner.states.lock().unwrap()[0].fetched, None, "stale again");
    }

    #[test]
    fn a_jpeg_may_be_padded_after_its_end_marker() {
        let mut padded = jpeg(2048, 1000);
        padded.extend([0; 16]);
        assert!(image_file(Feed::Clouds, &padded).is_some());
        assert!(image_file(Feed::Clouds, &jpeg(2048, 1000)[..20]).is_none());
    }

    #[test]
    fn a_cloud_map_cut_short_isnt_handed_out() {
        let s = Setup::new("truncated");
        // a whole header and then nothing: ImageIO would decode it, filling in the missing rows
        let truncated = jpeg(2048, 1000)[..20].to_vec();
        assert!(readable(&truncated));
        s.table.answer(Feed::Clouds, truncated);
        let store = s.open();
        assert_eq!(store.fetch(Feed::Clouds), Err("bad data".into()));
        assert_eq!(files(&s.cache), Vec::<String>::new());
    }

    #[test]
    fn answers_name_their_image_so_update_can_be_called_while_one_is_decoding() {
        let s = Setup::new("ids");
        s.cache(Feed::Clouds, &jpeg(2048, 1024));
        let store = s.open();
        store.set_network(false);
        let cached = store.update(Feed::Clouds).unwrap();
        // two fetches land while the cached copy is still decoding
        s.table.answer(Feed::Clouds, jpeg(2048, 1000));
        let first = store.fetch(Feed::Clouds).unwrap();
        s.table.answer(Feed::Clouds, jpeg(2048, 1001));
        let second = store.fetch(Feed::Clouds).unwrap();
        assert!(cached.id < first.id && first.id < second.id);
        // the newer one is saved; the older one, accepted late, doesn't replace it
        assert!(store.accept(Feed::Clouds, second.id).is_some());
        assert_eq!(store.accept(Feed::Clouds, first.id), None);
        assert_eq!(std::fs::read(s.cache.join("clouds.jpg")).unwrap(), jpeg(2048, 1001));
        // the cached copy failing now doesn't bring the bundled one back over newer data
        store.reject(Feed::Clouds, cached.id);
        assert_eq!(store.update(Feed::Clouds), None);
        assert_eq!(files(&s.cache), ["clouds.jpg"]);
    }

    #[test]
    fn rejecting_the_cache_keeps_a_fetched_copy_that_arrived_meanwhile() {
        let s = Setup::new("reject-race");
        s.cache(Feed::Clouds, &jpeg(2048, 1024));
        s.table.answer(Feed::Clouds, jpeg(2048, 1000));
        let store = s.open();
        store.set_network(false);
        let cached = store.update(Feed::Clouds).unwrap();
        assert_eq!(cached.bytes, jpeg(2048, 1024));
        // the fetch lands while the app is still decoding the cached copy, which then fails
        store.inner.states.lock().unwrap()[0].in_flight = true;
        store.inner.refresh(Feed::Clouds).unwrap();
        store.reject(Feed::Clouds, cached.id);
        assert_eq!(bytes(store.update(Feed::Clouds)), Some(jpeg(2048, 1000)), "the fetched copy, not the bundled one");
        assert!(store.status(Feed::Clouds).0.is_some());
        assert!(!store.status(Feed::Clouds).1);
    }

    #[test]
    fn leftover_files_of_fetches_never_accepted_are_removed() {
        let s = Setup::new("leftovers");
        s.cache(Feed::Clouds, &jpeg(2048, 1024));
        let old = s.cache.join(".clouds.jpg.1-0.tmp");
        let young = s.cache.join(".clouds.jpg.1-1.tmp");
        // this process's own, however old, may be an image still waiting for its answer
        let own = s.cache.join(format!(".clouds.jpg.{}-999.tmp", std::process::id()));
        for f in [&old, &young, &own] {
            std::fs::write(f, b"x").unwrap();
        }
        for f in [&old, &own] {
            crate::store::tests::set_mtime(f, std::time::SystemTime::now() - Duration::from_secs(7200));
        }
        let store = s.open();
        let _ = store.fetch(Feed::Clouds);
        let mut want = vec![".clouds.jpg.1-1.tmp".to_string(), own.file_name().unwrap().to_string_lossy().into_owned(), "clouds.jpg".into()];
        want.sort();
        assert_eq!(files(&s.cache), want);
    }

    #[test]
    fn command_line_renders_read_the_bundled_copies_and_never_fetch() {
        let s = Setup::new("offline");
        s.cache(Feed::Clouds, &jpeg(2048, 1024));
        s.cache(Feed::Aurora, b"not an image");
        let store = s.open();
        store.set_network(false);
        store.set_cache(false);
        assert_eq!(bytes(store.update(Feed::Clouds)), Some(s.bundled(Feed::Clouds)));
        // with the cache on, one that doesn't read gives way to the bundled copy
        let cached = s.open();
        cached.set_network(false);
        assert_eq!(bytes(cached.update(Feed::Aurora)), Some(s.bundled(Feed::Aurora)));
        assert_eq!(bytes(cached.update(Feed::Clouds)), Some(jpeg(2048, 1024)));
        assert_eq!(s.table.asked(), 0);
    }
}
