//! `deepfield render` (CLI/RenderCommand.swift): stills, videos, time-lapses, GIFs and PNG
//! sequences, rendered offscreen in this process from the current settings (or the defaults) plus
//! any changes. Renders are deterministic: events use the same seed as the snapshots, and nothing
//! is fetched.
//!
//! The Mac also writes HEIC, QuickTime and ProRes through Apple's frameworks; here stills are PNG,
//! JPEG, TIFF or BMP (through WIC), and video is H.264 or HEVC in MP4 (through Media Foundation).

use std::collections::HashMap;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::time::Instant;

use super::keys;
use super::ParsedArgs;
use crate::config::WallpaperConfig;
use crate::events::EventSchedule;
use crate::renderer::Renderer;

pub const USAGE: &str = "\
deepfield render [image|video|timelapse] OUT [KEY=VALUE...] [options]

The extension of OUT picks the format: .png .jpg .tiff .bmp for a still, .mp4 for video, .gif
for an animated GIF, and a folder (ending in \\ or /) for numbered PNG frames.
Starts from the current wallpaper's settings; KEY=VALUE changes them for this render only.

Look:
  --scene NAME          a scene other than the current one
  --preset NAME|FILE    a saved preset, palette, scene color preset or .deepfield file
  --defaults            start from the default settings instead of yours
  --config JSON|FILE    settings as a JSON object, or a file holding one
  --smooth              full color at full resolution, without the pixel look
  --no-events           no supernovae or comets in the sky (scene events still happen)
  --demo NAME:SECONDS   start an event at that scene time (repeatable, comma-separated)
