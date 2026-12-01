//! `deepfield render`: stills, videos, time-lapses, GIFs and PNG sequences, rendered offscreen in
//! this process from the current settings (or the defaults) plus any changes. The core works out
//! what to render from the arguments (deepfield_core::cli::render); this renders and encodes it.
//! Renders are deterministic: events use the same seed as the snapshots, and nothing is fetched.
//!
//! The Mac also writes HEIC, QuickTime and ProRes through Apple's frameworks. Here PNG, GIF and
//! PNG sequences are written in Rust, and the platform (`Host`) encodes JPEG, TIFF and BMP stills
//! (WIC on Windows) and H.264 or HEVC video in MP4 (Media Foundation on Windows).

use std::collections::HashMap;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::time::Instant;

use deepfield_core::cli::Platform;
use deepfield_core::config::WallpaperConfig;
use deepfield_core::events::EventSchedule;
use deepfield_render::capture::{render_cells, upscaled, write_png};
use deepfield_render::renderer::Renderer;

use crate::mp4::{Codec, Mp4Writer};

/// What `render` needs from the platform it runs on.
pub trait Host {
    fn platform(&self) -> Platform;
    /// the home folder, for `~` in paths
    fn home(&self) -> PathBuf;
    /// The main display's size in pixels, the default output size.
    fn display_size(&self) -> (u32, u32);
    /// The running wallpaper's settings (they may not be saved yet), or None when it isn't running.
    fn live_config(&self) -> Option<WallpaperConfig>;
    /// Starts a movie (see `mp4::OpenMp4`).
    fn open_mp4(&self, path: &Path, width: u32, height: u32, fps: u32, bit_rate: u32, codec: Codec)
                -> Result<Box<dyn Mp4Writer>, String>;
    /// Writes a still in one of the formats the platform encodes (JPEG, TIFF and BMP), by the
    /// output's extension.
    fn write_image(&self, path: &Path, ext: &str, size: (u32, u32), rgba: &[u8]) -> Result<(), String>;
    /// Opens the output with its default app (`--open`).
    fn open(&self, path: &Path);
}

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Png,
    /// a still the host encodes (`Host::write_image`)
    Image,
    Gif,
    Mp4,
    Frames,
}

pub fn run(argv: &[String], host: &impl Host) -> Result<(), String> {
    use deepfield_core::cli::render::{self, Output};
    let cwd = std::env::current_dir().unwrap_or_default();
    let home = host.home();
    let saved = deepfield_core::presets::PresetStore::load().presets;
    let plan_host = render::Host { platform: host.platform(), cwd: &cwd, home: &home, display: host.display_size(),
                                   presets: &saved };
    // the running wallpaper's settings (they may not be saved yet), or the saved ones
    let (notes, plan) = render::plan(argv, &plan_host,
                                     || host.live_config().unwrap_or_else(deepfield_core::config_store::ConfigStore::saved));
    for n in notes {
        eprintln!("{n}");
    }
    let p = plan?;
    let format = match (p.output, p.ext.as_str()) {
        (Output::Frames, _) => Format::Frames,
        (_, "png") => Format::Png,
        (_, "jpg" | "jpeg" | "tif" | "tiff" | "bmp") => Format::Image,
        (_, "gif") => Format::Gif,
        _ => Format::Mp4,
    };
    let size = (p.width, p.height);

    let r = Renderer::new()?;
    // before the textures are made, and before an existing movie at the path is deleted
    let px = p.config.pixel_size.max(1) as u32;
    r.check_size(size.0.div_ceil(px), size.1.div_ceil(px))?;
    // never fetched, so renders come out the same; a past moment waits for that day's clouds
    r.earth.feeds.allow_network.set(false);
    r.earth.history.blocking.set(true);

    if let Some(m) = &p.motion {
        // Live Earth's clock follows the scene's, so a time-lapse shows the day going by
        if p.config.scene == deepfield_core::config::SceneKind::LiveEarth {
            r.earth.time_lapse.set(1.0);
        }
        let mut sink: Box<dyn FrameSink> = match format {
            Format::Frames => Box::new(PngSequence::new(&p.out, size)?),
            Format::Gif => Box::new(GifSink::new(&p.out, size, m.fps)?),
            _ => {
                let codec = match p.codec.as_deref().map(str::to_lowercase).as_deref() {
                    None | Some("h264") | Some("avc") => Codec::H264,
                    Some("hevc") | Some("h265") => Codec::Hevc,
                    Some("prores") | Some("prores4444") => return Err("ProRes is Mac-only; use h264 or hevc".into()),
                    Some(_) => return Err("--codec takes h264 or hevc".into()),
                };
                // 4:2:0 video needs even sizes; an odd last column or row is left out
                let (w, h) = (size.0 & !1, size.1 & !1);
                // dithered frames are mostly hard-edged cells, which need more bits than camera video
                let bits = p.bitrate.unwrap_or(w as f64 * h as f64 * m.fps as f64 * 0.25);
                let _ = std::fs::remove_file(&p.out);
                Box::new(MovieSink {
                    writer: host.open_mp4(&p.out, w, h, m.fps, bits.min(u32::MAX as f64) as u32, codec)?,
                    stride: size.0,
                })
            }
        };
        let plan = MotionPlan { config: p.config.clone(), width: size.0, height: size.1, smooth: p.smooth, start: p.time,
                                duration: m.duration, fps: m.fps, speed: m.speed, blend: m.blend, events: p.events,
                                demo: p.demo.clone() };
        let total = plan.frames();
        let mut progress = (!p.quiet).then(|| progress_printer(total));
        plan.render(&r, sink.as_mut(), |done| {
            if let Some(pr) = progress.as_mut() {
                pr(done);
            }
        })?;
        // GPU errors are logged rather than panicking: a movie that hit one is not kept (a
        // frame sequence's files are already written)
        if let Err(e) = r.check() {
            drop(sink);
            if !matches!(format, Format::Frames) {
                remove_spoiled(&p.out);
            }
            return Err(e);
        }
        sink.finish()?;
    } else {
        let rgba = render_still(&r, &p.config, size, p.time, p.events, &p.demo, p.smooth);
        // a still that hit a GPU error is not written
        r.check()?;
        write_still(host, &p.out, &p.ext, format, size, &rgba)?;
    }
    if !p.quiet {
        eprintln!("Wrote {}", p.out.display());
    }
    if p.open {
        host.open(&p.out);
    }
    Ok(())
}

