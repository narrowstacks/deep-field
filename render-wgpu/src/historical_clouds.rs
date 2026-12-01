//! Real clouds for past moments (see deepfield_core::cloud_history for the sources and how the
//! maps and the motion between them are made): this downloads the frames, caches the maps and
//! flows in the `history` folder of Live Earth's cache (live_earth_feeds::directory), and uploads them for the shader. The cache
//! files are the same as the Mac's (gray PNG maps, raw little-endian float32 flows). Each is saved
//! whole or not at all (store::write_atomic_bytes), checked when read (a bad one is removed and
//! made again), and the folder is kept under cloud_history::CACHE_MAX_BYTES. A GIBS map made
//! while some satellites didn't answer shows at once and is fetched again later (see
//! cloud_history::Partial).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub use deepfield_core::cloud_history::*;

use crate::earth_maps::{self, Image};
use crate::live_earth_feeds::DownloadError;
use deepfield_core::download_limits as limits;
use deepfield_core::store;

/// What the shader needs for one moment: the frames either side, the motion between them, and
/// how far between them the moment is (0 at `a`, 1 at `b`).
pub struct Moment {
    pub a: Rc<wgpu::Texture>,
    pub b: Rc<wgpu::Texture>,
    pub flow: Rc<wgpu::Texture>,
    pub fraction: f32,
}

pub fn directory() -> PathBuf {
    crate::live_earth_feeds::directory().join("history")
}

// MARK: the moment's textures

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Map,
    Flow,
}

fn file_path(dir: &Path, kind: Kind, source: Source, t: f64) -> PathBuf {
    join(dir, &deepfield_core::cloud_history::file_name(source, t, kind == Kind::Map))
}

/// The note beside a GIBS map made from only some satellites.
fn note_path(dir: &Path, t: f64) -> PathBuf {
    join(dir, &partial_file_name(Source::Gibs, t))
}

/// A shared "source/file" name under `dir`, joined a part at a time so Windows gets its own
/// separator.
fn join(dir: &Path, name: &str) -> PathBuf {
    name.split('/').fold(dir.to_path_buf(), |dir, part| dir.join(part))
}

fn key(kind: Kind, source: Source, t: f64) -> String {
    format!("{}-{}-{}", source.raw(), if kind == Kind::Map { "map" } else { "flow" }, t as i64)
}

/// What reading a cached file found.
enum Cached<T> {
    Ready(T),
    /// No file: make it.
    Missing,
    /// A bad file, just removed: make it again.
    Damaged,
    /// A good file this machine can't use right now (a read refused, a map too big for the GPU):
    /// try again later rather than remake it.
    Unusable,
}

/// A cached file's contents.
enum Contents {
    Map(Image),
    Flow(Vec<u8>),
}

/// A cached file's contents, checked: a map decoded at map size, or a flow's bytes. A file that
/// is cut short or doesn't decode is removed, so it is made again instead of failing forever;
/// a good one is marked as used, so trimming the folder keeps it.
fn read_cached(path: &Path, kind: Kind) -> Cached<Contents> {
    let data = match std::fs::read(path) {
        Ok(data) => data,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Cached::Missing,
        Err(_) => return Cached::Unusable,
    };
    let read = match kind {
        Kind::Map if map_file_ok(&data) => earth_maps::decode(&data, false)
            .filter(|img| img.width as usize == MAP_WIDTH && img.height as usize == MAP_HEIGHT)
            .map(Contents::Map),
        Kind::Flow if flow_file_ok(&data) => Some(Contents::Flow(data)),
        _ => None,
    };
    match read {
        Some(contents) => {
            store::touch(path);
            Cached::Ready(contents)
        }
        None => {
            deepfield_core::log_warn!("cloud history file {} is damaged, fetching it again", path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default());
            let _ = std::fs::remove_file(path);
            Cached::Damaged
        }
    }
}

