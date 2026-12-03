//! Real clouds for past moments: the wgpu adapter for the core's cloud history store
//! (deepfield_core::cloud_history::store), which picks the source, fetches, caches, retries and
//! trims. This gives it the HTTP client (live_earth_feeds::download) and the folder, the `history`
//! folder of Live Earth's cache (live_earth_feeds::directory), and turns the maps and flows it
//! hands back into textures for the shader.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use deepfield_core::cloud_history::store::{Change, CloudStore, Fetch, FetchError, Frame, Layer, SystemClock};
use deepfield_core::cloud_history::{FLOW_HEIGHT, FLOW_WIDTH, MAP_HEIGHT, MAP_WIDTH};
use glam::DVec3;

use crate::earth_maps::{self, Image};
use crate::live_earth_feeds::DownloadError;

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

/// The store's network: the GET Live Earth's feeds use.
struct Http;

impl Fetch for Http {
    fn get(&self, url: &str, max_bytes: usize, timeout: f64) -> Result<Vec<u8>, FetchError> {
        crate::live_earth_feeds::download(url, Duration::from_secs_f64(timeout), max_bytes).map_err(|e| match e {
            DownloadError::TooLarge(n) => FetchError::TooLarge(n),
            DownloadError::Failed(why) => FetchError::Failed(why),
        })
    }
}

fn open(dir: PathBuf) -> CloudStore {
    CloudStore::open(dir, Arc::new(Http), Arc::new(SystemClock))
}

pub struct HistoricalClouds {
    store: CloudStore,
    textures: RefCell<HashMap<Frame, Rc<wgpu::Texture>>>,
}

impl Default for HistoricalClouds {
    fn default() -> Self {
        HistoricalClouds { store: open(directory()), textures: RefCell::default() }
    }
}

impl HistoricalClouds {
    /// Command-line renders wait for downloads; the app asks in the background and shows the
    /// usual clouds until the frames are in.
    pub fn set_blocking(&self, blocking: bool) {
        self.store.set_wait(blocking);
    }

    /// The textures for `date` seen from above `home` at `distance` Earth radii, at wall-clock
    /// `now`; None when the moment is too recent for past clouds or its frames are still coming.
    pub fn moment(&self, date: f64, home: DVec3, distance: f64, now: f64, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Moment> {
        let moment = self.store.request(date, home, distance, now);
        let mut textures = self.textures.borrow_mut();
        for change in self.store.changes() {
            match change {
                Change::Upload(frame, bytes) => match upload(frame.layer, bytes, device, queue) {
                    Some(tex) => {
                        textures.insert(frame, Rc::new(tex));
                    }
                    // tried again later, as a failed download is
                    None => {
                        textures.remove(&frame);
                        self.store.forget(frame);
                    }
                },
                Change::Drop(frame) => {
                    textures.remove(&frame);
                }
            }
        }
        let m = moment?;
        Some(Moment { a: textures.get(&m.a)?.clone(), b: textures.get(&m.b)?.clone(), flow: textures.get(&m.flow)?.clone(), fraction: m.fraction })
    }
}

/// A map as a mipmapped gray texture, or a flow as a two-channel half-float one. None for a map
/// the device can't hold, which no device is: wgpu's smallest texture limit is 2048.
fn upload(layer: Layer, bytes: Vec<u8>, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<wgpu::Texture> {
    if layer == Layer::Map {
        let img = Image { width: MAP_WIDTH as u32, height: MAP_HEIGHT as u32, channels: 1, data: bytes };
        return earth_maps::fits_device(device, &img).then(|| earth_maps::upload(device, queue, img, true));
    }
    // half floats, since 32-bit float textures can't be filtered without an extra feature; the
    // motion is a few hundredths of the map at most, so they keep it to well under a texel
    let half: Vec<u16> = bytes.chunks(4).map(|c| f32_to_f16(f32::from_le_bytes(c.try_into().unwrap()))).collect();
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

/// Fetches every frame and flow a span needs, so parallel renders find them all cached
/// (`--prefetch-history`). False when the span's start is too recent for past clouds.
pub fn prefetch(start: f64, seconds: f64, home: DVec3, distance: f64, now: f64) -> bool {
    let store = open(directory());
    let Some(done) = store.prefetch(start, seconds, home, distance, now) else { return false };
    println!("{}: {} of {} frame pairs ready in {}", done.source.raw(), done.ready, done.pairs, store.dir().display());
    true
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
