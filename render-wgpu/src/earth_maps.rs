//! The Earth maps, made by `Design/Earth/make_earth_maps.py` (after Rendering/EarthMaps.swift):
//! NASA's Black Marble city lights and the dim ground under them (Aurora from Orbit and Live
//! Earth), Live Earth's daytime maps, the Moon, the bright star catalog and the Milky Way. Each
//! set is loaded on first use and kept by the renderer, since they're the same for every screen.
//! Also the image decoding and texture upload the live and past cloud maps share.

use std::path::{Path, PathBuf};

/// An 8-bit image: one channel (gray) or four (RGBA), rows top to bottom.
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub channels: u32,
    pub data: Vec<u8>,
}

/// The folder holding the maps: `Earth` beside the executable (where a packaged build puts
/// them), or, for a build in the repo, `Resources\Earth` found by walking up from the executable.
pub fn directory() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let exe = exe.canonicalize().unwrap_or(exe);
    let mut dir = exe.parent()?.to_path_buf();
    let beside = dir.join("Earth");
    if beside.join("night-lights.png").exists() {
        return Some(beside);
    }
    for _ in 0..6 {
        let candidate = dir.join("Resources").join("Earth");
        if candidate.join("night-lights.png").exists() {
            return Some(candidate);
        }
        if !dir.pop() {
            break;
        }
    }
    None
}

/// A file in the Earth maps folder (bundled fallbacks for Live Earth's live layers).
pub fn bundled(name: &str) -> Option<PathBuf> {
    directory().map(|d| d.join(name))
}

/// Decodes a PNG or JPEG into gray (`color` false, the luma of a color image) or RGBA.
pub fn decode(bytes: &[u8], color: bool) -> Option<Image> {
    let (w, h, ch, data) = if bytes.starts_with(b"\x89PNG") {
        decode_png(bytes)?
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        decode_jpeg(bytes)?
    } else {
        return None;
    };
    let n = w as usize * h as usize;
    let data = match (ch, color) {
        (1, false) | (4, true) => data,
        (1, true) => data.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        (4, false) => (0..n).map(|i| luma(data[4 * i], data[4 * i + 1], data[4 * i + 2])).collect(),
        _ => return None,
    };
    Some(Image { width: w, height: h, channels: if color { 4 } else { 1 }, data })
}

/// Gray from RGB, with the Rec. 601 weights a gray color space conversion uses.
fn luma(r: u8, g: u8, b: u8) -> u8 {
    (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32 + 0.5).min(255.0) as u8
}

/// PNG to 8-bit gray or RGBA (width, height, channels, pixels).
fn decode_png(bytes: &[u8]) -> Option<(u32, u32, u32, Vec<u8>)> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().ok()?;
    // the header comes first: refuse before the pixel buffer is sized from it
    let header = reader.info();
    if !deepfield_core::download_limits::image_size_ok(header.width, header.height) {
        return None;
    }
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    let (w, h) = (info.width, info.height);
    let n = w as usize * h as usize;
    let rows = |bpp: usize| -> Vec<u8> {
        // rows may carry padding past width * bpp
        let line = info.line_size;
        (0..h as usize).flat_map(|y| buf[y * line..y * line + w as usize * bpp].to_vec()).collect()
    };
    Some(match info.color_type {
        png::ColorType::Grayscale => (w, h, 1, rows(1)),
        png::ColorType::GrayscaleAlpha => {
            let px = rows(2);
            (w, h, 4, (0..n).flat_map(|i| [px[2 * i], px[2 * i], px[2 * i], px[2 * i + 1]]).collect())
        }
        png::ColorType::Rgb => {
            let px = rows(3);
            (w, h, 4, (0..n).flat_map(|i| [px[3 * i], px[3 * i + 1], px[3 * i + 2], 255]).collect())
        }
        png::ColorType::Rgba => (w, h, 4, rows(4)),
        png::ColorType::Indexed => return None, // EXPAND turns palettes into RGB(A)
    })
}