/// What the background workers share with the render thread.
#[derive(Default)]
struct Shared {
    pending: HashSet<String>,
    failed: HashMap<String, Instant>,
    colormap: Option<Arc<HashMap<u32, f32>>>,
    /// Keys a worker made a file for in this run, so one that then fails to load isn't fetched
    /// again on every frame.
    produced: HashSet<String>,
    /// Keys whose files a retry replaced, for the render thread to drop and load again.
    stale: Vec<String>,
    /// Set while prefetching, which trims once at the end instead of after every file (a span
    /// near the cap would otherwise remove its own first maps before their flows were made).
    defer_trim: bool,
    /// The earliest each partial map may be fetched again, set by every retry, so a note that
    /// can't be saved (a full disk, a locked file) can't make the retries run back to back.
    next_retry: HashMap<String, Instant>,
    /// Counts partial maps replaced, so a flow worked out from the old map isn't saved after the
    /// retry removed it.
    map_generation: u64,
}

pub struct HistoricalClouds {
    dir: PathBuf,
    shared: Arc<Mutex<Shared>>,
    textures: RefCell<HashMap<String, Rc<wgpu::Texture>>>,
    order: RefCell<Vec<String>>,
    /// Loaded GIBS maps made from only some satellites, and when to fetch each again.
    partial: RefCell<HashMap<String, Instant>>,
    /// Command-line renders wait for downloads; the app asks in the background and shows the
    /// usual clouds until the frames are in.
    pub blocking: Cell<bool>,
}

impl Default for HistoricalClouds {
    fn default() -> Self {
        HistoricalClouds {
            dir: directory(),
            shared: Arc::default(),
            textures: RefCell::new(HashMap::new()),
            order: RefCell::new(Vec::new()),
            partial: RefCell::new(HashMap::new()),
            blocking: Cell::new(false),
        }
    }
}

