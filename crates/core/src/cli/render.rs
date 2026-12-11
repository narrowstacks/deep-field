//! `deepfield render`'s arguments: the output and its format, the config to render (with
//! `--scene`, `--preset`, `--config`, `KEY=VALUE` and `--smooth`), the size, the scene time, the
//! events started with `--demo`, and a video's frame rate, length, speed and loop. Each app
//! renders and encodes the plan itself (ImageIO and AVFoundation on the Mac, WIC and Media
//! Foundation on Windows), so the formats each accepts are its own.

use std::path::{Path, PathBuf};

use super::{resolve, ParsedArgs, Platform};
use crate::config::{DitherPattern, WallpaperConfig};
use crate::events::{demo_events, DemoMap};
use crate::keys;
use crate::presets::UserPreset;

pub const VALUES: [&str; 12] =
    ["--scene", "--preset", "--config", "--demo", "--size", "--scale", "--time", "--duration", "--fps", "--speed", "--codec", "--bitrate"];
pub const FLAGS: [&str; 6] = ["--defaults", "--smooth", "--no-events", "--open", "--quiet", "--loop"];

/// The render command's options, parsed.
pub fn arguments(argv: &[String]) -> Result<ParsedArgs, String> {
    ParsedArgs::new(argv, &VALUES, &FLAGS)
}

/// What the platform knows that the plan needs.
pub struct Host<'a> {
    pub platform: Platform,
    pub cwd: &'a Path,
    pub home: &'a Path,
    /// The main display's size in pixels, the default output size.
    pub display: (u32, u32),
    /// The user's saved presets, for `--preset`.
    pub presets: &'a [UserPreset],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    Still,
    /// numbered PNGs in a folder
    Frames,
    Video,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Motion {
    pub fps: u32,
    pub duration: f64,
    /// scene seconds per video second
    pub speed: f64,
    /// seconds at the end that dissolve into the start, 0 for none
    pub blend: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// where it goes, resolved against the folder the command ran in
    pub out: PathBuf,
    /// the output's extension, lowercased
    pub ext: String,
    pub output: Output,
    pub config: WallpaperConfig,
    pub demo: DemoMap,
    pub width: u32,
    pub height: u32,
    pub time: f64,
    pub events: bool,
    pub smooth: bool,
    pub quiet: bool,
    pub open: bool,
    /// None for a still
    pub motion: Option<Motion>,
    pub codec: Option<String>,
    /// bits per second, from `--bitrate`'s megabits
    pub bitrate: Option<f64>,
}

const MODES: [&str; 6] = ["image", "still", "video", "timelapse", "gif", "frames"];

fn still_extensions(p: Platform) -> &'static [&'static str] {
    match p {
        Platform::Mac => &["png", "jpg", "jpeg", "heic", "tif", "tiff"],
        Platform::Windows | Platform::Linux => &["png", "jpg", "jpeg", "tif", "tiff", "bmp"],
    }
}

/// Works out the render from its arguments. `base` gives the settings to start from unless
/// `--defaults` is given (the running app's, or the saved ones). Notes about clamped values come
/// back whether or not the plan does.
pub fn plan(argv: &[String], host: &Host, base: impl FnOnce() -> WallpaperConfig) -> (Vec<String>, Result<Plan, String>) {
    let mut notes = Vec::new();
    let plan = make(argv, host, base, &mut notes);
    (notes, plan)
}