fn decode_jpeg(bytes: &[u8]) -> Option<(u32, u32, u32, Vec<u8>)> {
    let mut dec = jpeg_decoder::Decoder::new(std::io::Cursor::new(bytes));
    dec.read_info().ok()?;
    let info = dec.info()?;
    let (w, h) = (info.width as u32, info.height as u32);
    if !deepfield_core::download_limits::image_size_ok(w, h) {
        return None;
    }
    // jpeg-decoder's own buffer cap is only checked after decoding, so this header check is the
    // guard: the decoder allocates from these dimensions.
    let px = dec.decode().ok()?;
    let n = w as usize * h as usize;
    Some(match info.pixel_format {
        jpeg_decoder::PixelFormat::L8 => (w, h, 1, px),
        jpeg_decoder::PixelFormat::RGB24 => (w, h, 4, (0..n).flat_map(|i| [px[3 * i], px[3 * i + 1], px[3 * i + 2], 255]).collect()),
        jpeg_decoder::PixelFormat::CMYK32 => (w, h, 4, (0..n).flat_map(|i| {
            let (c, m, y, k) = (px[4 * i] as u32, px[4 * i + 1] as u32, px[4 * i + 2] as u32, px[4 * i + 3] as u32);
            [(c * k / 255) as u8, (m * k / 255) as u8, (y * k / 255) as u8, 255]
        }).collect()),
        jpeg_decoder::PixelFormat::L16 => (w, h, 1, px.chunks(2).map(|c| c[0]).collect()),
    })
}

pub fn read(path: &Path, color: bool) -> Option<Image> {
    decode(&std::fs::read(path).ok()?, color)
}

/// 8-bit gray pixels as a PNG file, saved with store::write_atomic_bytes: a reader never sees half
/// a file, and the wallpaper and the settings preview writing the same map at once don't share a
/// temporary file.
pub fn write_gray_png(path: &Path, w: u32, h: u32, px: &[u8]) -> bool {
    let mut out = Vec::new();
    let encoded = (|| -> Option<()> {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Grayscale);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().ok()?;
        writer.write_image_data(px).ok()?;
        writer.finish().ok()
    })()
    .is_some();
    encoded && deepfield_core::store::write_atomic_bytes(path, &out).is_ok()
}

/// The widest or tallest texture the device makes, so an image it can't hold is refused rather
/// than panicking in `create_texture`.
pub fn fits_device(device: &wgpu::Device, img: &Image) -> bool {
    let max = device.limits().max_texture_dimension_2d;
    img.width <= max && img.height <= max
}

/// Uploads an image with a full mip chain: gray into r8, color into sRGB rgba8 (so sampling
/// returns linear light). The mips are box filtered on the CPU, color in linear light (Metal's
/// generateMipmaps does the same for an sRGB texture).
pub fn upload(device: &wgpu::Device, queue: &wgpu::Queue, img: &Image, mipmapped: bool) -> wgpu::Texture {
    let color = img.channels == 4;
    let levels = if mipmapped { 32 - img.width.max(img.height).leading_zeros() } else { 1 };
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("earth map"),
        size: wgpu::Extent3d { width: img.width, height: img.height, depth_or_array_layers: 1 },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: if color { wgpu::TextureFormat::Rgba8UnormSrgb } else { wgpu::TextureFormat::R8Unorm },
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let to_linear: Vec<f32> = (0..256).map(|i| srgb_to_linear(i as f32 / 255.0)).collect();
    let (mut w, mut h) = (img.width, img.height);
    let mut level = img.data.clone();
    for mip in 0..levels {
        write_level(queue, &tex, mip, w, h, img.channels, &level);
        if mip + 1 == levels {
            break;
        }
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let ch = img.channels as usize;
        let mut next = vec![0u8; nw as usize * nh as usize * ch];
        for y in 0..nh as usize {
            let (y0, y1) = ((2 * y).min(h as usize - 1), (2 * y + 1).min(h as usize - 1));
            for x in 0..nw as usize {
                let (x0, x1) = ((2 * x).min(w as usize - 1), (2 * x + 1).min(w as usize - 1));
                for c in 0..ch {
                    let at = |xx: usize, yy: usize| level[(yy * w as usize + xx) * ch + c];
                    let v = if color && c < 3 {
                        let s = to_linear[at(x0, y0) as usize] + to_linear[at(x1, y0) as usize]
                              + to_linear[at(x0, y1) as usize] + to_linear[at(x1, y1) as usize];
                        (linear_to_srgb(s * 0.25) * 255.0 + 0.5) as u8
                    } else {
                        ((at(x0, y0) as u32 + at(x1, y0) as u32 + at(x0, y1) as u32 + at(x1, y1) as u32 + 2) / 4) as u8
                    };
                    next[(y * nw as usize + x) * ch + c] = v;
                }
            }
        }
        level = next;
        w = nw;
        h = nh;
    }
    tex
}