impl HistoricalClouds {
    pub fn moment(&self, date: f64, source: Source, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Moment> {
        let step = source.step();
        let t0 = (date / step).floor() * step;
        let t1 = t0 + step;
        let fraction = ((date - t0) / step) as f32;
        let a = self.texture(Kind::Map, source, t0, device, queue)?;
        let b = self.texture(Kind::Map, source, t1, device, queue)?;
        let flow = self.texture(Kind::Flow, source, t0, device, queue)?;
        Some(Moment { a, b, flow, fraction })
    }

    fn texture(&self, kind: Kind, source: Source, t: f64, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Rc<wgpu::Texture>> {
        let key = key(kind, source, t);
        self.drop_stale();
        if self.retry_due(&key) {
            if self.blocking.get() {
                retry_partial(&self.dir, t, &self.shared);
                self.drop_stale();
            } else {
                let retry = format!("{key}-retry");
                if self.shared.lock().unwrap().pending.insert(retry.clone()) {
                    let (dir, shared) = (self.dir.clone(), self.shared.clone());
                    std::thread::spawn(move || {
                        retry_partial(&dir, t, &shared);
                        shared.lock().unwrap().pending.remove(&retry);
                    });
                }
            }
        }
        if let Some(tex) = self.textures.borrow().get(&key) {
            return Some(tex.clone());
        }
        {
            let sh = self.shared.lock().unwrap();
            if sh.failed.get(&key).is_some_and(|when| when.elapsed() < Duration::from_secs(600)) {
                return None;
            }
        }
        match load_cached(&self.dir, kind, source, t, device, queue) {
            Cached::Ready(tex) => {
                if kind == Kind::Map && source == Source::Gibs {
                    self.track_partial(&key, t);
                    // a command-line render waits for the retry rather than drawing the old map
                    if self.blocking.get() && self.retry_due(&key) {
                        retry_partial(&self.dir, t, &self.shared);
                        self.drop_stale();
                        // loaded once more, not tracked again: a note that couldn't be saved would
                        // otherwise ask for the retry forever
                        if let Cached::Ready(tex) = load_cached(&self.dir, kind, source, t, device, queue) {
                            return Some(self.remember(key, tex));
                        }
                        self.shared.lock().unwrap().failed.insert(key, Instant::now());
                        return None;
                    }
                }
                return Some(self.remember(key, tex));
            }
            // without this, a file that is there but won't load would start a worker every frame;
            // so would one a worker just made that then fails to decode
            Cached::Unusable => {
                self.shared.lock().unwrap().failed.insert(key, Instant::now());
                return None;
            }
            Cached::Damaged if self.shared.lock().unwrap().produced.contains(&key) => {
                self.shared.lock().unwrap().failed.insert(key, Instant::now());
                return None;
            }
            Cached::Missing | Cached::Damaged => {}
        }
        if self.blocking.get() {
            if produce(&self.dir, kind, source, t, &self.shared) {
                if let Cached::Ready(tex) = load_cached(&self.dir, kind, source, t, device, queue) {
                    return Some(self.remember(key, tex));
                }
            }
            self.shared.lock().unwrap().failed.insert(key, Instant::now());
            return None;
        }
        let start = self.shared.lock().unwrap().pending.insert(key.clone());
        if start {
            let (dir, shared) = (self.dir.clone(), self.shared.clone());
            std::thread::spawn(move || {
                let made = produce(&dir, kind, source, t, &shared);
                let mut sh = shared.lock().unwrap();
                sh.pending.remove(&key);
                if made {
                    sh.produced.insert(key);
                } else {
                    sh.failed.insert(key, Instant::now());
                }
            });
        }
        None
    }

    /// Drops the textures a retry replaced on disk, so they load again.
    fn drop_stale(&self) {
        let stale = std::mem::take(&mut self.shared.lock().unwrap().stale);
        for k in stale {
            self.textures.borrow_mut().remove(&k);
            self.order.borrow_mut().retain(|o| *o != k);
            self.partial.borrow_mut().remove(&k);
        }
    }

    /// Whether a loaded partial map is due to be fetched again (once: it's tracked again when it
    /// reloads after the retry).
    fn retry_due(&self, key: &str) -> bool {
        let mut partial = self.partial.borrow_mut();
        if partial.get(key).is_some_and(|due| *due <= Instant::now()) {
            partial.remove(key);
            return true;
        }
        false
    }

    /// Notes when to fetch a just-loaded GIBS map again, if it was made from only some satellites.
    fn track_partial(&self, key: &str, t: f64) {
        let Some((note, age)) = read_note(&self.dir, t) else { return };
        if let Some(wait) = note.retry_in(age) {
            let mut due = Instant::now() + Duration::from_secs_f64(wait);
            if let Some(&next) = self.shared.lock().unwrap().next_retry.get(key) {
                due = due.max(next);
            }
            self.partial.borrow_mut().insert(key.to_string(), due);
        }
    }

    fn remember(&self, key: String, tex: wgpu::Texture) -> Rc<wgpu::Texture> {
        let tex = Rc::new(tex);
        let mut textures = self.textures.borrow_mut();
        let mut order = self.order.borrow_mut();
        textures.insert(key.clone(), tex.clone());
        order.retain(|k| *k != key);
        order.push(key);
        // a time-lapse walks through frames; keep the last few
        while order.len() > 12 {
            let old = order.remove(0);
            textures.remove(&old);
        }
        tex
    }
}

fn load_cached(dir: &Path, kind: Kind, source: Source, t: f64, device: &wgpu::Device, queue: &wgpu::Queue) -> Cached<wgpu::Texture> {
    let data = match read_cached(&file_path(dir, kind, source, t), kind) {
        Cached::Ready(Contents::Map(img)) if earth_maps::fits_device(device, &img) => return Cached::Ready(earth_maps::upload(device, queue, img, true)),
        Cached::Ready(Contents::Map(_)) => return Cached::Unusable,
        Cached::Ready(Contents::Flow(flow)) => flow,
        Cached::Missing => return Cached::Missing,
        Cached::Damaged => return Cached::Damaged,
        Cached::Unusable => return Cached::Unusable,
    };
    // half floats, since 32-bit float textures can't be filtered without an extra feature; the
    // motion is a few hundredths of the map at most, so they keep it to well under a texel
    let half: Vec<u16> = data.chunks(4).map(|c| f32_to_f16(f32::from_le_bytes(c.try_into().unwrap()))).collect();
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("cloud flow"),
        size: wgpu::Extent3d { width: FLOW_WIDTH as u32, height: FLOW_HEIGHT as u32, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rg16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        bytemuck::cast_slice(&half),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(FLOW_WIDTH as u32 * 4), rows_per_image: Some(FLOW_HEIGHT as u32) },
        wgpu::Extent3d { width: FLOW_WIDTH as u32, height: FLOW_HEIGHT as u32, depth_or_array_layers: 1 },
    );
    Cached::Ready(tex)
}

/// An f32 as IEEE half-float bits, rounded to nearest even.
fn f32_to_f16(v: f32) -> u16 {
    let b = v.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let exp = ((b >> 23) & 0xFF) as i32;
    let man = b & 0x7F_FFFF;
    if exp == 0xFF {
        return sign | 0x7C00 | if man != 0 { 0x200 } else { 0 };
    }
    let e = exp - 127 + 15;
    if e >= 0x1F {
        return sign | 0x7C00;
    }
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        let m = man | 0x80_0000;
        let shift = (14 - e) as u32;
        let half = m >> shift;
        let rem = m & ((1 << shift) - 1);
        let mid = 1 << (shift - 1);
        let round = if rem > mid || (rem == mid && half & 1 == 1) { 1 } else { 0 };
        return sign | (half + round) as u16;
    }
    let half = ((e as u32) << 10) | (man >> 13);
    let rem = man & 0x1FFF;
    let round = if rem > 0x1000 || (rem == 0x1000 && half & 1 == 1) { 1 } else { 0 };
    sign | (half + round) as u16
}

