//! The cloud history store: everything between "show the clouds of this moment" and the bytes a
//! GPU texture is made from. It picks the source for the moment, finds the frames either side and
//! the motion between them in the cache folder, fetches and makes the ones that are missing (on
//! worker threads, or at once for a command-line render), fetches a GIBS map made from only some
//! satellites again later (see `Partial`), keeps the folder under `CACHE_MAX_BYTES`, and hands
//! back each frame's bytes once, ready to upload.
//!
//! An app supplies the parts that differ per platform through the seam: a `Fetch` (its HTTP
//! client), a `Clock`, and the cache folder. Its side is then a thin adapter: call `request` for
//! the frame's moment, apply `changes` to its textures (upload or drop), and draw with the three
//! textures `request` named. The cache files are the ones each app has always written (gray PNG
//! maps, raw little-endian float32 flows, `.partial` notes), so the Mac and Windows can share them.
//!
//! The Mac reaches it through the C interface in crates/ffi/src/clouds.rs (df_cloud_store_*), which
//! takes its fetch as a callback.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use glam::DVec3;

use super::*;
use crate::download_limits as limits;
use crate::{png_codec, store};

// MARK: the seam

pub use crate::fetch::{Clock, Fetch, FetchError, SystemClock};
use crate::fetch::unix;

// MARK: the interface

/// A frame's map (the cloud cover at `t`) or flow (the motion from `t` to the next frame).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Layer {
    /// MAP_WIDTH x MAP_HEIGHT bytes, one per pixel, 0 clear to 255 thick cloud, rows top down.
    Map,
    /// FLOW_WIDTH x FLOW_HEIGHT pairs of little-endian float32 (the motion in texture coordinates
    /// per frame step), rows top down.
    Flow,
}

/// Names one of the textures the store hands out: a layer of a source's frame at Unix second `t`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Frame {
    pub layer: Layer,
    pub source: Source,
    pub t: i64,
}

impl Frame {
    fn new(layer: Layer, source: Source, t: f64) -> Frame {
        Frame { layer, source, t: t as i64 }
    }
}

/// What to draw for a moment: the maps either side, the motion between them, and how far between
/// them the moment is (0 at `a`, 1 at `b`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Moment {
    pub a: Frame,
    pub b: Frame,
    pub flow: Frame,
    pub fraction: f32,
}

/// A change for the caller to make to its textures, in the order given.
#[derive(Debug)]
pub enum Change {
    /// Make (or replace) this frame's texture from these bytes (see `Layer` for their layout).
    Upload(Frame, Vec<u8>),
    /// Free this frame's texture: its file was replaced, or it is past the last few used.
    Drop(Frame),
}

/// How many frames' textures are kept at once: a time-lapse walks through frames, so the last
/// few stay.
const RESIDENT: usize = 12;

/// How long a frame that couldn't be made or loaded is left before trying again, seconds.
const FAILED_WAIT: f64 = 600.0;

pub struct CloudStore {
    inner: Arc<Inner>,
    front: Mutex<Front>,
    wait: AtomicBool,
}

/// What `prefetch` made ready.
pub struct Prefetched {
    pub source: Source,
    pub ready: usize,
    pub pairs: usize,
}

impl CloudStore {
    /// A store over the history folder `dir` (created when first written to).
    pub fn open(dir: PathBuf, fetch: Arc<dyn Fetch>, clock: Arc<dyn Clock>) -> CloudStore {
        CloudStore {
            inner: Arc::new(Inner { dir, fetch, clock, shared: Mutex::default() }),
            front: Mutex::default(),
            wait: AtomicBool::new(false),
        }
    }

    /// Command-line renders wait for downloads (and a due retry) inside `request`; the app asks
    /// in the background and shows the usual clouds until the frames are in.
    pub fn set_wait(&self, wait: bool) {
        self.wait.store(wait, Ordering::Relaxed);
    }

    pub fn dir(&self) -> &Path {
        &self.inner.dir
    }

    /// The frames for `date` (Unix seconds) seen from above `home` at `distance` Earth radii at
    /// wall-clock `now`, or None when the moment is too recent for either source or its frames
    /// are still coming.
    ///
    /// The guarantee an adapter relies on: apply everything `changes` gives after this call, in
    /// order, and the three frames a Some names are then all in its textures. They were uploaded
    /// by this batch or an earlier one, and no change in this batch drops them.
    ///
    /// When a retry replaces a partial map, the old map and the flows made from it stay in the
    /// textures and keep being named until the replacements are all loaded; the moment's
    /// replacements then come in one batch, so the map never shows with a flow from another.
    pub fn request(&self, date: f64, home: DVec3, distance: f64, now: f64) -> Option<Moment> {
        let source = source(date, home, distance, now)?;
        let step = source.step();
        let t0 = (date / step).floor() * step;
        let t1 = t0 + step;
        let fraction = ((date - t0) / step) as f32;
        let mut front = self.front.lock().unwrap();
        let a = self.frame(&mut front, Layer::Map, source, t0)?;
        let b = self.frame(&mut front, Layer::Map, source, t1)?;
        let flow = self.frame(&mut front, Layer::Flow, source, t0)?;
        front.swap_in(&[a, b, flow]);
        // loading b or the flow can't push a out (the last few stay), but checked all the same
        [a, b, flow].iter().all(|k| front.resident.contains(k)).then_some(Moment { a, b, flow, fraction })
    }

    /// The uploads and drops since the last call, in order (see `request`).
    pub fn changes(&self) -> Vec<Change> {
        std::mem::take(&mut self.front.lock().unwrap().changes)
    }

    /// For an adapter that couldn't make a texture from an upload: the frame no longer counts as
    /// loaded, and is loaded again after the usual wait for a failure (`FAILED_WAIT`), so a frozen
    /// moment gets its past clouds back without a restart.
    pub fn forget(&self, frame: Frame) {
        let mut front = self.front.lock().unwrap();
        front.evict(frame);
        front.partial.remove(&frame);
        self.inner.shared.lock().unwrap().failed.insert(frame, self.inner.clock.now());
    }