/// Deletes a movie that hit a GPU error, saying so when that fails: the encoder (Media Foundation
/// on Windows) may still hold the file just after its writer is dropped, and a bad movie left
/// behind looks like a finished one.
pub fn remove_spoiled(path: &Path) {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            eprintln!("deepfield: couldn't delete the unfinished {}: {e}", path.display());
        }
        _ => {}
    }
}

fn progress_printer(total: u32) -> impl FnMut(u32) {
    let tty = std::io::stderr().is_terminal();
    let start = Instant::now();
    move |done| {
        if !tty && done != total {
            return;
        }
        let elapsed = start.elapsed().as_secs_f64();
        let eta = if done > 0 { elapsed / done as f64 * (total - done) as f64 } else { 0.0 };
        let mut line = format!("Rendering frame {done}/{total}");
        if done < total {
            line += &format!(", about {eta:.0} s left");
        }
        // padded, so a shorter line covers a longer one (no escape codes, for the old console)
        eprint!("{}{line:<48}{}", if tty { "\r" } else { "" }, if done == total { "\n" } else { "" });
    }
}

// MARK: still

/// Shaded cells for `c` at `size`, upscaled to it.
fn render_still(r: &Renderer, c: &WallpaperConfig, size: (u32, u32), time: f64, events: bool, demo: &HashMap<u64, f64>,
                smooth: bool) -> Vec<u8> {
    let px = c.pixel_size.max(1) as u32;
    let (w, h) = (size.0.div_ceil(px), size.1.div_ceil(px));
    let cells = render_cells(r, c, w, h, time, events, demo);
    upscaled(&cells, w, h, px, size.0, size.1, !smooth)
}

fn write_still(host: &impl Host, path: &Path, ext: &str, format: Format, size: (u32, u32), rgba: &[u8])
               -> Result<(), String> {
    match format {
        Format::Png => write_png(&path.to_string_lossy(), size.0, size.1, rgba),
        Format::Image => host.write_image(path, ext, size, rgba),
        Format::Gif => {
            let mut g = GifSink::new(path, size, 1)?;
            g.append(rgba.to_vec(), 0)?;
            Box::new(g).finish()
        }
        _ => unreachable!("not a still format"),
    }
}

// MARK: motion

/// The frames of a video: `frames` evenly spaced output frames, the scene clock running `speed`
/// times as fast from `start`. With `blend`, the last `blend` seconds dissolve into the frames
/// just before the start (cell by cell when dithered), so the end leads back into the start.
struct MotionPlan {
    config: WallpaperConfig,
    width: u32,
    height: u32,
    smooth: bool,
    start: f64,
    duration: f64,
    fps: u32,
    speed: f64,
    blend: f64,
    events: bool,
    demo: HashMap<u64, f64>,
}

impl MotionPlan {
    fn frames(&self) -> u32 {
        ((self.duration * self.fps as f64).round() as u32).max(1)
    }