fn write_level(queue: &wgpu::Queue, tex: &wgpu::Texture, mip: u32, w: u32, h: u32, channels: u32, data: &[u8]) {
    queue.write_texture(
        wgpu::ImageCopyTexture { texture: tex, mip_level: mip, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        data,
        wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(w * channels), rows_per_image: Some(h) },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn linear_to_srgb(c: f32) -> f32 {
    let c = c.max(0.0).min(1.0);
    if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

/// A file into a mipmapped texture, or None when it's missing or unreadable.
pub fn load(device: &wgpu::Device, queue: &wgpu::Queue, path: &Path, color: bool) -> Option<wgpu::Texture> {
    let img = read(path, color)?;
    if !fits_device(device, &img) {
        deepfield_core::log_warn!("{} is {}x{}, more than this GPU's textures hold", path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default(), img.width, img.height);
        return None;
    }
    Some(upload(device, queue, &img, true))
}

/// City lights and the ground under them.
pub struct NightTextures {
    pub lights: wgpu::Texture,
    pub ground: wgpu::Texture,
}

pub fn night(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<NightTextures> {
    let dir = directory();
    let maps = dir.as_ref().and_then(|d| Some(NightTextures {
        lights: load(device, queue, &d.join("night-lights.png"), false)?,
        ground: load(device, queue, &d.join("night-ground.png"), false)?,
    }));
    if maps.is_none() {
        deepfield_core::log_warn!("Earth maps not found, the Aurora scene draws a made-up Earth");
    }
    maps
}

/// Live Earth's daytime surface (January and July), open water and the Moon.
pub struct DayTextures {
    pub january: wgpu::Texture,
    pub july: wgpu::Texture,
    pub water: wgpu::Texture,
    pub moon: wgpu::Texture,
}

pub fn day(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<DayTextures> {
    let dir = directory();
    let maps = dir.as_ref().and_then(|d| Some(DayTextures {
        january: load(device, queue, &d.join("day-jan.jpg"), true)?,
        july: load(device, queue, &d.join("day-jul.jpg"), true)?,
        water: load(device, queue, &d.join("water.png"), false)?,
        moon: load(device, queue, &d.join("moon.png"), false)?,
    }));
    if maps.is_none() {
        deepfield_core::log_warn!("daytime Earth maps not found, Live Earth draws a made-up Earth");
    }
    maps
}

/// The real sky for Live Earth: the bright star catalog splatted into an equirectangular map
/// (column 0 at right ascension 0, increasing east; row 0 at declination +90), and the Milky
/// Way's glow on the same grid.
pub struct SkyTextures {
    pub stars: wgpu::Texture,
    pub milky_way: wgpu::Texture,
}

pub use deepfield_core::star_map::{star_pixels, STAR_MAP_WIDTH};

pub fn sky(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<SkyTextures> {
    let dir = directory();
    let maps = dir.as_ref().and_then(|d| Some(SkyTextures {
        stars: star_map(device, queue, &d.join("stars.bin"))?,
        milky_way: load(device, queue, &d.join("milkyway.jpg"), true)?,
    }));
    if maps.is_none() {
        deepfield_core::log_warn!("star catalog not found, Live Earth shows the usual starfield");
    }
    maps
}

fn star_map(device: &wgpu::Device, queue: &wgpu::Queue, path: &Path) -> Option<wgpu::Texture> {
    let pixels = star_pixels(&std::fs::read(path).ok()?)?;
    let (w, h) = (STAR_MAP_WIDTH as u32, STAR_MAP_WIDTH as u32 / 2);
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("star map"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    write_level(queue, &tex, 0, w, h, 4, &pixels);
    Some(tex)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A gray PNG whose header says `w` x `h` but carries almost no data.
    fn forged_png(w: u32, h: u32) -> Vec<u8> {
        fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
            out.extend((data.len() as u32).to_be_bytes());
            out.extend(kind);
            out.extend(data);
            let mut crc = !0u32;
            for &b in kind.iter().chain(data) {
                crc ^= b as u32;
                for _ in 0..8 {
                    crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
                }
            }
            out.extend((!crc).to_be_bytes());
        }
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend(w.to_be_bytes());
        ihdr.extend(h.to_be_bytes());
        ihdr.extend([8, 0, 0, 0, 0]);
        chunk(&mut out, b"IHDR", &ihdr);
        chunk(&mut out, b"IDAT", &[0x78, 0x9c, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01]);
        chunk(&mut out, b"IEND", &[]);
        out
    }

    fn gray_png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Grayscale);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&vec![9u8; (w * h) as usize]).unwrap();
        out
    }

    #[test]
    fn a_forged_png_header_is_refused_before_allocating() {
        // 60000 x 60000 would be 3.6 GB; the decoder must say no from the header alone
        assert!(decode(&forged_png(60000, 60000), false).is_none());
        assert!(decode(&forged_png(8193, 1), false).is_none());
        assert!(decode(&forged_png(u32::MAX >> 1, u32::MAX >> 1), false).is_none());
    }

    #[test]
    fn normal_pngs_decode() {
        let img = decode(&gray_png(512, 256), false).unwrap();
        assert_eq!((img.width, img.height, img.channels, img.data.len()), (512, 256, 1, 512 * 256));
        let img = decode(&gray_png(8192, 8), true).unwrap();
        assert_eq!(img.data.len(), 8192 * 8 * 4);
    }

    #[test]
    fn an_oversized_jpeg_header_is_refused() {
        // SOI, SOF0 (baseline, 8 bit, 60000 x 60000, one component), then nothing else
        let jpeg = [0xFF, 0xD8, 0xFF, 0xC0, 0, 11, 8, 0xEA, 0x60, 0xEA, 0x60, 1, 1, 0x11, 0, 0xFF, 0xD9];
        // the header does parse, so it is the size check that says no
        let mut dec = jpeg_decoder::Decoder::new(std::io::Cursor::new(&jpeg[..]));
        dec.read_info().unwrap();
        assert_eq!(dec.info().unwrap().width, 60000);
        assert!(decode(&jpeg, false).is_none());
    }

    #[test]
    fn finds_the_repo_maps_and_decodes_them() {
        // the test binary lives under target, so the walk up reaches Resources\Earth
        let Some(dir) = directory() else { return };
        let g = read(&dir.join("aurora-fallback.png"), false).unwrap();
        assert_eq!((g.width, g.height, g.channels), (360, 181, 1));
        let c = read(&dir.join("milkyway.jpg"), true).unwrap();
        assert_eq!((c.width, c.height, c.channels), (1024, 512, 4));
        let stars = star_pixels(&std::fs::read(dir.join("stars.bin")).unwrap()).unwrap();
        assert!(stars.chunks(4).filter(|p| p[3] > 0).count() > 5000);
    }
}
