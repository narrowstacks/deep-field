//! Offscreen frames: one frame's cells, a transition partway, snapshots upscaled like the live
//! wallpaper, and PNG output (Rendering/FrameCapture.swift).

use std::collections::HashMap;

use crate::config::WallpaperConfig;
use crate::events::EventSchedule;
use crate::renderer::Renderer;
use crate::transition::TransitionStyle;

/// One frame at the shaded size (screen size / pixel size), as RGBA8 rows. Deterministic for a
/// given config, size and time: events use seed 1, like the macOS snapshots.
pub fn render_cells(r: &Renderer, c: &WallpaperConfig, w: u32, h: u32, time: f64, events_enabled: bool,
                    demo: &HashMap<u64, f64>) -> Vec<u8> {
    let baked = r.bake(w, h, c, None);
    let target = r.make_target(w, h, wgpu::TextureUsages::COPY_SRC);
    let mut events = EventSchedule::new(1);
    events.enabled = events_enabled;
    let mut enc = r.device.create_command_encoder(&Default::default());
    r.encode_frame(&mut enc, &target, &baked, time, c, &events, demo);
    r.queue.submit([enc.finish()]);
    r.read_rgba(&target)
}

/// A frame partway into a schedule transition (FrameCapture.Transition): the look being left and
/// how far (0 to 1) the switch to the current one has gone.
pub struct Transition {
    pub from: WallpaperConfig,
    pub progress: f64,
    pub style: TransitionStyle,
}

/// `render_cells` partway through a transition: both looks with their own bakes, mixed with seed
/// 1 as the Mac's snapshots do.
#[allow(clippy::too_many_arguments)]
pub fn render_transition_cells(r: &Renderer, c: &WallpaperConfig, w: u32, h: u32, time: f64, events_enabled: bool,
                               demo: &HashMap<u64, f64>, t: &Transition) -> Vec<u8> {
    let baked = r.bake(w, h, c, None);
    let from_baked = r.bake(w, h, &t.from, None);
    let target = r.make_target(w, h, wgpu::TextureUsages::COPY_SRC);
    let a = r.make_target(w, h, wgpu::TextureUsages::empty());
    let b = r.make_target(w, h, wgpu::TextureUsages::empty());
    let mut events = EventSchedule::new(1);
    events.enabled = events_enabled;
    let mut enc = r.device.create_command_encoder(&Default::default());
    // one clock read, so both looks show Live Earth at the same moment
    let now = crate::scenes::live_earth::now();
    r.encode_frame_at(&mut enc, &a, &from_baked, time, now, &t.from, &events, demo);
    r.encode_frame_at(&mut enc, &b, &baked, time, now, c, &events, demo);
    r.encode_transition(&mut enc, &target, &a, &b, t.progress, 1.0, t.style, &t.from, c);
    r.queue.submit([enc.finish()]);
    r.read_rgba(&target)
}

/// A frame upscaled with nearest-neighbor like the live wallpaper, anchored at the top left and
/// cropped to `size`.
#[allow(clippy::too_many_arguments)]
pub fn snapshot(r: &Renderer, c: &WallpaperConfig, size: (u32, u32), time: f64, events: bool, demo: &HashMap<u64, f64>,
                transition: Option<&Transition>) -> Vec<u8> {
    let px = c.pixel_size.max(1) as u32;
    let (w, h) = (size.0.div_ceil(px), size.1.div_ceil(px));
    let cells = match transition {
        Some(t) => render_transition_cells(r, c, w, h, time, events, demo, t),
        None => render_cells(r, c, w, h, time, events, demo),
    };
    let mut out = vec![0u8; (size.0 * size.1 * 4) as usize];
    for y in 0..size.1 {
        for x in 0..size.0 {
            let s = (((y / px) * w + x / px) * 4) as usize;
            let d = ((y * size.0 + x) * 4) as usize;
            out[d..d + 4].copy_from_slice(&cells[s..s + 4]);
        }
    }
    out
}

/// Writes a PNG through a temporary file renamed over `path` once every byte is out, so a full
/// disk is an error rather than a truncated file reported as saved.
pub fn write_png(path: &str, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    crate::export_file::write_replacing(std::path::Path::new(path), |temp| {
        let file = std::fs::File::create(temp).map_err(|e| format!("could not write {}: {e}", temp.display()))?;
        let mut out = std::io::BufWriter::new(file);
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(rgba).map_err(|e| e.to_string())?;
        // finish writes the closing chunk; the flush is where a BufWriter would otherwise drop
        // its last bytes and any error with them
        writer.finish().map_err(|e| e.to_string())?;
        std::io::Write::flush(&mut out).map_err(|e| format!("could not write {}: {e}", temp.display()))
    })
}

/// Scales shaded cells up by a whole `factor` and crops them to `tw` x `th` from the top left
/// (the shaded size is rounded up, so the last cells overhang), as the Mac's
/// `FrameCapture.upscaled`. Nearest keeps the dither cells crisp; otherwise it's bilinear, with
/// pixel centers lined up as a smooth scaler samples.
pub fn upscaled(cells: &[u8], w: u32, h: u32, factor: u32, tw: u32, th: u32, nearest: bool) -> Vec<u8> {
    let factor = factor.max(1);
    if factor == 1 && w == tw && h == th {
        return cells.to_vec();
    }
    let mut out = vec![0u8; (tw * th * 4) as usize];
    let at = |x: u32, y: u32, k: usize| cells[((y.min(h - 1) * w + x.min(w - 1)) * 4) as usize + k] as f32;
    let f = factor as f32;
    for y in 0..th {
        for x in 0..tw {
            let d = ((y * tw + x) * 4) as usize;
            if nearest {
                let s = (((y / factor).min(h - 1) * w + (x / factor).min(w - 1)) * 4) as usize;
                out[d..d + 4].copy_from_slice(&cells[s..s + 4]);
            } else {
                let fx = ((x as f32 + 0.5) / f - 0.5).max(0.0);
                let fy = ((y as f32 + 0.5) / f - 0.5).max(0.0);
                let (x0, y0) = (fx as u32, fy as u32);
                let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
                for k in 0..3 {
                    let top = at(x0, y0, k) * (1.0 - tx) + at(x0 + 1, y0, k) * tx;
                    let bottom = at(x0, y0 + 1, k) * (1.0 - tx) + at(x0 + 1, y0 + 1, k) * tx;
                    out[d + k] = (top * (1.0 - ty) + bottom * ty).round() as u8;
                }
                out[d + 3] = 255;
            }
        }
    }
    out
}