Frame:
  --size WIDTHxHEIGHT   output size (default: your main display's pixels)
  --scale N             multiply the size (0.5 for half size)
  --time SECONDS        scene time of a still, or where a video starts (default: a good moment)
Motion:
  --duration SECONDS    video length (default 10)
  --fps N               frames per second (default: the wallpaper's, 24)
  --speed N             scene seconds per video second (default 1; timelapse: 60)
  --loop[=SECONDS]      blend the last second (or SECONDS) into the start, for a seamless loop
  --codec h264|hevc     default h264 (hevc needs Windows' HEVC Video Extensions)
  --bitrate MBPS        video bit rate
Output:
  --open                open the result when it's done
  --quiet               no progress

Examples:
  deepfield render shot.png
  deepfield render image galaxy.jpg --scene galaxy --size 5120x2880 galaxyType=barred
  deepfield render video loop.mp4 --duration 8 --loop
  deepfield render timelapse earth.mp4 --scene liveEarth --speed 3600 --duration 12
  deepfield render frames\\ --duration 2 --fps 12
Live Earth's day runs at --speed too, so --speed 3600 shows an hour a second.";

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Png,
    /// through WIC, with the container's GUID
    Wic(windows::core::GUID),
    Gif,
    Mp4,
    Frames,
}

pub fn run(argv: &[String]) -> Result<(), String> {
    let a = ParsedArgs::new(
        argv,
        &["--scene", "--preset", "--config", "--demo", "--size", "--scale", "--time", "--duration", "--fps", "--speed",
          "--codec", "--bitrate"],
        &["--defaults", "--smooth", "--no-events", "--open", "--quiet", "--loop"],
    )?;
    let cwd = std::env::current_dir().unwrap_or_default();
    let mut positional = a.positional.clone();
    let mut mode = "auto";
    if let Some(first) = positional.first() {
        if let Some(m) = ["image", "still", "video", "timelapse", "gif", "frames"].into_iter().find(|m| m == first) {
            mode = m;
            positional.remove(0);
        }
    }
    let out_arg = positional.first().cloned().ok_or("usage: deepfield render [image|video|timelapse] OUT [options]")?;
    let out = keys::resolve(&out_arg, &cwd);
    let assignments = &positional[1..];

    // where the output goes decides the format
    let folder = out_arg.ends_with(['/', '\\']) || out.is_dir();
    let ext = out.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let still_format = match ext.as_str() {
        "png" => Some(Format::Png),
        "jpg" | "jpeg" => Some(Format::Wic(windows::Win32::Graphics::Imaging::GUID_ContainerFormatJpeg)),
        "tif" | "tiff" => Some(Format::Wic(windows::Win32::Graphics::Imaging::GUID_ContainerFormatTiff)),
        "bmp" => Some(Format::Wic(windows::Win32::Graphics::Imaging::GUID_ContainerFormatBmp)),
        "gif" if mode == "image" || mode == "still" => Some(Format::Gif),
        _ => None,
    };
    let still = !folder && still_format.is_some();
    if matches!(mode, "video" | "timelapse" | "frames") && still {
        return Err(format!("{out_arg} is a still image format; use .mp4, .gif or a folder\\ for {mode}"));
    }
    if (mode == "image" || mode == "still") && !still {
        return Err(format!("{out_arg} isn't an image format (png, jpg, tiff, bmp)"));
    }
    let format = if folder {
        Format::Frames
    } else if let Some(f) = still_format {
        f
    } else {
        match ext.as_str() {
            "mp4" | "m4v" => Format::Mp4,
            "gif" => Format::Gif,
            "heic" | "heif" => return Err("HEIC needs Apple's frameworks; use .png or .jpg on Windows".into()),
            "mov" => return Err("Windows writes video as .mp4 (QuickTime .mov and ProRes are Mac-only)".into()),
            _ => return Err(format!("can't tell the format from \u{201C}{out_arg}\u{201D}: use .png .jpg .tiff .bmp .mp4 .gif or a folder\\")),
        }
    };

    let (mut config, demo) = build_config(&a, assignments, &cwd)?;
    let size = output_size(&a)?;
    let events = !a.has("--no-events");
    let quiet = a.has("--quiet");
    let time = a.double("--time")?.unwrap_or_else(|| crate::lock_screen::representative_time(&config));

    let r = Renderer::new()?;
    // never fetched, so renders come out the same; a past moment waits for that day's clouds
    r.earth.feeds.allow_network.set(false);
    r.earth.history.blocking.set(true);

    if still {
        let rgba = render_still(&r, &config, size, time, events, &demo, a.has("--smooth"));
        write_still(&out, format, size, &rgba)?;
    } else {
        let fps = a.int("--fps")?.unwrap_or(config.fps.min(240));
        let duration = a.double("--duration")?.unwrap_or(10.0);
        let speed = a.double("--speed")?.unwrap_or(if mode == "timelapse" { 60.0 } else { 1.0 });
        if fps <= 0 || fps > 240 || duration <= 0.0 || speed == 0.0 {
            return Err("--fps, --duration and --speed must be positive (and --fps at most 240)".into());
        }
        let mut blend = if a.has("--loop") { 1.0 } else { 0.0 };
        if let Some(s) = a.double("--loop")? {
            blend = s;
        }
        blend = blend.clamp(0.0, duration / 2.0);
        // Live Earth's clock follows the scene's, so a time-lapse shows the day going by
        if config.scene == crate::config::SceneKind::LiveEarth {
            crate::scenes::live_earth::set_time_lapse(1.0);
        }
        config.fps = fps;
        let plan = MotionPlan { config, width: size.0, height: size.1, smooth: a.has("--smooth"), start: time, duration,
                                fps: fps as u32, speed, blend, events, demo };
        let mut sink: Box<dyn FrameSink> = match format {
            Format::Frames => Box::new(PngSequence::new(&out, size)?),
            Format::Gif => Box::new(GifSink::new(&out, size, fps as u32)?),
            _ => {
                let codec = match a.value("--codec").map(str::to_lowercase).as_deref() {
                    None | Some("h264") | Some("avc") => crate::mobile_export::mp4::Codec::H264,
                    Some("hevc") | Some("h265") => crate::mobile_export::mp4::Codec::Hevc,
                    Some("prores") | Some("prores4444") => return Err("ProRes is Mac-only; use h264 or hevc".into()),
                    Some(_) => return Err("--codec takes h264 or hevc".into()),
                };
                // 4:2:0 video needs even sizes; an odd last column or row is left out
                let (w, h) = (size.0 & !1, size.1 & !1);
                // dithered frames are mostly hard-edged cells, which need more bits than camera video
                let bits = a.double("--bitrate")?.map(|m| m * 1e6).unwrap_or(w as f64 * h as f64 * fps as f64 * 0.25);
                let _ = std::fs::remove_file(&out);
                Box::new(MovieSink {
                    writer: crate::mobile_export::mp4::Writer::new(&out, w, h, fps as u32, bits.min(u32::MAX as f64) as u32, codec)?,
                    stride: size.0,
                })
            }
        };
        let total = plan.frames();
        let mut progress = (!quiet).then(|| progress_printer(total));
        plan.render(&r, sink.as_mut(), |done| {
            if let Some(p) = progress.as_mut() {
                p(done);
            }
        })?;
        sink.finish()?;
    }
    if !quiet {
        eprintln!("Wrote {}", out.display());
    }
    if a.has("--open") {
        crate::tray::open(out.as_os_str());
    }
    Ok(())
}

// MARK: settings

/// The config to render and the events started with `--demo`.
fn build_config(a: &ParsedArgs, assignments: &[String], cwd: &Path) -> Result<(WallpaperConfig, HashMap<u64, f64>), String> {
    let mut c = if a.has("--defaults") {
        WallpaperConfig::default()
    } else {
        // the running wallpaper's (they may not be saved yet), or the saved ones
        crate::control::live_config().unwrap_or_else(crate::config_store::ConfigStore::saved)
    };
    if let Some(s) = a.value("--scene") {
        c.set_scene(keys::scene_named(s, false, Some(c.scene))?);
    }
    if let Some(p) = a.value("--preset") {
        keys::apply_preset(p, &mut c, cwd)?;
    }
    if let Some(arg) = a.value("--config") {
        let text = if arg.trim_start().starts_with('{') {
            arg.to_string()
        } else {
            let path = keys::resolve(arg, cwd);
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?
        };
        let Ok(serde_json::Value::Object(patch)) = serde_json::from_str(&text) else {
            return Err("--config takes a JSON object".into());
        };
        let list: Vec<keys::Assignment> = patch.iter().map(|(k, v)| keys::assignment_of(k, v)).collect();
        c = keys::apply(&list, &c, false)?.0;
    }
    let (patched, warnings) = keys::apply(&keys::assignments(assignments)?, &c, false)?;
    for w in warnings {
        eprintln!("note: {w}");
    }
    c = patched;
    if a.has("--smooth") {
        c.pixel_size = 1;
        c.levels = 256;
        c.dither = crate::config::DitherPattern::Bayer8;
    }
    // every option that can change the scene is in c by now
    let demo = crate::events::demo_events(&a.values("--demo"), c.scene)?;
    Ok((c, demo))
}

/// The main display's size in pixels: its display mode, which DPI scaling doesn't touch.
fn main_display_size() -> (u32, u32) {
    use windows::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS};
    let mut mode = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
    let ok = unsafe { EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut mode).as_bool() };
    if ok && mode.dmPelsWidth > 0 && mode.dmPelsHeight > 0 { (mode.dmPelsWidth, mode.dmPelsHeight) } else { (3840, 2160) }
}

