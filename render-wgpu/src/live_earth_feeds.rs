//! Live Earth's two live layers, the latest global cloud map and NOAA's aurora forecast: the wgpu
//! adapter for the core's feed store (deepfield_core::live_earth_feeds::FeedStore), which decides
//! when to fetch, caches and falls back to the bundled copies. This gives it the HTTP client
//! (`http::Http`) and the folders, `LiveEarth` in the cache folder (`config_store::cache_dir()`)
//! and the bundled Earth maps, and turns the image files it hands back into textures.

pub use deepfield_core::live_earth_feeds::{Feed, FEEDS};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{mpsc, Arc};

use deepfield_core::fetch::SystemClock;
use deepfield_core::live_earth_feeds::FeedStore;

use crate::earth_maps;

/// The cache folder: LiveEarth in `cache_dir()` (%APPDATA%\DeepField\LiveEarth on Windows,
/// $XDG_CACHE_HOME/deepfield/LiveEarth on Linux).
pub fn directory() -> PathBuf {
    crate::config_store::cache_dir().join("LiveEarth")
}

fn open() -> FeedStore {
    FeedStore::open(directory(), earth_maps::directory(), Arc::new(crate::http::Http), Arc::new(SystemClock))
}

pub struct LiveEarthFeeds {
    store: FeedStore,
    textures: RefCell<[Option<Rc<wgpu::Texture>>; 2]>,
    /// A new image being decoded on a worker thread; the store isn't asked for another meanwhile.
    decoding: RefCell<[Option<mpsc::Receiver<Option<earth_maps::Mips>>>; 2]>,
}

impl Default for LiveEarthFeeds {
    fn default() -> Self {
        LiveEarthFeeds { store: open(), textures: RefCell::new([None, None]), decoding: RefCell::new([None, None]) }
    }
}

impl LiveEarthFeeds {
    /// Off for command-line renders, so a snapshot never reaches the network.
    pub fn set_network(&self, on: bool) {
        self.store.set_network(on);
    }

    /// Off for command-line renders too (unless `--live-earth-cache`), so they read the bundled
    /// maps and come out the same every time.
    pub fn set_cache(&self, on: bool) {
        self.store.set_cache(on);
    }

    /// The feed's texture for this frame. The store reads it from disk the first time and fetches
    /// a fresh copy in the background when it's out of date; the new one shows on a later frame.
    pub fn texture(&self, feed: Feed, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Rc<wgpu::Texture>> {
        let slot = &mut self.textures.borrow_mut()[feed as usize];
        let decoding = &mut self.decoding.borrow_mut()[feed as usize];
        if let Some(rx) = decoding {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return slot.clone(),
                Ok(Some(m)) if m.fits(device) => *slot = Some(Rc::new(m.upload(device, queue))),
                _ => self.unusable(feed),
            }
            *decoding = None;
        }
        // a cached copy that won't decode gives way to the bundled one at once
        while let Some(bytes) = self.store.update(feed) {
            // the first map loads here; a fetched one replacing it is decoded and mipmapped on a
            // worker thread and uploaded on a later frame, while the old one shows
            if slot.is_some() {
                let (tx, rx) = mpsc::channel();
                // a thread that can't start drops the sender, which counts as an unreadable image
                let _ = std::thread::Builder::new().name("live earth map".into()).spawn(move || {
                    let _ = tx.send(earth_maps::decode_mips(&bytes, false));
                });
                *decoding = Some(rx);
                break;
            }
            match earth_maps::decode_mips(&bytes, false) {
                Some(m) if m.fits(device) => {
                    *slot = Some(Rc::new(m.upload(device, queue)));
                    break;
                }
                _ => self.unusable(feed),
            }
        }
        slot.clone()
    }

    /// An image too big for this GPU or unreadable: the texture already showing stays.
    fn unusable(&self, feed: Feed) {
        deepfield_core::log_warn!("couldn't make a texture of the Live Earth {} map, keeping the old one", feed.name());
        self.store.reject(feed);
    }
}

/// `--fetch-live-earth`: fetch both feeds now and wait, so the cache is fresh.
pub fn fetch_now() -> bool {
    let store = open();
    let mut ok = true;
    for feed in FEEDS {
        match store.fetch(feed) {
            Ok(path) => println!("{}: saved to {}", feed.name(), path.display()),
            Err(_) => {
                println!("{}: failed", feed.name());
                ok = false;
            }
        }
    }
    ok
}
