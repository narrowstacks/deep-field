//! Live Earth's two live layers: the latest global cloud map and NOAA's aurora forecast (after
//! Rendering/LiveEarthFeeds.swift). Each is fetched while the scene is showing and its layer is
//! on, saved to `LiveEarth` in the cache folder (`config_store::cache_dir()`), and read back from there on later launches, so the
//! scene keeps its last clouds and aurora with no connection. Before the first fetch ever
//! succeeds, a copy bundled in Resources\Earth stands in.
//!
//! Sources (both free, no key):
//! - clouds: https://clouds.matteason.co.uk, a global infrared cloud composite from geostationary
//!   weather satellites, refreshed every 3 hours (centered on 0 degrees, like our maps)
//! - aurora: NOAA SWPC's OVATION model, the chance of aurora overhead on a 1 degree grid for the
//!   next half hour or so, refreshed every few minutes
//!
//! Downloads run on a background thread, and a finished one is uploaded on a later frame, so a
//! frame never waits for the network. Requests carry nothing about the user: a plain GET with a
//! generic User-Agent.

pub use deepfield_core::live_earth_feeds::{aurora_grid, Feed, FEEDS};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use crate::earth_maps::{self, Image};

/// What the background downloads share with the render thread.
#[derive(Default)]
struct Shared {
    /// When the data on disk was fetched; None while showing the bundled copy.
    fetched: Option<SystemTime>,
    last_attempt: Option<Instant>,
    in_flight: bool,
    failed: bool,
    /// A freshly downloaded image, waiting to be uploaded by the render thread.
    ready: Option<Image>,
}

/// The cache folder: LiveEarth in `cache_dir()` (%APPDATA%\DeepField\LiveEarth on Windows,
/// $XDG_CACHE_HOME/deepfield/LiveEarth on Linux).
pub fn directory() -> PathBuf {
    crate::config_store::cache_dir().join("LiveEarth")
}

fn cache_path(feed: Feed) -> PathBuf {
    directory().join(feed.file_name())
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// The User-Agent every request sends: the app's name and nothing else.
pub const USER_AGENT: &str = "DeepField";

/// A GET with a timeout; the body when the server answers 2xx and sends at most `max_bytes`.
/// A longer body is refused as soon as the limit is passed (or from its Content-Length), without
/// reading the rest.
pub fn download(url: &str, timeout: Duration, max_bytes: usize) -> Result<Vec<u8>, DownloadError> {
    let agent = ureq::AgentBuilder::new().timeout(timeout).user_agent(USER_AGENT).build();
    let resp = agent.get(url).call().map_err(|e| DownloadError::Failed(e.to_string()))?;
    if resp.header("Content-Length").and_then(|v| v.trim().parse::<u64>().ok()).is_some_and(|n| n > max_bytes as u64) {
        return Err(DownloadError::TooLarge(max_bytes));
    }
    read_limited(resp.into_reader(), max_bytes)
}

/// Why a download gave nothing. A too large answer is final: asking again gets the same one.
#[derive(Debug)]
pub enum DownloadError {
    TooLarge(usize),
    Failed(String),
}

impl std::fmt::Display for DownloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DownloadError::TooLarge(n) => write!(f, "the answer is longer than {n} bytes"),
            DownloadError::Failed(why) => f.write_str(why),
        }
    }
}

/// Everything `reader` gives, or an error once it has given more than `max_bytes` (reading one
/// byte past the limit, no more).
pub fn read_limited(reader: impl std::io::Read, max_bytes: usize) -> Result<Vec<u8>, DownloadError> {
    let mut body = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(reader, max_bytes as u64 + 1), &mut body)
        .map_err(|e| DownloadError::Failed(e.to_string()))?;
    if body.len() > max_bytes {
        return Err(DownloadError::TooLarge(max_bytes));
    }
    Ok(body)
}

pub struct LiveEarthFeeds {
    shared: [Arc<Mutex<Shared>>; 2],
    textures: RefCell<[Option<Rc<wgpu::Texture>>; 2]>,
    loaded: [Cell<bool>; 2],
    /// Off for command-line renders, so a snapshot never reaches the network.
    pub allow_network: Cell<bool>,
    /// Off for command-line renders too (unless `--live-earth-cache`), so they read the bundled
    /// maps and come out the same every time.
    pub use_cache: Cell<bool>,
}

impl Default for LiveEarthFeeds {
    fn default() -> Self {
        LiveEarthFeeds {
            shared: [Arc::default(), Arc::default()],
            textures: RefCell::new([None, None]),
            loaded: [Cell::new(false), Cell::new(false)],
            allow_network: Cell::new(true),
            use_cache: Cell::new(true),
        }
    }
}