    /// Fetches every frame and flow a span of `seconds` from `start` needs, a few at a time, so
    /// parallel renders find them all cached (`--prefetch-history`). None when the span's start
    /// is too recent for either source.
    pub fn prefetch(&self, start: f64, seconds: f64, home: DVec3, distance: f64, now: f64) -> Option<Prefetched> {
        let source = source(start, home, distance, now)?;
        let inner = &*self.inner;
        // trimmed once at the end instead of after every file: a span near the cap would
        // otherwise remove its own first maps before their flows were made
        inner.shared.lock().unwrap().defer_trim = true;
        let step = source.step();
        let first = (start / step).floor() * step;
        let mut times = Vec::new();
        let mut t = first;
        while t <= start + seconds {
            times.push(t);
            t += step;
        }
        let mut maps = times.clone();
        maps.push(t);
        parallel(&maps, 4, |t| {
            inner.produce(Layer::Map, source, t);
        });
        parallel(&times, 4, |t| {
            inner.produce(Layer::Flow, source, t);
        });
        inner.shared.lock().unwrap().defer_trim = false;
        // the span itself stays, even when it is more than the cap holds
        trim(&inner.dir, Some((first, t)));
        let ready = times.iter().filter(|&&t| inner.path(Frame::new(Layer::Flow, source, t)).exists()).count();
        Some(Prefetched { source, ready, pairs: times.len() })
    }

    /// One frame of the moment: its key once its bytes have been handed out, else None (and its
    /// file is being made, or failed a moment ago). A frame whose file a retry replaced keeps its
    /// old texture, and is named, while the replacement loads (see `Front::replacing`).
    fn frame(&self, front: &mut Front, layer: Layer, source: Source, t: f64) -> Option<Frame> {
        let inner = &self.inner;
        let wait = self.wait.load(Ordering::Relaxed);
        let key = Frame::new(layer, source, t);
        let now = inner.clock.now();
        front.mark_stale(inner);
        if front.retry_due(key, now) {
            if wait {
                inner.retry_partial(t);
                front.mark_stale(inner);
            } else if inner.shared.lock().unwrap().pending.insert((key, true)) {
                let inner = inner.clone();
                std::thread::spawn(move || {
                    inner.retry_partial(t);
                    inner.shared.lock().unwrap().pending.remove(&(key, true));
                });
            }
        }
        if !front.touch(key) {
            return self.load(front, key, now, wait).map(|bytes| front.remember(key, bytes));
        }
        if front.replacing.contains(&key) && !front.incoming.contains_key(&key) {
            if let Some(bytes) = self.load(front, key, now, wait) {
                front.incoming.insert(key, bytes);
            }
        }
        Some(key)
    }

    /// Reads a frame's file, or has it made: its bytes when they are ready now.
    fn load(&self, front: &mut Front, key: Frame, now: f64, wait: bool) -> Option<Vec<u8>> {
        let inner = &self.inner;
        let (layer, source, t) = (key.layer, key.source, key.t as f64);
        {
            let sh = inner.shared.lock().unwrap();
            // a failure stamped after `now` (the clock was set back) counts as long ago
            if sh.failed.get(&key).is_some_and(|when| (0.0..FAILED_WAIT).contains(&(now - when))) {
                return None;
            }
            // a worker is making the file: not looked for until it's done
            if sh.pending.contains(&(key, false)) {
                return None;
            }
        }
        match inner.read_cached(key) {
            Cached::Ready(bytes) => {
                if layer == Layer::Map && source == Source::Gibs {
                    front.track_partial(inner, key, t);
                    // a command-line render waits for the retry rather than drawing the old map
                    if wait && front.retry_due(key, now) {
                        inner.retry_partial(t);
                        front.mark_stale(inner);
                        // loaded once more, not tracked again: a note that couldn't be saved would
                        // otherwise ask for the retry forever
                        if let Cached::Ready(bytes) = inner.read_cached(key) {
                            return Some(bytes);
                        }
                        inner.shared.lock().unwrap().failed.insert(key, inner.clock.now());
                        return None;
                    }
                }
                return Some(bytes);
            }
            // without this, a file that is there but won't load would start a worker every frame;
            // so would one a worker just made that then fails to decode
            Cached::Unusable => {
                inner.shared.lock().unwrap().failed.insert(key, now);
                return None;
            }
            Cached::Damaged if inner.shared.lock().unwrap().produced.contains(&key) => {
                inner.shared.lock().unwrap().failed.insert(key, now);
                return None;
            }
            Cached::Missing | Cached::Damaged => {}
        }
        if wait {
            if inner.produce(layer, source, t) {
                if let Cached::Ready(bytes) = inner.read_cached(key) {
                    return Some(bytes);
                }
            }
            inner.shared.lock().unwrap().failed.insert(key, inner.clock.now());
            return None;
        }
        if inner.shared.lock().unwrap().pending.insert((key, false)) {
            let inner = inner.clone();
            std::thread::spawn(move || {
                let made = inner.produce(layer, source, t);
                let now = inner.clock.now();
                let mut sh = inner.shared.lock().unwrap();
                sh.pending.remove(&(key, false));
                if made {
                    sh.produced.insert(key);
                } else {
                    sh.failed.insert(key, now);
                }
            });
        }
        None
    }
}

// MARK: the caller's side

/// What the store knows of the caller's textures, kept on the caller's thread.
#[derive(Default)]
struct Front {
    /// The frames handed out and not dropped since, least recently used first.
    resident: Vec<Frame>,
    /// Handed-out frames whose files a retry replaced: their old textures stay in use until the
    /// replacements for a moment are all loaded (`swap_in`).
    replacing: HashSet<Frame>,
    /// Replacements loaded and not yet handed out.
    incoming: HashMap<Frame, Vec<u8>>,
    /// Loaded GIBS maps made from only some satellites, and when (Unix seconds) to fetch each
    /// again.
    partial: HashMap<Frame, f64>,
    changes: Vec<Change>,
}

impl Front {
    /// Marks the frames a retry replaced on disk to be loaded again. One not handed out just
    /// loads as usual; one in use keeps its texture until its replacement is in (`swap_in`).
    fn mark_stale(&mut self, inner: &Inner) {
        let stale = std::mem::take(&mut inner.shared.lock().unwrap().stale);
        for key in stale {
            if self.resident.contains(&key) {
                self.replacing.insert(key);
                // loaded before this retry, so already out of date
                self.incoming.remove(&key);
            }
            self.partial.remove(&key);
        }
    }

    /// Hands out the replacements for a moment's frames once all of them are loaded, in one
    /// batch, so a new map never shows with a flow worked out from the old one.
    fn swap_in(&mut self, frames: &[Frame]) {
        let due: Vec<Frame> = frames.iter().copied().filter(|k| self.replacing.contains(k)).collect();
        if due.is_empty() || !due.iter().all(|k| self.incoming.contains_key(k)) {
            return;
        }
        for key in due {
            self.replacing.remove(&key);
            let bytes = self.incoming.remove(&key).unwrap_or_default();
            self.changes.push(Change::Upload(key, bytes));
        }
    }

    /// Forgets a frame the caller no longer has a texture for.
    fn evict(&mut self, key: Frame) {
        self.resident.retain(|k| *k != key);
        self.replacing.remove(&key);
        self.incoming.remove(&key);
    }