/// Makes the file for a frame's map, or the flow from frame t to the next one, under the history
/// folder `dir`; whether a whole one is there now. One already there is kept when its size and
/// ending say it is whole (a full decode is left to the reader, which removes one that fails).
fn produce(dir: &Path, kind: Kind, source: Source, t: f64, shared: &Mutex<Shared>) -> bool {
    let path = file_path(dir, kind, source, t);
    if let Ok(data) = std::fs::read(&path) {
        if if kind == Kind::Map { map_file_ok(&data) } else { flow_file_ok(&data) } {
            return true;
        }
        let _ = std::fs::remove_file(&path);
    }
    let made = match kind {
        Kind::Map if source == Source::Gibs => {
            let Some((cover, missing)) = gibs_frames(dir, t, shared) else { return false };
            let made = write_map(&path, cover);
            if made {
                write_note(dir, t, (missing != 0).then_some(Partial { missing, tries: 1 }));
            }
            made
        }
        Kind::Map => {
            let Some(cover) = download(&gridsat_url(t), limits::GRIDSAT_MAX_BYTES).and_then(|data| gridsat_cover(&data, t)) else { return false };
            write_map(&path, cover)
        }
        Kind::Flow => {
            let next = t + source.step();
            if !(produce(dir, Kind::Map, source, t, shared) && produce(dir, Kind::Map, source, next, shared)) {
                return false;
            }
            // worked out again if a retry replaced one of the maps meanwhile (a few times at most)
            let mut written = false;
            for _ in 0..3 {
                let generation = shared.lock().unwrap().map_generation;
                let (Some(a), Some(b)) = (read_gray(&file_path(dir, Kind::Map, source, t)), read_gray(&file_path(dir, Kind::Map, source, next))) else { return false };
                let bytes: Vec<u8> = optical_flow(&a, &b).iter().flat_map(|v| v.to_le_bytes()).collect();
                // saved under the lock, so a retry either sees this flow and removes it, or this
                // sees the retry and works the flow out again
                let sh = shared.lock().unwrap();
                if sh.map_generation == generation {
                    written = store::write_atomic_bytes(&path, &bytes).is_ok();
                    break;
                }
            }
            written
        }
    };
    if made && !shared.lock().unwrap().defer_trim {
        trim(dir, None);
    }
    made
}

fn write_map(path: &Path, cover: Vec<f32>) -> bool {
    earth_maps::write_gray_png(path, MAP_WIDTH as u32, MAP_HEIGHT as u32, &finish_map(cover))
}