fn output_size(a: &ParsedArgs) -> Result<(u32, u32), String> {
    let (mut w, mut h) = match a.value("--size") {
        Some(s) => {
            let parts: Vec<u32> = s.to_lowercase().split('x').filter_map(|p| p.trim().parse().ok()).collect();
            match parts[..] {
                [w, h] if w > 0 && h > 0 => (w, h),
                _ => return Err("--size takes WIDTHxHEIGHT, like 3840x2160".into()),
            }
        }
        None => main_display_size(),
    };
    if let Some(k) = a.double("--scale")? {
        if k <= 0.0 {
            return Err("--scale must be positive".into());
        }
        w = ((w as f64 * k).round() as u32).max(1);
        h = ((h as f64 * k).round() as u32).max(1);
    }
    if w as u64 * h as u64 > 16384 * 16384 {
        return Err("that's too big to render".into());
    }
    Ok((w, h))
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
    let cells = crate::capture::render_cells(r, c, w, h, time, events, demo);
    crate::capture::upscaled(&cells, w, h, px, size.0, size.1, !smooth)
}

fn write_still(path: &Path, format: Format, size: (u32, u32), rgba: &[u8]) -> Result<(), String> {
    match format {
        Format::Png => crate::capture::write_png(&path.to_string_lossy(), size.0, size.1, rgba),
        Format::Wic(container) => wic::write(path, container, size, rgba),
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
                crate::mobile_export::dissolve(&mut cells, &earlier, sw, weight, !self.smooth);
            }
            let image = crate::capture::upscaled(&cells, sw, sh, px, self.width, self.height, !self.smooth);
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
        crate::capture::write_png(&path.to_string_lossy(), self.width, self.height, &rgba)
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
    writer: crate::mobile_export::mp4::Writer,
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

mod wic {
    //! JPEG, TIFF and BMP through the Windows Imaging Component, which every Windows has.

    use std::path::Path;

    use windows::core::{GUID, HSTRING};
    use windows::Win32::Foundation::GENERIC_WRITE;
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};

    pub fn write(path: &Path, container: GUID, size: (u32, u32), rgba: &[u8]) -> Result<(), String> {
        let err = |e: windows::core::Error| format!("can't write {}: {}", path.display(), e.message());
        let (w, h) = size;
        // B, G, R rows, as WIC's 24-bit format holds them
        let stride = w * 3;
        let mut bgr = vec![0u8; (stride * h) as usize];
        for (d, s) in bgr.chunks_exact_mut(3).zip(rgba.chunks_exact(4)) {
            d.copy_from_slice(&[s[2], s[1], s[0]]);
        }
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).map_err(err)?;
            let stream = factory.CreateStream().map_err(err)?;
            stream.InitializeFromFilename(&HSTRING::from(path.as_os_str()), GENERIC_WRITE.0).map_err(err)?;
            let encoder = factory.CreateEncoder(&container, std::ptr::null()).map_err(err)?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache).map_err(err)?;
            let mut frame = None;
            let mut props = None;
            encoder.CreateNewFrame(&mut frame, &mut props).map_err(err)?;
            let frame = frame.ok_or("no frame")?;
            frame.Initialize(props.as_ref()).map_err(err)?;
            frame.SetSize(w, h).map_err(err)?;
            let mut format = GUID_WICPixelFormat24bppBGR;
            frame.SetPixelFormat(&mut format).map_err(err)?;
            if format != GUID_WICPixelFormat24bppBGR {
                return Err(format!("can't write {}: the format doesn't take 24-bit color", path.display()));
            }
            frame.WritePixels(h, stride, &bgr).map_err(err)?;
            frame.Commit().map_err(err)?;
            encoder.Commit().map_err(err)?;
        }
        Ok(())
    }
}