    /// Whether a loaded partial map is due to be fetched again (once: it's tracked again when it
    /// reloads after the retry). A due time more than a retry's wait away can only come from the
    /// clock being set back, so it is brought in to that wait rather than blocking retries for
    /// the size of the jump.
    fn retry_due(&mut self, key: Frame, now: f64) -> bool {
        let Some(due) = self.partial.get_mut(&key) else { return false };
        if *due <= now {
            self.partial.remove(&key);
            return true;
        }
        *due = due.min(now + PARTIAL_RETRY_SECONDS);
        false
    }

    /// Moves a handed-out frame to the back of the queue, so the frames in use are the last to
    /// go; whether it was handed out.
    fn touch(&mut self, key: Frame) -> bool {
        let Some(i) = self.resident.iter().position(|k| *k == key) else { return false };
        self.resident.remove(i);
        self.resident.push(key);
        true
    }

    /// Notes when to fetch a just-loaded GIBS map again, if it was made from only some satellites.
    fn track_partial(&mut self, inner: &Inner, key: Frame, t: f64) {
        let Some((note, age)) = inner.read_note(t) else { return };
        if let Some(wait) = note.retry_in(age) {
            let now = inner.clock.now();
            let mut due = now + wait;
            if let Some(&next) = inner.shared.lock().unwrap().next_retry.get(&key) {
                // capped, so a retry stamped before the clock was set back can't hold this one off
                due = due.max(next).min(now + PARTIAL_RETRY_SECONDS);
            }
            self.partial.insert(key, due);
        }
    }

    fn remember(&mut self, key: Frame, bytes: Vec<u8>) -> Frame {
        self.resident.retain(|k| *k != key);
        self.resident.push(key);
        self.changes.push(Change::Upload(key, bytes));
        while self.resident.len() > RESIDENT {
            let old = self.resident[0];
            self.evict(old);
            self.changes.push(Change::Drop(old));
        }
        key
    }
}

// MARK: the workers' side

struct Inner {
    dir: PathBuf,
    fetch: Arc<dyn Fetch>,
    clock: Arc<dyn Clock>,
    shared: Mutex<Shared>,
}

/// What the workers share with the caller's thread.
#[derive(Default)]
struct Shared {
    /// Frames being made, and (true) partial maps being fetched again.
    pending: HashSet<(Frame, bool)>,
    /// When each frame last failed to be made or loaded.
    failed: HashMap<Frame, f64>,
    colormap: Option<Arc<HashMap<u32, f32>>>,
    /// Frames a worker made a file for in this run, so one that then fails to load isn't fetched
    /// again on every frame.
    produced: HashSet<Frame>,
    /// Frames whose files a retry replaced, for the caller's thread to load again.
    stale: Vec<Frame>,
    /// Set while prefetching (see `CloudStore::prefetch`).
    defer_trim: bool,
    /// The earliest each partial map may be fetched again, set by every retry, so a note that
    /// can't be saved (a full disk, a locked file) can't make the retries run back to back.
    next_retry: HashMap<Frame, f64>,
    /// Counts partial maps replaced, so a flow worked out from the old map isn't saved after the
    /// retry removed it.
    map_generation: u64,
}

/// What reading a cached file found.
enum Cached<T> {
    Ready(T),
    /// No file: make it.
    Missing,
    /// A bad file, just removed: make it again.
    Damaged,
    /// A good file this machine can't read right now (a read refused): try again later rather
    /// than remake it.
    Unusable,
}

impl Inner {
    fn path(&self, key: Frame) -> PathBuf {
        join(&self.dir, &file_name(key.source, key.t as f64, key.layer == Layer::Map))
    }

    /// The note beside a GIBS map made from only some satellites.
    fn note_path(&self, t: f64) -> PathBuf {
        join(&self.dir, &partial_file_name(Source::Gibs, t))
    }

    fn colormap_path(&self) -> PathBuf {
        self.dir.join("band13-colormap.xml")
    }

    /// A cached file's contents, checked and ready to upload: a map decoded to its gray pixels,
    /// or a flow's bytes. A file that is cut short or doesn't decode is removed, so it is made
    /// again instead of failing forever; a good one is marked as used, so trimming keeps it.
    fn read_cached(&self, key: Frame) -> Cached<Vec<u8>> {
        let path = self.path(key);
        let data = match std::fs::read(&path) {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Cached::Missing,
            Err(_) => return Cached::Unusable,
        };
        let read = match key.layer {
            Layer::Map if map_file_ok(&data) => png_codec::decode(&data, false)
                .filter(|(w, h, _)| *w as usize == MAP_WIDTH && *h as usize == MAP_HEIGHT)
                .map(|(_, _, px)| px),
            Layer::Flow if flow_file_ok(&data) => Some(data),
            _ => None,
        };
        match read {
            Some(bytes) => {
                store::touch(&path);
                Cached::Ready(bytes)
            }
            None => {
                crate::log_warn!("cloud history file {} is damaged, fetching it again", path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default());
                let _ = std::fs::remove_file(&path);
                Cached::Damaged
            }
        }
    }

    /// A cached map's pixels; a damaged one is removed (see `read_cached`).
    fn read_gray(&self, key: Frame) -> Option<Vec<u8>> {
        match self.read_cached(key) {
            Cached::Ready(px) => Some(px),
            _ => None,
        }
    }

    /// Makes the file for a frame's map, or the flow from frame t to the next one; whether a
    /// whole one is there now. One already there is kept when its size and ending say it is whole
    /// (a full decode is left to the reader, which removes one that fails).
    fn produce(&self, layer: Layer, source: Source, t: f64) -> bool {
        let path = self.path(Frame::new(layer, source, t));
        if let Ok(data) = std::fs::read(&path) {
            if if layer == Layer::Map { map_file_ok(&data) } else { flow_file_ok(&data) } {
                return true;
            }
            let _ = std::fs::remove_file(&path);
        }
        let made = match layer {
            Layer::Map if source == Source::Gibs => {
                let Some((cover, missing)) = self.gibs_frames(t) else { return false };
                // the note first, so a map loaded the moment it lands is known to be partial (a
                // note left with no map is only ever read beside one, and rewritten with it)
                self.write_note(t, (missing != 0).then_some(Partial { missing, tries: 1 }));
                write_map(&path, cover)
            }
            Layer::Map => {
                let Some(cover) = self.download(&gridsat_url(t), limits::GRIDSAT_MAX_BYTES).and_then(|data| gridsat_cover(&data, t)) else { return false };
                write_map(&path, cover)
            }
            Layer::Flow => {
                let next = t + source.step();
                if !(self.produce(Layer::Map, source, t) && self.produce(Layer::Map, source, next)) {
                    return false;
                }
                // worked out again if a retry replaced one of the maps meanwhile (a few times at most)
                let mut written = false;
                for _ in 0..3 {
                    let generation = self.shared.lock().unwrap().map_generation;
                    let (Some(a), Some(b)) = (self.read_gray(Frame::new(Layer::Map, source, t)), self.read_gray(Frame::new(Layer::Map, source, next))) else { return false };
                    let bytes: Vec<u8> = optical_flow(&a, &b).iter().flat_map(|v| v.to_le_bytes()).collect();
                    // written outside the lock (the caller's thread takes it several times a
                    // frame) and renamed into place under it, so a retry either sees this flow and
                    // removes it, or this sees the retry and works the flow out again
                    let Ok(staged) = store::Staged::write(&path, &bytes) else { return false };
                    let sh = self.shared.lock().unwrap();
                    if sh.map_generation == generation {
                        written = staged.commit().is_ok();
                        break;
                    }
                }
                written
            }
        };
        if made && !self.shared.lock().unwrap().defer_trim {
            trim(&self.dir, None);
        }
        made
    }