fn make(argv: &[String], host: &Host, base: impl FnOnce() -> WallpaperConfig, notes: &mut Vec<String>) -> Result<Plan, String> {
    let mac = host.platform == Platform::Mac;
    let linux = host.platform == Platform::Linux;
    let a = arguments(argv)?;
    let mut positional = a.positional.clone();
    let mut mode = "auto";
    if let Some(m) = positional.first().and_then(|f| MODES.into_iter().find(|m| m == f)) {
        mode = m;
        positional.remove(0);
    }
    let out_arg = positional.first().cloned().ok_or("usage: deepfield render [image|video|timelapse] OUT [options]")?;
    let out = resolve(&out_arg, host.cwd, host.home, host.platform);
    let assignments = &positional[1..];

    // where the output goes decides the format
    let slash = if host.platform == Platform::Windows { out_arg.ends_with(['/', '\\']) } else { out_arg.ends_with('/') };
    let folder = slash || out.is_dir();
    let ext = out.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let image_mode = mode == "image" || mode == "still";
    let still = !folder && (still_extensions(host.platform).contains(&ext.as_str()) || (ext == "gif" && image_mode));
    if matches!(mode, "video" | "timelapse" | "frames") && still {
        return Err(if mac {
            format!("{out_arg} is a still image format; use .mp4, .mov, .gif or a folder/ for {mode}")
        } else {
            format!("{out_arg} is a still image format; use .mp4, .gif or a folder{} for {mode}", if linux { "/" } else { "\\" })
        });
    }
    if image_mode && !still {
        return Err(format!("{out_arg} isn't an image format ({})", if mac { "png, jpg, heic, tiff" } else { "png, jpg, tiff, bmp" }));
    }
    let output = if folder {
        Output::Frames
    } else if still {
        Output::Still
    } else {
        match (host.platform, ext.as_str()) {
            (Platform::Mac, "mp4" | "mov" | "m4v" | "gif") | (Platform::Windows | Platform::Linux, "mp4" | "m4v" | "gif") => Output::Video,
            (Platform::Windows | Platform::Linux, "heic" | "heif") => {
                return Err(format!("HEIC needs Apple's frameworks; use .png or .jpg on {}", if linux { "Linux" } else { "Windows" }))
            }
            (Platform::Windows | Platform::Linux, "mov") => {
                return Err(format!("{} writes video as .mp4 (QuickTime .mov and ProRes are Mac-only)", if linux { "Linux" } else { "Windows" }))
            }
            (Platform::Mac, _) => {
                return Err(format!("can't tell the format from \u{201C}{out_arg}\u{201D}: use .png .jpg .heic .tiff .mp4 .mov .gif or a folder/"))
            }
            (Platform::Windows, _) => {
                return Err(format!("can't tell the format from \u{201C}{out_arg}\u{201D}: use .png .jpg .tiff .bmp .mp4 .gif or a folder\\"))
            }
            (Platform::Linux, _) => {
                return Err(format!("can't tell the format from \u{201C}{out_arg}\u{201D}: use .png .jpg .tiff .bmp .mp4 .gif or a folder/"))
            }
        }
    };

    let (config, demo) = build_config(&a, assignments, host, base, notes)?;
    let (width, height) = output_size(&a, host.display)?;
    let time = match a.double("--time")? {
        Some(t) => t,
        None => crate::still::representative_time(&config),
    };
    let mut plan = Plan {
        out, ext, output, config, demo, width, height, time,
        events: !a.has("--no-events"), smooth: a.has("--smooth"), quiet: a.has("--quiet"), open: a.has("--open"),
        motion: None, codec: a.value("--codec").map(str::to_string), bitrate: None,
    };
    if output != Output::Still {
        let fps = a.int("--fps")?.unwrap_or(plan.config.fps.min(240));
        let duration = a.double("--duration")?.unwrap_or(10.0);
        let speed = a.double("--speed")?.unwrap_or(if mode == "timelapse" { 60.0 } else { 1.0 });
        if fps <= 0 || fps > 240 || duration <= 0.0 || speed == 0.0 {
            return Err("--fps, --duration and --speed must be positive".into());
        }
        let mut blend = if a.has("--loop") { 1.0 } else { 0.0 };
        if let Some(s) = a.double("--loop")? {
            blend = s;
        }
        plan.config.fps = fps;
        plan.motion = Some(Motion { fps: fps as u32, duration, speed, blend: blend.clamp(0.0, duration / 2.0) });
        // only an encoded video reads it
        if output == Output::Video && plan.ext != "gif" {
            plan.bitrate = a.double("--bitrate")?.map(|m| m * 1e6);
        }
    }
    Ok(plan)
}

/// The config to render and the events started with `--demo`.
fn build_config(a: &ParsedArgs, assignments: &[String], host: &Host, base: impl FnOnce() -> WallpaperConfig,
                notes: &mut Vec<String>) -> Result<(WallpaperConfig, DemoMap), String> {
    let mut c = if a.has("--defaults") { WallpaperConfig::default() } else { base() };
    if let Some(s) = a.value("--scene") {
        c.set_scene(keys::scene_named(s, false, Some(c.scene))?);
    }
    if let Some(p) = a.value("--preset") {
        keys::apply_preset(p, &resolve(p, host.cwd, host.home, host.platform), host.presets, &mut c)?;
    }
    if let Some(arg) = a.value("--config") {
        // a JSON object, or a file holding one
        let text = if arg.trim_start().starts_with('{') {
            arg.to_string()
        } else {
            let path = resolve(arg, host.cwd, host.home, host.platform);
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?
        };
        let Ok(serde_json::Value::Object(patch)) = serde_json::from_str(&text) else {
            return Err("--config takes a JSON object".into());
        };
        c = keys::apply_values(&patch, &c, false)?.0;
    }
    let (patched, warnings) = keys::apply(&keys::assignments(assignments)?, &c, false)?;
    notes.extend(warnings.into_iter().map(|w| format!("note: {w}")));
    c = patched;
    if a.has("--smooth") {
        c.pixel_size = 1;
        c.levels = 256;
        c.dither = DitherPattern::Bayer8;
    }
    // every option that can change the scene is in c by now
    let demo = demo_events(&a.values("--demo"), c.scene)?;
    Ok((c, demo))
}

/// The longest side `render` and the dev `--snapshot --size` accept, in pixels.
pub const MAX_SIDE: f64 = 16384.0;

/// The refusal for a size past `MAX_SIDE` on a side or in area.
pub fn too_big() -> String {
    format!("that's too big to render (each side must be at most {} pixels)", MAX_SIDE as u32)
}

