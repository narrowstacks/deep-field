//! Real clouds for past moments (see deepfield_core::cloud_history for the sources and how the
//! maps and the motion between them are made): this downloads the frames, caches the maps and
//! flows in the `history` folder of Live Earth's cache (live_earth_feeds::directory), and uploads them for the shader. The cache
//! files are the same as the Mac's (gray PNG maps, raw little-endian float32 flows).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub use deepfield_core::cloud_history::*;

use crate::earth_maps;
use crate::live_earth_feeds::DownloadError;
use deepfield_core::download_limits as limits;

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

fn file_path(kind: Kind, source: Source, t: f64) -> PathBuf {
    // the shared name is "source/file"; joined a part at a time so Windows gets its own separator
    let name = deepfield_core::cloud_history::file_name(source, t, kind == Kind::Map);
    name.split('/').fold(directory(), |dir, part| dir.join(part))
}

/// What the background workers share with the render thread.
#[derive(Default)]
struct Shared {
    pending: HashSet<String>,
    failed: HashMap<String, Instant>,
    colormap: Option<Arc<HashMap<u32, f32>>>,
}

pub struct HistoricalClouds {
    shared: Arc<Mutex<Shared>>,
    textures: RefCell<HashMap<String, Rc<wgpu::Texture>>>,
    order: RefCell<Vec<String>>,
    /// Command-line renders wait for downloads; the app asks in the background and shows the
    /// usual clouds until the frames are in.
    pub blocking: Cell<bool>,
}

impl Default for HistoricalClouds {
    fn default() -> Self {
        HistoricalClouds {
            shared: Arc::default(),
            textures: RefCell::new(HashMap::new()),
            order: RefCell::new(Vec::new()),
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
        let key = format!("{}-{}-{}", source.raw(), if kind == Kind::Map { "map" } else { "flow" }, t as i64);
        if let Some(tex) = self.textures.borrow().get(&key) {
            return Some(tex.clone());
        }
        {
            let sh = self.shared.lock().unwrap();
            if sh.failed.get(&key).is_some_and(|when| when.elapsed() < Duration::from_secs(600)) {
                return None;
            }
        }
        if let Some(tex) = load_cached(kind, source, t, device, queue) {
            return Some(self.remember(key, tex));
        }
        if self.blocking.get() {
            produce(kind, source, t, &self.shared);
            if let Some(tex) = load_cached(kind, source, t, device, queue) {
                return Some(self.remember(key, tex));
            }
            self.shared.lock().unwrap().failed.insert(key, Instant::now());
            return None;
        }
        let start = self.shared.lock().unwrap().pending.insert(key.clone());
        if start {
            let shared = self.shared.clone();
            std::thread::spawn(move || {
                produce(kind, source, t, &shared);
                let mut sh = shared.lock().unwrap();
                sh.pending.remove(&key);
                if !file_path(kind, source, t).exists() {
                    sh.failed.insert(key, Instant::now());
                }
            });
        }
        None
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

fn load_cached(kind: Kind, source: Source, t: f64, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<wgpu::Texture> {
    let path = file_path(kind, source, t);
    if !path.exists() {
        return None;
    }
    if kind == Kind::Map {
        return earth_maps::load(device, queue, &path, false);
    }
    let data = std::fs::read(&path).ok()?;
    if data.len() != FLOW_WIDTH * FLOW_HEIGHT * 8 {
        return None;
    }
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
        wgpu::ImageCopyTexture { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        bytemuck::cast_slice(&half),
        wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(FLOW_WIDTH as u32 * 4), rows_per_image: Some(FLOW_HEIGHT as u32) },
        wgpu::Extent3d { width: FLOW_WIDTH as u32, height: FLOW_HEIGHT as u32, depth_or_array_layers: 1 },
    );
    Some(tex)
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

/// Makes the file for a frame's map, or the flow from frame t to the next one.
fn produce(kind: Kind, source: Source, t: f64, shared: &Mutex<Shared>) {
    let path = file_path(kind, source, t);
    if path.exists() {
        return;
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    match kind {
        Kind::Map => {
            let cover = if source == Source::Gibs { gibs_frames(t, shared) } else {
                download(&gridsat_url(t), limits::GRIDSAT_MAX_BYTES).and_then(|data| gridsat_cover(&data, t))
            };
            let Some(cover) = cover else { return };
            let px = finish_map(cover);
            earth_maps::write_gray_png(&path, MAP_WIDTH as u32, MAP_HEIGHT as u32, &px);
        }
        Kind::Flow => {
            produce(Kind::Map, source, t, shared);
            produce(Kind::Map, source, t + source.step(), shared);
            let (Some(a), Some(b)) = (read_gray(&file_path(Kind::Map, source, t)), read_gray(&file_path(Kind::Map, source, t + source.step()))) else { return };
            let flow = optical_flow(&a, &b);
            let bytes: Vec<u8> = flow.iter().flat_map(|v| v.to_le_bytes()).collect();
            let tmp = path.with_extension("tmp");
            if std::fs::write(&tmp, bytes).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }
}

fn read_gray(path: &std::path::Path) -> Option<Vec<u8>> {
    let img = earth_maps::read(path, false)?;
    (img.width as usize == MAP_WIDTH && img.height as usize == MAP_HEIGHT).then_some(img.data)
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
    let shared = Mutex::new(Shared::default());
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
    parallel(&maps, 4, |t| produce(Kind::Map, source, t, &shared));
    parallel(&times, 4, |t| produce(Kind::Flow, source, t, &shared));
    let ok = times.iter().filter(|&&t| file_path(Kind::Flow, source, t).exists()).count();
    println!("{}: {} of {} frame pairs ready in {}", source.raw(), ok, times.len(), directory().display());
}

// MARK: files and network

/// The GIBS frames at `t` that download, as one cover map.
fn gibs_frames(t: f64, shared: &Mutex<Shared>) -> Option<Vec<f32>> {
    let cmap = load_colormap(shared)?;
    let frames: Vec<(f64, Vec<u8>)> = gibs_urls(t)
        .into_iter()
        .filter_map(|(url, lon)| Some((lon, decode_rgba(&download(&url, limits::GIBS_FRAME_MAX_BYTES)?, MAP_WIDTH, MAP_HEIGHT)?)))
        .collect();
    let refs: Vec<(f64, &[u8])> = frames.iter().map(|(lon, px)| (*lon, px.as_slice())).collect();
    gibs_cover(&refs, &cmap, t)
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
fn load_colormap(shared: &Mutex<Shared>) -> Option<Arc<HashMap<u32, f32>>> {
    if let Some(c) = &shared.lock().unwrap().colormap {
        return Some(c.clone());
    }
    let file = directory().join("band13-colormap.xml");
    let mut data = std::fs::read(&file).ok();
    if data.is_none() {
        if let Some(fetched) = download(GIBS_COLORMAP_URL, limits::COLORMAP_MAX_BYTES) {
            let _ = std::fs::create_dir_all(directory());
            let _ = std::fs::write(&file, &fetched);
            data = Some(fetched);
        }
    }
    let map = parse_colormap(&String::from_utf8(data?).ok()?);
    if map.len() <= 100 {
        return None;
    }
    let map = Arc::new(map);
    shared.lock().unwrap().colormap = Some(map.clone());
    Some(map)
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
            eprintln!("deepfield: couldn't download a cloud history frame: {why}");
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
}