    /// A GIBS map's partial note and its age in seconds, or None for a complete map. A note that
    /// doesn't read is removed (the map then counts as complete).
    fn read_note(&self, t: f64) -> Option<(Partial, f64)> {
        let path = self.note_path(t);
        let text = std::fs::read_to_string(&path).ok()?;
        let Some(note) = Partial::parse(&text) else {
            let _ = std::fs::remove_file(&path);
            return None;
        };
        // a note from more than a minute in the future was written before the clock was set
        // back: taken as old, so its retry isn't held off for the size of the jump
        let age = std::fs::metadata(&path).and_then(|m| m.modified()).ok()
            .map_or(0.0, |m| match self.clock.now() - unix(m) {
                age if age < -60.0 => f64::INFINITY,
                age => age.max(0.0),
            });
        Some((note, age))
    }

    /// Saves a GIBS map's partial note, or removes it (None: the map is complete).
    fn write_note(&self, t: f64, note: Option<Partial>) {
        let path = self.note_path(t);
        match note {
            Some(n) => {
                let _ = store::write_atomic(&path, &n.to_text());
            }
            None => {
                let _ = std::fs::remove_file(&path);
            }
        }
    }

    /// Fetches a GIBS map made from only some satellites again: replaces it (and removes the flows
    /// made from it, to be made again) when more satellites answer, and updates its note. The
    /// caller's thread then loads it again, keeping the old textures until the new ones are in.
    fn retry_partial(&self, t: f64) {
        let source = Source::Gibs;
        let map_key = Frame::new(Layer::Map, source, t);
        let mut stale = vec![map_key];
        let next_retry = self.clock.now() + PARTIAL_RETRY_SECONDS;
        self.shared.lock().unwrap().next_retry.insert(map_key, next_retry);
        // read again now: another process (the wallpaper and the preview, or a command-line render)
        // may have just retried it, which would show as a fresh note
        if let Some((old, _)) = self.read_note(t).filter(|(note, age)| note.retry_in(*age) == Some(0.0)) {
            let fresh = self.gibs_frames(t);
            let (replace, mut next) = old.retried(fresh.as_ref().map(|f| f.1));
            if replace {
                if write_map(&self.path(map_key), fresh.unwrap().0) {
                    let mut sh = self.shared.lock().unwrap();
                    sh.map_generation += 1;
                    for flow in [t, t - source.step()] {
                        let key = Frame::new(Layer::Flow, source, flow);
                        let _ = std::fs::remove_file(self.path(key));
                        stale.push(key);
                    }
                } else {
                    next = Some(Partial { tries: old.tries + 1, ..old });
                }
            }
            self.write_note(t, next);
        }
        self.shared.lock().unwrap().stale.extend(stale);
    }

    /// The GIBS frames at `t` that download, as one cover map, and the satellites that didn't
    /// (bit i for SATELLITES[i]); None when none did.
    fn gibs_frames(&self, t: f64) -> Option<(Vec<f32>, u32)> {
        let cmap = self.load_colormap()?;
        let mut missing = 0;
        let mut frames: Vec<(f64, Vec<u8>)> = Vec::new();
        for (i, (url, lon)) in gibs_urls(t).into_iter().enumerate() {
            match self.download(&url, limits::GIBS_FRAME_MAX_BYTES).and_then(|d| decode_rgba(&d, MAP_WIDTH, MAP_HEIGHT)) {
                Some(px) => frames.push((lon, px)),
                None => missing |= 1 << i,
            }
        }
        let refs: Vec<(f64, &[u8])> = frames.iter().map(|(lon, px)| (*lon, px.as_slice())).collect();
        Some((gibs_cover(&refs, &cmap, t)?, missing))
    }

    /// The colormap that turns GIBS frames back into temperatures. It is checked before it is
    /// saved, and a saved one that doesn't read is removed, so one bad answer can't turn past
    /// clouds off until the file is deleted by hand.
    fn load_colormap(&self) -> Option<Arc<HashMap<u32, f32>>> {
        if let Some(c) = &self.shared.lock().unwrap().colormap {
            return Some(c.clone());
        }
        let file = self.colormap_path();
        let map = match cached_colormap(&file) {
            Some(map) => map,
            None => {
                let fetched = self.download(GIBS_COLORMAP_URL, limits::COLORMAP_MAX_BYTES)?;
                let map = colormap(&fetched)?;
                let _ = store::write_atomic_bytes(&file, &fetched);
                map
            }
        };
        let map = Arc::new(map);
        self.shared.lock().unwrap().colormap = Some(map.clone());
        Some(map)
    }

    /// A GET with three tries, waiting a little longer after each failure. A too large answer is
    /// final (it would be the same next time, and each try could read up to the limit). A failure
    /// is logged once per address, not once per try.
    fn download(&self, url: &str, max_bytes: usize) -> Option<Vec<u8>> {
        let mut last = None;
        for attempt in 0..3 {
            match self.fetch.get(url, max_bytes, 90.0) {
                Ok(data) => return Some(data),
                Err(e @ FetchError::TooLarge(_)) => {
                    last = Some(e);
                    break;
                }
                Err(e) => last = Some(e),
            }
            self.clock.sleep((attempt + 1) as f64);
        }
        if let Some(why) = last {
            static LOGGED: Mutex<Option<HashSet<String>>> = Mutex::new(None);
            if LOGGED.lock().unwrap().get_or_insert_with(HashSet::new).insert(url.to_string()) {
                crate::log_warn!("couldn't download a cloud history frame: {why}");
            }
        }
        None
    }
}

/// A shared "source/file" name under `dir`, joined a part at a time so Windows gets its own
/// separator.
fn join(dir: &Path, name: &str) -> PathBuf {
    name.split('/').fold(dir.to_path_buf(), |dir, part| dir.join(part))
}