impl LiveEarthFeeds {
    /// The feed's texture for this frame. Loads it from disk the first time and asks for a
    /// fresh copy in the background when it's out of date; the new one shows on a later frame.
    pub fn texture(&self, feed: Feed, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Rc<wgpu::Texture>> {
        let i = feed as usize;
        let shared = &self.shared[i];
        if !self.loaded[i].get() {
            self.loaded[i].set(true);
            let cached = cache_path(feed);
            let mut tex = None;
            if self.use_cache.get() {
                tex = earth_maps::load(device, queue, &cached, false);
                if tex.is_some() {
                    shared.lock().unwrap().fetched = mtime(&cached);
                }
            }
            if tex.is_none() {
                tex = earth_maps::bundled(feed.fallback_name()).and_then(|p| earth_maps::load(device, queue, &p, false));
            }
            self.textures.borrow_mut()[i] = tex.map(Rc::new);
        }
        let mut st = shared.lock().unwrap();
        if let Some(img) = st.ready.take() {
            // too big for this GPU: keep the texture already showing
            if earth_maps::fits_device(device, &img) {
                self.textures.borrow_mut()[i] = Some(Rc::new(earth_maps::upload(device, queue, &img, true)));
            } else {
                eprintln!("deepfield: the new Live Earth {} map is too big for this GPU, keeping the old one", feed.name());
            }
        }
        let stale = st.fetched.and_then(|f| f.elapsed().ok()).map_or(true, |age| age > Duration::from_secs(feed.refresh_seconds()));
        // after a failure, wait a while before trying again
        let wait = Duration::from_secs(if st.failed { 600 } else { 60 });
        let retry_ok = st.last_attempt.map_or(true, |t| t.elapsed() > wait);
        if self.allow_network.get() && stale && retry_ok && !st.in_flight {
            st.in_flight = true;
            st.last_attempt = Some(Instant::now());
            drop(st);
            let shared = shared.clone();
            std::thread::spawn(move || refresh(feed, &shared));
        }
        self.textures.borrow()[i].clone()
    }
}

/// Fetches a feed, stores it, and hands the decoded image to the render thread.
fn refresh(feed: Feed, shared: &Mutex<Shared>) -> bool {
    let result = download(feed.url(), Duration::from_secs(60), feed.max_bytes()).map_err(|e| e.to_string()).and_then(|data| store(feed, &data).ok_or("bad data".into()));
    let image = result.as_ref().ok().and_then(|path| earth_maps::read(path, false));
    let mut st = shared.lock().unwrap();
    st.in_flight = false;
    st.failed = image.is_none();
    if let Some(img) = image {
        st.ready = Some(img);
        st.fetched = Some(SystemTime::now());
        true
    } else {
        let why = result.err().unwrap_or_else(|| "unreadable image".into());
        eprintln!("deepfield: couldn't update the Live Earth {} map: {why}", feed.name());
        false
    }
}

/// Writes the fetched data to the cache as an image, replacing the old one only when the new
/// one is good.
fn store(feed: Feed, data: &[u8]) -> Option<PathBuf> {
    std::fs::create_dir_all(directory()).ok()?;
    let path = cache_path(feed);
    match feed {
        Feed::Clouds => {
            let img = earth_maps::decode(data, false)?;
            if img.width < 512 {
                return None;
            }
            let tmp = path.with_extension("tmp");
            std::fs::write(&tmp, data).ok()?;
            std::fs::rename(&tmp, &path).ok()?;
        }
        Feed::Aurora => {
            let grid = aurora_grid(data)?;
            if !earth_maps::write_gray_png(&path, 360, 181, &grid) {
                return None;
            }
        }
    }
    Some(path)
}

/// `--fetch-live-earth`: fetch both feeds now and wait, so the cache is fresh.
pub fn fetch_now() -> bool {
    let mut ok = true;
    for feed in FEEDS {
        let shared = Mutex::new(Shared::default());
        let good = refresh(feed, &shared);
        if good {
            println!("{}: saved to {}", feed.name(), cache_path(feed).display());
        } else {
            println!("{}: failed", feed.name());
        }
        ok &= good;
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Never ends, and counts what was taken from it.
    struct Endless<'a>(&'a std::cell::Cell<usize>);
    impl Read for Endless<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            buf.fill(7);
            self.0.set(self.0.get() + buf.len());
            Ok(buf.len())
        }
    }

    #[test]
    fn a_body_over_the_limit_is_refused_without_reading_it_all() {
        let taken = std::cell::Cell::new(0);
        assert!(read_limited(Endless(&taken), 1000).is_err());
        // read_to_end reads in chunks, so allow some slack past the limit, but nothing unbounded
        assert!(taken.get() <= 1001 + 64 * 1024, "{}", taken.get());
    }

    #[test]
    fn a_body_at_the_limit_passes() {
        assert_eq!(read_limited(&[1u8; 1000][..], 1000).unwrap().len(), 1000);
        assert!(read_limited(&[1u8; 1001][..], 1000).is_err());
        assert!(read_limited(&b""[..], 1000).unwrap().is_empty());
    }

    /// Serves one canned response on a loopback port and returns its URL.
    fn serve(head: &'static str, body: Vec<u8>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut req = [0u8; 1024];
            let _ = s.read(&mut req);
            let _ = s.write_all(head.as_bytes());
            let _ = s.write_all(&body);
        });
        url
    }

    #[test]
    fn download_refuses_an_announced_length_over_the_limit_and_reads_a_small_one() {
        let big = serve("HTTP/1.1 200 OK\r\nContent-Length: 5000\r\nConnection: close\r\n\r\n", vec![0; 10]);
        assert!(matches!(download(&big, Duration::from_secs(5), 1000), Err(DownloadError::TooLarge(1000))));
        let ok = serve("HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\n", b"abcd".to_vec());
        assert_eq!(download(&ok, Duration::from_secs(5), 1000).unwrap(), b"abcd");
    }
}