    fn render(&self, r: &Renderer, sink: &mut dyn FrameSink, mut progress: impl FnMut(u32)) -> Result<(), String> {
        let c = &self.config;
        let px = c.pixel_size.max(1) as u32;
        let (sw, sh) = (self.width.div_ceil(px), self.height.div_ceil(px));
        // one bake for every frame
        let baked = r.bake(sw, sh, c, None);
        let target = r.make_target(sw, sh, wgpu::TextureUsages::COPY_SRC);
        let mut events = EventSchedule::new(1);
        events.enabled = self.events;
        events.demo = self.demo.clone();
        let frame = |t: f64| {
            let mut enc = r.device.create_command_encoder(&Default::default());
            r.encode_frame(&mut enc, &target, &baked, t, c, &events, &self.demo);
            r.queue.submit([enc.finish()]);
            r.read_rgba(&target)
        };
        let n = self.frames();
        let k = (self.blend * self.fps as f64).round() as u32;
        // scene seconds the video covers
        let span = n as f64 / self.fps as f64 * self.speed;
        for i in 0..n {
            let t = self.start + i as f64 / self.fps as f64 * self.speed;
            let mut cells = frame(t);
            if k > 0 && i >= n - k {
                let weight = (i - (n - k) + 1) as f64 / (k + 1) as f64;
                let earlier = frame(t - span);
                deepfield_render::mobile_export::dissolve(&mut cells, &earlier, sw, weight, !self.smooth);
            }
            let image = upscaled(&cells, sw, sh, px, self.width, self.height, !self.smooth);
            sink.append(image, i)?;
            progress(i + 1);
        }
        Ok(())
    }
}

trait FrameSink {
    /// One frame of RGBA rows at the output size.
    fn append(&mut self, rgba: Vec<u8>, index: u32) -> Result<(), String>;
    fn finish(self: Box<Self>) -> Result<(), String>;
}

struct PngSequence {
    folder: PathBuf,
    width: u32,
    height: u32,
}

impl PngSequence {
    fn new(folder: &Path, size: (u32, u32)) -> Result<PngSequence, String> {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        Ok(PngSequence { folder: folder.to_path_buf(), width: size.0, height: size.1 })
    }
}

impl FrameSink for PngSequence {
    fn append(&mut self, rgba: Vec<u8>, index: u32) -> Result<(), String> {
        let path = self.folder.join(format!("frame_{:05}.png", index + 1));
        write_png(&path.to_string_lossy(), self.width, self.height, &rgba)
    }
    fn finish(self: Box<Self>) -> Result<(), String> {
        Ok(())
    }
}

struct GifSink {
    encoder: gif::Encoder<std::io::BufWriter<std::fs::File>>,
    size: (u32, u32),
    fps: u32,
}

impl GifSink {
    fn new(path: &Path, size: (u32, u32), fps: u32) -> Result<GifSink, String> {
        if size.0 > u16::MAX as u32 || size.1 > u16::MAX as u32 {
            return Err("a GIF can be at most 65535 pixels on a side".into());
        }
        let file = std::fs::File::create(path).map_err(|e| format!("can't write {}: {e}", path.display()))?;
        let mut encoder = gif::Encoder::new(std::io::BufWriter::new(file), size.0 as u16, size.1 as u16, &[])
            .map_err(|e| e.to_string())?;
        encoder.set_repeat(gif::Repeat::Infinite).map_err(|e| e.to_string())?;
        Ok(GifSink { encoder, size, fps })
    }
}

impl FrameSink for GifSink {
    fn append(&mut self, mut rgba: Vec<u8>, index: u32) -> Result<(), String> {
        // GIF delays are whole hundredths of a second; rounding each frame's end keeps the
        // average at the frame rate (24 fps alternates 4 and 5)
        let at = |i: u32| (i as f64 * 100.0 / self.fps as f64).round() as u32;
        let mut frame = gif::Frame::from_rgba_speed(self.size.0 as u16, self.size.1 as u16, &mut rgba, 10);
        frame.delay = (at(index + 1) - at(index)).max(1) as u16;
        self.encoder.write_frame(&frame).map_err(|e| e.to_string())
    }
    fn finish(self: Box<Self>) -> Result<(), String> {
        let mut out = self.encoder.into_inner().map_err(|e| e.to_string())?;
        std::io::Write::flush(&mut out).map_err(|e| e.to_string())
    }
}

struct MovieSink {
    writer: Box<dyn Mp4Writer>,
    stride: u32,
}

impl FrameSink for MovieSink {
    fn append(&mut self, rgba: Vec<u8>, index: u32) -> Result<(), String> {
        self.writer.write_frame(&rgba, self.stride, index)
    }
    fn finish(self: Box<Self>) -> Result<(), String> {
        self.writer.finish()
    }
}