fn write_map(path: &Path, cover: Vec<f32>) -> bool {
    png_codec::encode_gray(MAP_WIDTH as u32, MAP_HEIGHT as u32, &finish_map(cover))
        .is_some_and(|png| store::write_atomic_bytes(path, &png).is_ok())
}

/// The saved colormap, or None; a file that is there but isn't a colormap is removed.
fn cached_colormap(file: &Path) -> Option<HashMap<u32, f32>> {
    let data = std::fs::read(file).ok()?;
    let map = colormap(&data);
    if map.is_none() {
        let _ = std::fs::remove_file(file);
    }
    map
}

/// Runs `f` on every item, `workers` at a time.
fn parallel(items: &[f64], workers: usize, f: impl Fn(f64) + Sync) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(&t) = items.get(i) else { break };
                f(t);
            });
        }
    });
}

// MARK: PNG

/// A downloaded PNG as RGBA at exactly w x h (nearest-neighbor if it came back another size,
/// since exact colors are looked up in the colormap).
fn decode_rgba(data: &[u8], w: usize, h: usize) -> Option<Vec<u8>> {
    let (iw, ih, px) = png_codec::decode(data, true)?;
    let (iw, ih) = (iw as usize, ih as usize);
    if iw == w && ih == h {
        return Some(px);
    }
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        let sy = (y * ih / h).min(ih - 1);
        for x in 0..w {
            let sx = (x * iw / w).min(iw - 1);
            out[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&px[(sy * iw + sx) * 4..(sy * iw + sx) * 4 + 4]);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fetch from a table of answers, counting the requests; anything not in it fails.
    #[derive(Default)]
    struct Table {
        answers: Mutex<HashMap<String, Vec<u8>>>,
        asked: Mutex<Vec<String>>,
    }

    impl Fetch for Table {
        fn get(&self, url: &str, _max_bytes: usize, _timeout: f64) -> Result<Vec<u8>, FetchError> {
            self.asked.lock().unwrap().push(url.to_string());
            self.answers.lock().unwrap().get(url).cloned().ok_or_else(|| FetchError::Failed("not in the table".into()))
        }
    }

    /// A fetch that must not be called.
    struct NoFetch;

    impl Fetch for NoFetch {
        fn get(&self, url: &str, _: usize, _: f64) -> Result<Vec<u8>, FetchError> {
            panic!("fetched {url}")
        }
    }

    /// The real time plus an offset the test moves on; sleeping moves it on too, so the tests
    /// don't wait. Files keep their real modified times, so a note ages as the offset grows.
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

    const HOUR: f64 = 3600.0;
    const T: f64 = 1_790_000_400.0;

    /// A fresh, empty history folder under the system's temp folder (never the real cache).
    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("deepfield-cloud-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn store_in(dir: &Path, fetch: Arc<dyn Fetch>, clock: Arc<FakeClock>) -> CloudStore {
        CloudStore::open(dir.to_path_buf(), fetch, clock)
    }

    fn map_key(t: f64) -> Frame {
        Frame::new(Layer::Map, Source::Gibs, t)
    }

    fn flow_key(t: f64) -> Frame {
        Frame::new(Layer::Flow, Source::Gibs, t)
    }

    fn whole_map(store: &CloudStore, key: Frame) -> Vec<u8> {
        let px: Vec<u8> = (0..MAP_WIDTH * MAP_HEIGHT).map(|i| (i % 251) as u8).collect();
        let png = png_codec::encode_gray(MAP_WIDTH as u32, MAP_HEIGHT as u32, &px).unwrap();
        store::write_atomic_bytes(&store.inner.path(key), &png).unwrap();
        px
    }

    fn whole_flow(store: &CloudStore, key: Frame) {
        store::write_atomic_bytes(&store.inner.path(key), &vec![0u8; FLOW_WIDTH * FLOW_HEIGHT * 8]).unwrap();
    }

    /// Where GIBS covers: above the Pacific.
    fn pacific() -> DVec3 {
        crate::astronomy::point(20.0, -150.0)
    }

    #[test]
    fn a_whole_cached_map_and_flow_are_reused() {
        let dir = temp_dir("good");
        let store = store_in(&dir, Arc::new(NoFetch), Arc::default());
        let px = whole_map(&store, map_key(T));
        whole_flow(&store, flow_key(T));
        assert!(matches!(store.inner.read_cached(map_key(T)), Cached::Ready(img) if img == px));
        assert!(matches!(store.inner.read_cached(flow_key(T)), Cached::Ready(_)));
        // both already there, so nothing is fetched
        assert!(store.inner.produce(Layer::Map, Source::Gibs, T));
        assert!(store.inner.produce(Layer::Flow, Source::Gibs, T));
        assert!(store.inner.path(map_key(T)).exists() && store.inner.path(flow_key(T)).exists());
        // the writes left no temporary files beside them
        assert_eq!(std::fs::read_dir(dir.join("gibs")).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_cached_moment_is_handed_out_once_ready_to_upload() {
        let dir = temp_dir("moment");
        let store = store_in(&dir, Arc::new(NoFetch), Arc::default());
        let step = Source::Gibs.step();
        let px = whole_map(&store, map_key(T));
        whole_map(&store, map_key(T + step));
        whole_flow(&store, flow_key(T));
        let now = T + 10.0 * 86400.0;
        let date = T + step / 4.0;
        let m = store.request(date, pacific(), 3.0, now).expect("cached");
        assert_eq!((m.a, m.b, m.flow, m.fraction), (map_key(T), map_key(T + step), flow_key(T), 0.25));
        let changes = store.changes();
        assert_eq!(changes.len(), 3);
        assert!(matches!(&changes[0], Change::Upload(k, bytes) if *k == m.a && *bytes == px));
        assert!(matches!(&changes[2], Change::Upload(k, bytes) if *k == m.flow && bytes.len() == FLOW_WIDTH * FLOW_HEIGHT * 8));
        // the next frame reuses what was uploaded
        assert_eq!(store.request(date, pacific(), 3.0, now), Some(m));
        assert!(store.changes().is_empty());
        // too recent for either source: the live map stands in
        assert_eq!(store.request(now - 60.0, pacific(), 3.0, now), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_frame_the_adapter_couldnt_upload_is_handed_out_again_after_the_failure_wait() {
        let dir = temp_dir("forget");
        let clock = Arc::new(FakeClock::default());
        let store = store_in(&dir, Arc::new(NoFetch), clock.clone());
        let step = Source::Gibs.step();
        whole_map(&store, map_key(T));
        whole_map(&store, map_key(T + step));
        whole_flow(&store, flow_key(T));
        let (date, now) = (T + step / 2.0, T + 10.0 * 86400.0);
        assert!(store.request(date, pacific(), 3.0, now).is_some());
        assert_eq!(store.changes().len(), 3);
        // the texture for b couldn't be made
        store.forget(map_key(T + step));
        assert_eq!(store.request(date, pacific(), 3.0, now), None, "b no longer counts as loaded");
        assert!(store.changes().is_empty(), "and isn't read again at once");
        clock.advance(FAILED_WAIT - 60.0);
        assert_eq!(store.request(date, pacific(), 3.0, now), None);
        clock.advance(120.0);
        assert!(store.request(date, pacific(), 3.0, now).is_some());
        let changes = store.changes();
        assert!(matches!(&changes[..], [Change::Upload(k, _)] if *k == map_key(T + step)), "only b uploaded again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A partial note for `t`, aged `hours` by moving the clock on.
    fn old_note(store: &CloudStore, clock: &FakeClock, t: f64, note: Partial, hours: f64) {
        store.inner.write_note(t, Some(note));
        clock.advance(hours * HOUR);
    }

    #[cfg(unix)]
    #[test]
    fn a_note_that_cant_be_saved_doesnt_make_retries_run_back_to_back() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("unsaved-note");
        let clock = Arc::new(FakeClock::default());
        let store = store_in(&dir, Arc::new(Table::default()), clock.clone());
        let key = map_key(T);
        old_note(&store, &clock, T, Partial { missing: 0b100, tries: 1 }, 2.0);
        let mut front = store.front.lock().unwrap();
        front.track_partial(&store.inner, key, T);
        assert!(front.retry_due(key, clock.now()));
        // the folder turns read-only: the retry can't save the note, which stays two hours old
        let gibs = dir.join("gibs");
        std::fs::set_permissions(&gibs, std::fs::Permissions::from_mode(0o555)).unwrap();
        store.inner.retry_partial(T);
        let note = store.inner.read_note(T);
        std::fs::set_permissions(&gibs, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(note.map(|n| n.0.tries), Some(1));
        // reloaded after the retry: not due again for an hour, despite the old note
        front.mark_stale(&store.inner);
        front.track_partial(&store.inner, key, T);
        assert!(!front.retry_due(key, clock.now()));
        assert!(front.partial[&key] > clock.now() + 3500.0);
        drop(front);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_note_another_process_just_rewrote_isnt_retried_again() {
        let dir = temp_dir("fresh-note");
        let store = store_in(&dir, Arc::new(NoFetch), Arc::default());
        let note = Partial { missing: 0b100, tries: 2 };
        store.inner.write_note(T, Some(note));
        // NoFetch: fetching a map retried a moment ago panics
        store.inner.retry_partial(T);
        assert_eq!(store.inner.read_note(T).map(|n| n.0), Some(note));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A colormap file with `n` entries, each color (0, k / 256, k % 256) for k - 100 degrees C.
    fn colormap_xml(n: usize) -> String {
        (0..n).map(|k| format!("<ColorMapEntry rgb=\"0,{},{}\" value=\"[{},{})\"/>\n", k / 256, k % 256, k as i32 - 100, k as i32 - 99)).collect()
    }

    /// A small RGBA PNG of one color (the store scales a frame up to map size).
    fn frame_png(rgba: [u8; 4]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, 4, 2);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().unwrap();
        w.write_image_data(&rgba.repeat(8)).unwrap();
        w.finish().unwrap();
        out
    }

    /// Answers the colormap and the satellites whose bit is set in `answering`.
    fn gibs_answers(table: &Table, t: f64, answering: u32) {
        let mut answers = table.answers.lock().unwrap();
        answers.clear();
        answers.insert(GIBS_COLORMAP_URL.to_string(), colormap_xml(200).into_bytes());
        for (i, (url, _)) in gibs_urls(t).into_iter().enumerate() {
            if answering & (1 << i) != 0 {
                // a cold cloud top, -60 C
                answers.insert(url, frame_png([0, 0, 40, 255]));
            }
        }
    }

    #[test]
    fn a_partial_map_shows_at_once_and_is_fetched_again_an_hour_later() {
        let dir = temp_dir("retry-through-request");
        let clock = Arc::new(FakeClock::default());
        let table = Arc::new(Table::default());
        let store = store_in(&dir, table.clone(), clock.clone());
        store.set_wait(true);
        let step = Source::Gibs.step();
        // the second map and the flow are cached; the first is made while Himawari is missing
        whole_map(&store, map_key(T + step));
        whole_flow(&store, flow_key(T));
        gibs_answers(&table, T, 0b011);
        assert!(store.inner.produce(Layer::Map, Source::Gibs, T));
        assert_eq!(store.inner.read_note(T).map(|n| n.0), Some(Partial { missing: 0b100, tries: 1 }));
        let now = T + 10.0 * 86400.0;
        let m = store.request(T, pacific(), 3.0, now).expect("cached");
        let first = store.changes();
        assert_eq!(first.len(), 3);
        let Change::Upload(_, old) = &first[0] else { panic!("the map comes first") };
        // within the hour nothing is fetched again
        table.asked.lock().unwrap().clear();
        clock.advance(HOUR / 2.0);
        assert_eq!(store.request(T, pacific(), 3.0, now), Some(m));
        assert!(store.changes().is_empty() && table.asked.lock().unwrap().is_empty());
        // an hour on, every satellite answers: the map is replaced, its note and flows removed
        clock.advance(HOUR);
        gibs_answers(&table, T, 0b111);
        assert_eq!(store.request(T, pacific(), 3.0, now), Some(m));
        let changes = store.changes();
        assert_eq!(changes.len(), 2, "replaced in place, nothing dropped: {changes:?}");
        assert!(matches!(&changes[0], Change::Upload(k, px) if *k == m.a && px != old));
        // the flow made from the old map was removed, and is worked out again from the new one
        assert!(matches!(&changes[1], Change::Upload(k, _) if *k == m.flow));
        assert!(store.inner.read_note(T).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_moment_stays_handed_out_across_a_retry_and_swaps_in_one_batch() {
        let dir = temp_dir("retry-in-background");
        let clock = Arc::new(FakeClock::default());
        let table = Arc::new(Table::default());
        let store = store_in(&dir, table.clone(), clock.clone());
        let step = Source::Gibs.step();
        // the first map made while Himawari was missing; the second map and the flow cached
        gibs_answers(&table, T, 0b011);
        assert!(store.inner.produce(Layer::Map, Source::Gibs, T));
        whole_map(&store, map_key(T + step));
        whole_flow(&store, flow_key(T));
        let now = T + 10.0 * 86400.0;
        let m = store.request(T, pacific(), 3.0, now).expect("cached");
        let mut textures = HashSet::new();
        apply(&store, &mut textures);
        let old = std::fs::read(store.inner.path(m.a)).unwrap();
        // an hour on every satellite answers; the app asks in the background, as it does
        clock.advance(HOUR + 1.0);
        gibs_answers(&table, T, 0b111);
        let mut swapped = None;
        for _ in 0..3000 {
            assert_eq!(store.request(T, pacific(), 3.0, now), Some(m), "the past clouds never give way to the live map");
            let changes = store.changes();
            assert!(changes.iter().all(|c| matches!(c, Change::Upload(..))), "nothing dropped: {changes:?}");
            if !changes.is_empty() {
                swapped = Some(changes);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let changes = swapped.expect("the replacements arrive");
        // the new map and the flow worked out from it, together
        let uploaded: Vec<Frame> = changes.iter().map(|c| match c { Change::Upload(k, _) | Change::Drop(k) => *k }).collect();
        assert_eq!(uploaded, [m.a, m.flow]);
        assert_ne!(std::fs::read(store.inner.path(m.a)).unwrap(), old);
        assert!(store.inner.read_note(T).is_none());
        assert_eq!(store.request(T, pacific(), 3.0, now), Some(m));
        assert!(store.changes().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_partial_maps_note_is_written_before_the_map() {
        let dir = temp_dir("note-first");
        let table = Arc::new(Table::default());
        let store = store_in(&dir, table.clone(), Arc::default());
        gibs_answers(&table, T, 0b011);
        // something in the map's place that a file can't be renamed over: the map isn't made,
        // and the note was written before it was tried
        let map = store.inner.path(map_key(T));
        std::fs::create_dir_all(map.join("in the way")).unwrap();
        assert!(!store.inner.produce(Layer::Map, Source::Gibs, T));
        assert_eq!(store.inner.read_note(T).map(|n| n.0), Some(Partial { missing: 0b100, tries: 1 }));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_frame_being_made_isnt_looked_for_until_its_worker_is_done() {
        let dir = temp_dir("pending");
        let store = store_in(&dir, Arc::new(NoFetch), Arc::default());
        let step = Source::Gibs.step();
        whole_map(&store, map_key(T));
        whole_map(&store, map_key(T + step));
        let flow = store.inner.path(flow_key(T));
        std::fs::write(&flow, b"half").unwrap();
        let now = T + 10.0 * 86400.0;
        store.inner.shared.lock().unwrap().pending.insert((flow_key(T), false));
        assert_eq!(store.request(T, pacific(), 3.0, now), None);
        assert!(flow.exists(), "not read (a damaged file would have been removed)");
        store.inner.shared.lock().unwrap().pending.clear();
        whole_flow(&store, flow_key(T));
        assert!(store.request(T, pacific(), 3.0, now).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_completed_retry_replaces_the_map_and_its_flows() {
        let dir = temp_dir("complete");
        let clock = Arc::new(FakeClock::default());
        let table = Arc::new(Table::default());
        let store = store_in(&dir, table.clone(), clock.clone());
        let step = Source::Gibs.step();
        whole_map(&store, map_key(T));
        for f in [T, T - step] {
            whole_flow(&store, flow_key(f));
        }
        old_note(&store, &clock, T, Partial { missing: 0b001, tries: 1 }, 2.0);
        gibs_answers(&table, T, 0b111);
        store.inner.retry_partial(T);
        assert!(store.inner.read_note(T).is_none() && !store.inner.note_path(T).exists());
        assert!(matches!(store.inner.read_cached(map_key(T)), Cached::Ready(px) if px != whole_map_pixels()));
        assert!(!store.inner.path(flow_key(T)).exists() && !store.inner.path(flow_key(T - step)).exists());
        let sh = store.inner.shared.lock().unwrap();
        assert_eq!(sh.map_generation, 1);
        assert!(sh.stale.len() == 3 && sh.next_retry.contains_key(&map_key(T)));
        drop(sh);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn whole_map_pixels() -> Vec<u8> {
        (0..MAP_WIDTH * MAP_HEIGHT).map(|i| (i % 251) as u8).collect()
    }

    #[test]
    fn a_corrupt_note_is_removed() {
        let dir = temp_dir("corrupt-note");
        let store = store_in(&dir, Arc::new(NoFetch), Arc::default());
        store::write_atomic(&store.inner.note_path(T), "<html>").unwrap();
        assert!(store.inner.read_note(T).is_none());
        assert!(!store.inner.note_path(T).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_partial_maps_note_is_saved_beside_it_and_removed_when_complete() {
        let dir = temp_dir("partial");
        let store = store_in(&dir, Arc::new(NoFetch), Arc::default());
        assert!(matches!(store.inner.read_cached(map_key(T)), Cached::Missing));
        let note = Partial { missing: 0b100, tries: 1 };
        store.inner.write_note(T, Some(note));
        let path = store.inner.note_path(T);
        assert_eq!(path, dir.join("gibs").join("1790000400.partial"));
        assert_eq!(Partial::parse(&std::fs::read_to_string(&path).unwrap()), Some(note));
        store.inner.write_note(T, None);
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_damaged_cached_file_is_removed_not_reused() {
        let dir = temp_dir("damaged");
        let store = store_in(&dir, Arc::new(NoFetch), Arc::default());
        let map = store.inner.path(map_key(T));
        whole_map(&store, map_key(T));
        let bytes = std::fs::read(&map).unwrap();
        // cut short
        std::fs::write(&map, &bytes[..bytes.len() / 2]).unwrap();
        assert!(matches!(store.inner.read_cached(map_key(T)), Cached::Damaged));
        assert!(!map.exists());
        // whole-looking (right size, closing chunk) but with its pixel data scrambled
        let mut scrambled = bytes.clone();
        let mid = scrambled.len() / 2;
        scrambled[mid..mid + 64].fill(0x5A);
        std::fs::write(&map, &scrambled).unwrap();
        assert!(matches!(store.inner.read_cached(map_key(T)), Cached::Damaged));
        assert!(!map.exists());
        // an error page saved under the map's name
        std::fs::write(&map, b"<html>503</html>").unwrap();
        assert!(matches!(store.inner.read_cached(map_key(T)), Cached::Damaged));
        assert!(!map.exists());
        // a flow of the wrong length
        let flow = store.inner.path(flow_key(T));
        std::fs::write(&flow, vec![0u8; 1000]).unwrap();
        assert!(matches!(store.inner.read_cached(flow_key(T)), Cached::Damaged));
        assert!(!flow.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_junk_colormap_is_removed() {
        let dir = temp_dir("colormap");
        let store = store_in(&dir, Arc::new(NoFetch), Arc::default());
        let file = store.inner.colormap_path();
        std::fs::write(&file, b"<html>502 Bad Gateway</html>").unwrap();
        assert!(cached_colormap(&file).is_none());
        assert!(!file.exists());
        store::write_atomic_bytes(&file, colormap_xml(300).as_bytes()).unwrap();
        assert_eq!(cached_colormap(&file).unwrap().len(), 300);
        assert!(file.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_download_is_tried_three_times_then_left_for_ten_minutes() {
        let dir = temp_dir("failed");
        let clock = Arc::new(FakeClock::default());
        let table = Arc::new(Table::default());
        let store = store_in(&dir, table.clone(), clock.clone());
        store.set_wait(true);
        let (date, now) = (T, T + 40.0 * 86400.0);
        let home = crate::astronomy::point(45.0, 10.0); // over Europe: GridSat
        assert!(store.request(date, home, 3.0, now).is_none());
        assert_eq!(table.asked.lock().unwrap().len(), 3);
        // the clock only moved by the waits after each try (1, 2 and 3 seconds)
        assert!(clock.now() - SystemClock.now() < 7.0);
        clock.advance(FAILED_WAIT / 2.0);
        assert!(store.request(date, home, 3.0, now).is_none());
        assert_eq!(table.asked.lock().unwrap().len(), 3);
        clock.advance(FAILED_WAIT);
        assert!(store.request(date, home, 3.0, now).is_none());
        assert_eq!(table.asked.lock().unwrap().len(), 6);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The caller's textures, as an adapter keeps them: `changes` applied in order.
    fn apply(store: &CloudStore, textures: &mut HashSet<Frame>) {
        for change in store.changes() {
            match change {
                Change::Upload(k, _) => {
                    textures.insert(k);
                }
                Change::Drop(k) => {
                    textures.remove(&k);
                }
            }
        }
    }

    #[test]
    fn the_frames_a_moment_names_are_uploaded_and_not_dropped_by_its_changes() {
        let dir = temp_dir("resident");
        let store = store_in(&dir, Arc::new(NoFetch), Arc::default());
        let step = Source::Gibs.step();
        for k in 0..12 {
            whole_map(&store, map_key(T + k as f64 * step));
            whole_flow(&store, flow_key(T + k as f64 * step));
        }
        let now = T + 10.0 * 86400.0;
        let mut textures = HashSet::new();
        // a time-lapse jumping about while the first moment is shown again now and then: the
        // frames in use stay, the ones used longest ago go, and never one a moment names
        let mut seed = 7u32;
        for i in 0..80 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            let k = if i % 3 == 0 { 0 } else { (seed >> 16) % 11 };
            let m = store.request(T + k as f64 * step + 60.0, pacific(), 3.0, now).expect("cached");
            apply(&store, &mut textures);
            assert!([m.a, m.b, m.flow].iter().all(|f| textures.contains(f)), "request {i} named a frame its changes dropped");
            assert!(textures.len() <= RESIDENT);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn frames_made_in_the_background_arrive_on_a_later_call() {
        let dir = temp_dir("background");
        let table = Arc::new(Table::default());
        let store = store_in(&dir, table.clone(), Arc::default());
        let step = Source::Gibs.step();
        gibs_answers(&table, T, 0b111);
        let later: Vec<(String, Vec<u8>)> = gibs_urls(T + step).into_iter().map(|(url, _)| (url, frame_png([0, 0, 90, 255]))).collect();
        table.answers.lock().unwrap().extend(later);
        let now = T + 10.0 * 86400.0;
        assert!(store.request(T, pacific(), 3.0, now).is_none());
        assert!(store.changes().is_empty(), "nothing is ready on the first call");
        let mut textures = HashSet::new();
        let mut moment = None;
        for _ in 0..3000 {
            moment = store.request(T, pacific(), 3.0, now);
            apply(&store, &mut textures);
            if moment.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let m = moment.expect("made by the workers");
        assert!([m.a, m.b, m.flow].iter().all(|f| textures.contains(f)));
        // each address once: the colormap and the three satellites' frames at both times
        let asked = table.asked.lock().unwrap().clone();
        let unique: HashSet<&String> = asked.iter().collect();
        assert_eq!((asked.len(), unique.len()), (7, 7));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_clock_set_back_doesnt_hold_off_a_failed_frame() {
        let dir = temp_dir("clock-back-failed");
        let clock = Arc::new(FakeClock::default());
        let table = Arc::new(Table::default());
        let store = store_in(&dir, table.clone(), clock.clone());
        store.set_wait(true);
        let (date, now) = (T, T + 40.0 * 86400.0);
        let home = crate::astronomy::point(45.0, 10.0); // over Europe: GridSat
        assert!(store.request(date, home, 3.0, now).is_none());
        assert_eq!(table.asked.lock().unwrap().len(), 3);
        // set back a day: the failure is now stamped in the future, and counts as long ago
        clock.advance(-86400.0);
        assert!(store.request(date, home, 3.0, now).is_none());
        assert_eq!(table.asked.lock().unwrap().len(), 6);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_clock_set_back_delays_a_partial_maps_retry_by_an_hour_at_most() {
        let dir = temp_dir("clock-back-retry");
        let clock = Arc::new(FakeClock::default());
        let table = Arc::new(Table::default());
        let store = store_in(&dir, table.clone(), clock.clone());
        store.set_wait(true);
        let step = Source::Gibs.step();
        gibs_answers(&table, T, 0b011);
        assert!(store.inner.produce(Layer::Map, Source::Gibs, T));
        whole_map(&store, map_key(T + step));
        whole_flow(&store, flow_key(T));
        let now = T + 10.0 * 86400.0;
        assert!(store.request(T, pacific(), 3.0, now).is_some());
        table.asked.lock().unwrap().clear();
        // set back a day: the retry, due an hour after loading, is brought in to an hour from now
        clock.advance(-86400.0);
        assert!(store.request(T, pacific(), 3.0, now).is_some());
        assert!(table.asked.lock().unwrap().is_empty());
        clock.advance(HOUR + 1.0);
        gibs_answers(&table, T, 0b111);
        store.request(T, pacific(), 3.0, now);
        assert!(!table.asked.lock().unwrap().is_empty(), "retried an hour after the jump");
        assert!(store.inner.read_note(T).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn decoded_pngs_match_what_was_encoded() {
        let px: Vec<u8> = (0..64u32 * 32).map(|i| (i * 7 % 256) as u8).collect();
        let png = png_codec::encode_gray(64, 32, &px).unwrap();
        assert_eq!(png_codec::decode(&png, false), Some((64, 32, px.clone())));
        let rgba = png_codec::decode(&png, true).unwrap().2;
        assert_eq!(&rgba[4..8], &[px[1], px[1], px[1], 255]);
        let scaled = decode_rgba(&frame_png([1, 2, 3, 4]), 8, 4).unwrap();
        assert_eq!(scaled, [1, 2, 3, 4].repeat(32));
    }
}