/// `--size` (or the display's), times `--scale`.
fn output_size(a: &ParsedArgs, display: (u32, u32)) -> Result<(u32, u32), String> {
    // parts that aren't numbers are skipped, as the Mac always has ("10xpx20" is 10 by 20)
    let (mut w, mut h) = match a.value("--size") {
        Some(s) => {
            let parts: Vec<i64> = s.to_lowercase().split('x').filter(|p| !p.is_empty()).filter_map(|p| p.parse().ok()).collect();
            match parts[..] {
                [w, h] if w > 0 && h > 0 => (w as f64, h as f64),
                _ => return Err("--size takes WIDTHxHEIGHT, like 3840x2160".into()),
            }
        }
        None => (display.0 as f64, display.1 as f64),
    };
    if let Some(k) = a.double("--scale")? {
        if k <= 0.0 {
            return Err("--scale must be positive".into());
        }
        w = (w * k).round().max(1.0);
        h = (h * k).round().max(1.0);
    }
    // a texture side past the GPU's limit (16384 on the common devices) is a validation error in
    // wgpu, so each side is bounded as well as the area
    if w > MAX_SIDE || h > MAX_SIDE || w * h > MAX_SIDE * MAX_SIDE {
        return Err(too_big());
    }
    Ok((w as u32, h as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host<'a>(p: Platform, cwd: &'a Path) -> Host<'a> {
        Host { platform: p, cwd, home: Path::new("/home/me"), display: (1920, 1080), presets: &[] }
    }

    fn run(p: Platform, argv: &[&str]) -> Result<Plan, String> {
        let argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
        plan(&argv, &host(p, Path::new("/nonexistent/dir")), WallpaperConfig::default).1
    }

    #[test]
    fn formats_follow_the_extension() {
        let p = run(Platform::Mac, &["shot.PNG", "--size", "64x32", "--time", "5"]).unwrap();
        assert_eq!((p.output, p.ext.as_str(), p.width, p.height, p.time), (Output::Still, "png", 64, 32, 5.0));
        assert_eq!(p.out, PathBuf::from("/nonexistent/dir/shot.PNG"));
        let v = run(Platform::Mac, &["video", "a.mov", "--loop", "--duration", "1"]).unwrap();
        assert_eq!(v.motion, Some(Motion { fps: 30, duration: 1.0, speed: 1.0, blend: 0.5 }));
        assert_eq!(run(Platform::Mac, &["frames/"]).unwrap().output, Output::Frames);
        assert_eq!(run(Platform::Windows, &["frames\\"]).unwrap().output, Output::Frames);
        assert_eq!(run(Platform::Mac, &["image", "a.gif"]).unwrap().output, Output::Still);
        assert!(run(Platform::Windows, &["a.mov"]).unwrap_err().contains("Mac-only"));
        assert!(run(Platform::Mac, &["video", "a.png"]).unwrap_err().contains("use .mp4, .mov, .gif"));
        assert!(run(Platform::Mac, &["a.txt"]).unwrap_err().starts_with("can't tell the format"));
        assert_eq!(run(Platform::Mac, &[]).unwrap_err(), "usage: deepfield render [image|video|timelapse] OUT [options]");
    }

    #[test]
    fn settings_size_and_motion() {
        let p = run(Platform::Mac, &["timelapse", "a.mp4", "--scene", "comet", "--smooth", "--scale", "0.5", "--demo", "supernova:3,comet:4",
                                     "bloom=0.25", "--config", r#"{"levels": 9}"#]).unwrap();
        assert_eq!(p.config.scene.raw(), "comet");
        assert_eq!((p.config.pixel_size, p.config.levels, p.config.bloom), (1, 256, 0.25));
        assert_eq!((p.width, p.height), (960, 540));
        assert_eq!(p.motion.unwrap().speed, 60.0);
        assert_eq!(p.demo.len(), 2);
        assert_eq!(run(Platform::Mac, &["a.mp4", "--fps", "0"]).unwrap_err(), "--fps, --duration and --speed must be positive");
        assert_eq!(run(Platform::Mac, &["a.png", "--size", "10"]).unwrap_err(), "--size takes WIDTHxHEIGHT, like 3840x2160");
        assert_eq!(run(Platform::Mac, &["a.png", "--size", "20000x20000"]).unwrap_err(), too_big());
        assert_eq!(run(Platform::Mac, &["a.png", "--size", "100000x100"]).unwrap_err(), too_big());
        assert_eq!(run(Platform::Windows, &["a.png", "--size", "100x20000"]).unwrap_err(), too_big());
        assert_eq!(run(Platform::Windows, &["a.png", "--size", "10000x10000", "--scale", "2"]).unwrap_err(), too_big());
        assert!(run(Platform::Mac, &["a.png", "--size", "16384x100"]).is_ok());
        assert_eq!(run(Platform::Mac, &["a.png", "--demo", "x"]).unwrap_err(), "--demo takes NAME:SECONDS, like supernova:300");
        let (notes, _) = plan(&["a.png".to_string(), "bloom=99".to_string()], &host(Platform::Mac, Path::new("/")), WallpaperConfig::default);
        assert_eq!(notes.len(), 1);
        assert!(notes[0].starts_with("note: "));
    }
}