/// A GIBS map's partial note and its age in seconds, or None for a complete map. A note that
/// doesn't read is removed (the map then counts as complete).
fn read_note(dir: &Path, t: f64) -> Option<(Partial, f64)> {
    let path = note_path(dir, t);
    let text = std::fs::read_to_string(&path).ok()?;
    let Some(note) = Partial::parse(&text) else {
        let _ = std::fs::remove_file(&path);
        return None;
    };
    let age = std::fs::metadata(&path).and_then(|m| m.modified()).ok()
        .and_then(|m| m.elapsed().ok()).map_or(0.0, |d| d.as_secs_f64());
    Some((note, age))
}

/// Saves a GIBS map's partial note, or removes it (None: the map is complete).
fn write_note(dir: &Path, t: f64, note: Option<Partial>) {
    let path = note_path(dir, t);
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
/// render thread then reloads it.
fn retry_partial(dir: &Path, t: f64, shared: &Mutex<Shared>) {
    retry_partial_with(dir, t, shared, || gibs_frames(dir, t, shared));
}

/// `retry_partial`, with the fetch passed in (tests fetch nothing).
fn retry_partial_with(dir: &Path, t: f64, shared: &Mutex<Shared>, fetch: impl FnOnce() -> Option<(Vec<f32>, u32)>) {
    let source = Source::Gibs;
    let map_key = key(Kind::Map, source, t);
    let mut stale = vec![map_key.clone()];
    shared.lock().unwrap().next_retry.insert(map_key, Instant::now() + Duration::from_secs_f64(PARTIAL_RETRY_SECONDS));
    // read again now: another process (the wallpaper and the preview, or a command-line render)
    // may have just retried it, which would show as a fresh note
    if let Some((old, _)) = read_note(dir, t).filter(|(note, age)| note.retry_in(*age) == Some(0.0)) {
        let fresh = fetch();
        let (replace, mut next) = old.retried(fresh.as_ref().map(|f| f.1));
        if replace {
            if write_map(&file_path(dir, Kind::Map, source, t), fresh.unwrap().0) {
                let mut sh = shared.lock().unwrap();
                sh.map_generation += 1;
                for flow in [t, t - source.step()] {
                    let _ = std::fs::remove_file(file_path(dir, Kind::Flow, source, flow));
                    stale.push(key(Kind::Flow, source, flow));
                }
            } else {
                next = Some(Partial { tries: old.tries + 1, ..old });
            }
        }
        write_note(dir, t, next);
    }
    shared.lock().unwrap().stale.extend(stale);
}

/// A cached map's pixels; a damaged one is removed (see `read_cached`).
fn read_gray(path: &Path) -> Option<Vec<u8>> {
    match read_cached(path, Kind::Map) {
        Cached::Ready(Contents::Map(img)) => Some(img.data),
        _ => None,
    }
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

/// Fetches every frame and flow a span needs, a few at a time, so parallel renders find them
/// all cached (`--prefetch-history`).
pub fn prefetch(start: f64, seconds: f64, source: Source) {
    let dir = directory();
    let shared = Mutex::new(Shared { defer_trim: true, ..Shared::default() });
    let step = source.step();
    let first = (start / step).floor() * step;
    let last = start + seconds;
    let mut times = Vec::new();
    let mut t = first;
    while t <= last {
        times.push(t);
        t += step;
    }
    let mut maps = times.clone();
    maps.push(t);
    parallel(&maps, 4, |t| {
        produce(&dir, Kind::Map, source, t, &shared);
    });
    parallel(&times, 4, |t| {
        produce(&dir, Kind::Flow, source, t, &shared);
    });
    // the span itself stays, even when it is more than the cap holds
    trim(&dir, Some((first, t)));
    let ok = times.iter().filter(|&&t| file_path(&dir, Kind::Flow, source, t).exists()).count();
    println!("{}: {} of {} frame pairs ready in {}", source.raw(), ok, times.len(), dir.display());
}

// MARK: files and network

/// The GIBS frames at `t` that download, as one cover map, and the satellites that didn't (bit i
/// for SATELLITES[i]); None when none did.
fn gibs_frames(dir: &Path, t: f64, shared: &Mutex<Shared>) -> Option<(Vec<f32>, u32)> {
    let cmap = load_colormap(dir, shared)?;
    let mut missing = 0;
    let mut frames: Vec<(f64, Vec<u8>)> = Vec::new();
    for (i, (url, lon)) in gibs_urls(t).into_iter().enumerate() {
        match download(&url, limits::GIBS_FRAME_MAX_BYTES).and_then(|d| decode_rgba(&d, MAP_WIDTH, MAP_HEIGHT)) {
            Some(px) => frames.push((lon, px)),
            None => missing |= 1 << i,
        }
    }
    let refs: Vec<(f64, &[u8])> = frames.iter().map(|(lon, px)| (*lon, px.as_slice())).collect();
    Some((gibs_cover(&refs, &cmap, t)?, missing))
}

/// A downloaded PNG as RGBA at exactly w x h (nearest-neighbor if it came back another size,
/// since exact colors are looked up in the colormap).
fn decode_rgba(data: &[u8], w: usize, h: usize) -> Option<Vec<u8>> {
    let img = earth_maps::decode(data, true)?;
    let (iw, ih) = (img.width as usize, img.height as usize);
    if iw == w && ih == h {
        return Some(img.data);
    }
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        let sy = (y * ih / h).min(ih - 1);
        for x in 0..w {
            let sx = (x * iw / w).min(iw - 1);
            out[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&img.data[(sy * iw + sx) * 4..(sy * iw + sx) * 4 + 4]);
        }
    }
    Some(out)
}

/// GIBS paints its infrared frames with a color scale; its colormap gives the temperature
/// (degrees C) behind each color, so the frames turn back into temperatures exactly.
/// The colormap is checked before it is saved, and a saved one that doesn't read is removed, so
/// one bad answer can't turn past clouds off until the file is deleted by hand.
fn load_colormap(dir: &Path, shared: &Mutex<Shared>) -> Option<Arc<HashMap<u32, f32>>> {
    if let Some(c) = &shared.lock().unwrap().colormap {
        return Some(c.clone());
    }
    let file = colormap_path(dir);
    let map = match cached_colormap(&file) {
        Some(map) => map,
        None => {
            let fetched = download(GIBS_COLORMAP_URL, limits::COLORMAP_MAX_BYTES)?;
            let map = colormap(&fetched)?;
            let _ = store::write_atomic_bytes(&file, &fetched);
            map
        }
    };
    let map = Arc::new(map);
    shared.lock().unwrap().colormap = Some(map.clone());
    Some(map)
}

fn colormap_path(dir: &Path) -> PathBuf {
    dir.join("band13-colormap.xml")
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

/// A GET with three tries, waiting a little longer after each failure. A too large answer is
/// final (it would be the same next time, and each try could read up to the limit). A failure is
/// logged once per address, not once per try.
fn download(url: &str, max_bytes: usize) -> Option<Vec<u8>> {
    let mut last = None;
    for attempt in 0..3 {
        match crate::live_earth_feeds::download(url, Duration::from_secs(90), max_bytes) {
            Ok(data) => return Some(data),
            Err(e @ DownloadError::TooLarge(_)) => {
                last = Some(e);
                break;
            }
            Err(e) => last = Some(e),
        }
        std::thread::sleep(Duration::from_secs(attempt + 1));
    }
    if let Some(why) = last {
        static LOGGED: Mutex<Option<HashSet<String>>> = Mutex::new(None);
        if LOGGED.lock().unwrap().get_or_insert_with(HashSet::new).insert(url.to_string()) {
            deepfield_core::log_warn!("couldn't download a cloud history frame: {why}");
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_floats() {
        assert_eq!(f32_to_f16(0.0), 0);
        assert_eq!(f32_to_f16(1.0), 0x3C00);
        assert_eq!(f32_to_f16(-2.0), 0xC000);
        assert_eq!(f32_to_f16(0.5 / 512.0), 0x1400);
        assert_eq!(f32_to_f16(65504.0), 0x7BFF);
        assert_eq!(f32_to_f16(1e-8), 0);
    }

    /// A fresh, empty history folder under the system's temp folder (never the real cache).
    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("deepfield-history-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn whole_map(path: &Path) -> Vec<u8> {
        let px: Vec<u8> = (0..MAP_WIDTH * MAP_HEIGHT).map(|i| (i % 251) as u8).collect();
        assert!(earth_maps::write_gray_png(path, MAP_WIDTH as u32, MAP_HEIGHT as u32, &px));
        px
    }

    #[test]
    fn a_whole_cached_map_and_flow_are_reused() {
        let dir = temp_dir("good");
        let (t, source) = (1_790_000_400.0, Source::Gibs);
        let map = file_path(&dir, Kind::Map, source, t);
        let px = whole_map(&map);
        let flow = file_path(&dir, Kind::Flow, source, t);
        store::write_atomic_bytes(&flow, &vec![0u8; FLOW_WIDTH * FLOW_HEIGHT * 8]).unwrap();
        assert!(matches!(read_cached(&map, Kind::Map), Cached::Ready(Contents::Map(img)) if img.data == px));
        assert!(matches!(read_cached(&flow, Kind::Flow), Cached::Ready(Contents::Flow(_))));
        // both already there, so nothing is fetched
        let shared = Mutex::new(Shared::default());
        assert!(produce(&dir, Kind::Map, source, t, &shared));
        assert!(produce(&dir, Kind::Flow, source, t, &shared));
        assert!(map.exists() && flow.exists());
        // the writes left no temporary files beside them
        assert_eq!(std::fs::read_dir(map.parent().unwrap()).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn clouds_in(dir: &Path) -> HistoricalClouds {
        HistoricalClouds { dir: dir.to_path_buf(), ..HistoricalClouds::default() }
    }

    /// A partial note for `t`, written `hours` ago.
    fn old_note(dir: &Path, t: f64, note: Partial, hours: u64) {
        write_note(dir, t, Some(note));
        let then = std::time::SystemTime::now() - Duration::from_secs(3600 * hours);
        std::fs::File::options().write(true).open(note_path(dir, t)).unwrap().set_modified(then).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_note_that_cant_be_saved_doesnt_make_retries_run_back_to_back() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("unsaved-note");
        let t = 1_790_000_400.0;
        let key = key(Kind::Map, Source::Gibs, t);
        old_note(&dir, t, Partial { missing: 0b100, tries: 1 }, 2);
        let clouds = clouds_in(&dir);
        clouds.track_partial(&key, t);
        assert!(clouds.retry_due(&key));
        // the folder turns read-only: the retry can't save the note, which stays two hours old
        let gibs = dir.join("gibs");
        std::fs::set_permissions(&gibs, std::fs::Permissions::from_mode(0o555)).unwrap();
        retry_partial_with(&dir, t, &clouds.shared, || None);
        let note = read_note(&dir, t);
        std::fs::set_permissions(&gibs, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(note.map(|n| n.0.tries), Some(1));
        // reloaded after the retry: not due again for an hour, despite the old note
        clouds.drop_stale();
        clouds.track_partial(&key, t);
        assert!(!clouds.retry_due(&key));
        let due = clouds.partial.borrow()[&key];
        assert!(due > Instant::now() + Duration::from_secs(3500));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_note_another_process_just_rewrote_isnt_retried_again() {
        let dir = temp_dir("fresh-note");
        let t = 1_790_000_400.0;
        let note = Partial { missing: 0b100, tries: 2 };
        write_note(&dir, t, Some(note));
        let shared = Mutex::new(Shared::default());
        retry_partial_with(&dir, t, &shared, || panic!("fetched a map retried a moment ago"));
        assert_eq!(read_note(&dir, t).map(|n| n.0), Some(note));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_completed_retry_replaces_the_map_and_its_flows() {
        let dir = temp_dir("complete");
        let (t, step) = (1_790_000_400.0, Source::Gibs.step());
        whole_map(&file_path(&dir, Kind::Map, Source::Gibs, t));
        for f in [t, t - step] {
            store::write_atomic_bytes(&file_path(&dir, Kind::Flow, Source::Gibs, f), &vec![0u8; FLOW_WIDTH * FLOW_HEIGHT * 8]).unwrap();
        }
        old_note(&dir, t, Partial { missing: 0b001, tries: 1 }, 2);
        let shared = Mutex::new(Shared::default());
        retry_partial_with(&dir, t, &shared, || Some((vec![0.5; MAP_WIDTH * MAP_HEIGHT], 0)));
        assert!(read_note(&dir, t).is_none() && !note_path(&dir, t).exists());
        assert!(matches!(read_cached(&file_path(&dir, Kind::Map, Source::Gibs, t), Kind::Map), Cached::Ready(Contents::Map(img)) if img.data[0] == 128));
        assert!(!file_path(&dir, Kind::Flow, Source::Gibs, t).exists() && !file_path(&dir, Kind::Flow, Source::Gibs, t - step).exists());
        let sh = shared.lock().unwrap();
        assert_eq!(sh.map_generation, 1);
        assert!(sh.stale.len() == 3 && sh.next_retry.contains_key(&key(Kind::Map, Source::Gibs, t)));
        drop(sh);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_corrupt_note_is_removed() {
        let dir = temp_dir("corrupt-note");
        let t = 1_790_000_400.0;
        store::write_atomic(&note_path(&dir, t), "<html>").unwrap();
        assert!(read_note(&dir, t).is_none());
        assert!(!note_path(&dir, t).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_partial_maps_note_is_saved_beside_it_and_removed_when_complete() {
        let dir = temp_dir("partial");
        let t = 1_790_000_400.0;
        assert!(matches!(read_cached(&file_path(&dir, Kind::Map, Source::Gibs, t), Kind::Map), Cached::Missing));
        let note = Partial { missing: 0b100, tries: 1 };
        write_note(&dir, t, Some(note));
        let path = note_path(&dir, t);
        assert_eq!(path, dir.join("gibs").join("1790000400.partial"));
        assert_eq!(Partial::parse(&std::fs::read_to_string(&path).unwrap()), Some(note));
        write_note(&dir, t, None);
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_damaged_cached_file_is_removed_not_reused() {
        let dir = temp_dir("damaged");
        let (t, source) = (1_790_000_400.0, Source::Gibs);
        let map = file_path(&dir, Kind::Map, source, t);
        whole_map(&map);
        let bytes = std::fs::read(&map).unwrap();
        // cut short
        std::fs::write(&map, &bytes[..bytes.len() / 2]).unwrap();
        assert!(matches!(read_cached(&map, Kind::Map), Cached::Damaged));
        assert!(!map.exists());
        // whole-looking (right size, closing chunk) but with its pixel data scrambled
        let mut scrambled = bytes.clone();
        let mid = scrambled.len() / 2;
        scrambled[mid..mid + 64].fill(0x5A);
        std::fs::write(&map, &scrambled).unwrap();
        assert!(matches!(read_cached(&map, Kind::Map), Cached::Damaged));
        assert!(!map.exists());
        // an error page saved under the map's name
        std::fs::write(&map, b"<html>503</html>").unwrap();
        assert!(matches!(read_cached(&map, Kind::Map), Cached::Damaged));
        assert!(!map.exists());
        // a flow of the wrong length
        let flow = file_path(&dir, Kind::Flow, source, t);
        std::fs::write(&flow, vec![0u8; 1000]).unwrap();
        assert!(matches!(read_cached(&flow, Kind::Flow), Cached::Damaged));
        assert!(!flow.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_junk_colormap_is_removed() {
        let dir = temp_dir("colormap");
        let file = colormap_path(&dir);
        std::fs::write(&file, b"<html>502 Bad Gateway</html>").unwrap();
        assert!(cached_colormap(&file).is_none());
        assert!(!file.exists());
        let entries: String = (0..300).map(|k| format!("<ColorMapEntry rgb=\"{},{},0\" value=\"[{k},{})\"/>\n", k / 256, k % 256, k + 1)).collect();
        store::write_atomic_bytes(&file, entries.as_bytes()).unwrap();
        assert_eq!(cached_colormap(&file).unwrap().len(), 300);
        assert!(file.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
