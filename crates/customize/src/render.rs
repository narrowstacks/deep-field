//! Preview and thumbnail rendering on a background thread, with one deepfield Renderer made once
//! and kept. The stage preview animates at a few frames a second with time advancing, reusing
//! its bake until a setting that changes the bake does; thumbnails are stills rendered on demand.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use deepfield::config::{SceneKind, WallpaperConfig};
use deepfield::events::EventSchedule;
use deepfield::motion::Motion;
use deepfield::mobile_export::Plan;
use std::path::PathBuf;
use deepfield::recovery::Backoff;
use deepfield::renderer::{Purpose, Renderer};
use deepfield::view::{cell_size, View};

use crate::supervise;

/// An RGBA8 frame.
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub enum Job {
    /// The stage preview: the config, the screen it stands for (pixels), the box it's shown in
    /// (device pixels), whether it shows the middle of the screen at true pixel size, and whether
    /// the system's reduce motion is on (the preview is calmed and slowed as the wallpaper is).
    Preview { config: WallpaperConfig, screen: (u32, u32), shown: (u32, u32), actual: bool, reduce_motion: bool },
    /// Stop animating the preview (the window is minimized).
    Pause(bool),
    /// A gallery still, saved to the thumbnail cache folder (`thumbnail_cache`) under its key once
    /// rendered, so the next window shows it at once.
    Thumbnail { kind: SceneKind, config: WallpaperConfig, cells: (u32, u32), shown: (u32, u32), generation: u64, save: (PathBuf, String) },
    /// The Phone section's preview: the portrait still at its export size, fitted to `shown`.
    Phone { plan: Plan, shown: (u32, u32), generation: u64 },
    /// A phone export, written to `path`: the still as a PNG, or the loop as an MP4.
    Export { plan: Plan, path: PathBuf, movie: bool },
    /// A still of a preset read from a file, for the dialog that asks whether to apply or add it.
    PresetStill { config: WallpaperConfig, cells: (u32, u32), shown: (u32, u32), generation: u64 },
}

pub enum Output {
    Preview(Frame),
    Thumbnail { kind: SceneKind, frame: Frame, generation: u64 },
    Phone { frame: Frame, generation: u64 },
    PresetStill { frame: Frame, generation: u64 },
    /// how far a phone export has got, 0 to 1
    Progress(f64),
    /// a phone export finished: the file, or what went wrong
    Exported(Result<PathBuf, String>),
    /// the renderer stopped (no usable GPU, a lost device, a panic): why. It is made again after
    /// a wait, and `Restarted` follows
    Failed(String),
    /// a renderer was made again after a failure with nothing queued: ask for everything again
    Restarted,
}

/// The fastest the preview animates: the wallpaper's own frame rate up to this. A frame costs
/// about a millisecond on the GPU plus a few to read it back and hand it to the window.
const PREVIEW_MAX_FPS: f64 = 30.0;

pub fn spawn(out: Sender<Output>) -> Sender<Job> {
    let (tx, rx) = mpsc::channel::<Job>();
    // shader translation recurses deeply on big shaders, past a default thread stack
    std::thread::Builder::new()
        .name("preview".into())
        .stack_size(64 << 20)
        .spawn(move || keep_running(rx, out))
        .expect("preview thread");
    tx
}

/// Why `worker` stopped.
enum Exit {
    /// The window is gone.
    Closed,
    /// No renderer (no usable GPU, or the device was lost): make one again after a wait.
    Failed(String),
}

/// A renderer that ran this long without trouble has earned a fresh set of attempts.
const HEALTHY_AFTER: Duration = Duration::from_secs(60);
/// Attempts at a renderer in a row before the window stops trying.
const RENDERER_ATTEMPTS: u32 = 10;

/// Keeps a renderer going for the window. A panic in a driver or in wgpu (which panics on calls
/// to a lost device), a lost device or a renderer that won't start used to end the thread
/// quietly, leaving exports waiting and the preview frozen. Now the window is told, queued
/// exports are answered with the reason and a new renderer is made with backoff.
fn keep_running(rx: Receiver<Job>, out: Sender<Output>) {
    let mut backoff = Backoff::new(Duration::from_secs(1), Duration::from_secs(30), RENDERER_ATTEMPTS);
    let mut restarted = false;
    loop {
        let started = Instant::now();
        let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| worker(&rx, &out, restarted)));
        let reason = match ended {
            Ok(Exit::Closed) => return,
            Ok(Exit::Failed(reason)) => reason,
            Err(payload) => format!("the preview stopped unexpectedly ({})", supervise::panic_message(payload.as_ref())),
        };
        if started.elapsed() >= HEALTHY_AFTER {
            backoff.reset();
        }
        backoff.failed(Instant::now());
        restarted = true;
        let gave_up = backoff.gave_up();
        if out.send(Output::Failed(supervise::failure_text(&reason, gave_up))).is_err() {
            return;
        }
        // until the next attempt, say why to anything the window asks for
        let retry_at = Instant::now() + backoff.delay();
        loop {
            let wait = if gave_up { Duration::from_secs(3600) } else { retry_at.saturating_duration_since(Instant::now()) };
            match rx.recv_timeout(wait) {
                Ok(Job::Export { .. }) => {
                    if out.send(Output::Exported(Err(supervise::export_unavailable(&reason)))).is_err() {
                        return;
                    }
                }
                Ok(_) => {}
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) if gave_up => {}
                Err(RecvTimeoutError::Timeout) => break,
            }
        }
    }
}

struct PreviewState {
    config: WallpaperConfig,
    screen: (u32, u32),
    shown: (u32, u32),
    actual: bool,
    /// reduced motion's calm (`Motion::calm`), for the preview's frames only
    calm: bool,
}

/// Serves jobs with one renderer until the window closes, the device is lost or `Renderer::new`
/// fails. `restarted` is true after a failure: the window is told to send what it wants again,
/// since this thread's queues of previews, thumbnails and exports went with the last renderer.
fn worker(rx: &Receiver<Job>, out: &Sender<Output>, restarted: bool) -> Exit {
    let r = match Renderer::new(Purpose::Live) {
        Ok(r) => r,
        Err(e) => return Exit::Failed(e),
    };
    if restarted && out.send(Output::Restarted).is_err() {
        return Exit::Closed;
    }
    // The wallpaper keeps Live Earth's clouds and aurora fresh; the preview reads its cache
    // instead of downloading the same maps a second time.
    r.earth.feeds.set_network(false);
    r.earth.feeds.set_cache(true);
    let mut preview: Option<PreviewState> = None;
    let mut paused = false;
    // the preview's bake and frame, at the shaded size of the screen it stands for
    let mut view = View::offscreen((1, 1));
    let events = EventSchedule::new(1);
    // events started with Show Me, shared with the wallpaper through demo.json
    let mut demos = deepfield::demo::DemoWatcher::default();
    let none = HashMap::new();
    let mut thumbs: Vec<Job> = Vec::new();
    let mut phone: Option<(Plan, (u32, u32), u64)> = None;
    let mut preset_still: Option<(WallpaperConfig, (u32, u32), (u32, u32), u64)> = None;
    let mut exports: Vec<(Plan, PathBuf, bool)> = Vec::new();
    let mut next_frame = Instant::now();
    let mut warmed = false;

    loop {
        // wgpu panics on calls to a lost device, so this is checked first
        if r.is_lost() {
            return Exit::Failed("the GPU device was lost".into());
        }
        // wait for work, or for the next preview frame
        let timeout = if !thumbs.is_empty() || phone.is_some() || preset_still.is_some() || !exports.is_empty() {
            Duration::ZERO
        } else if preview.is_some() && !paused {
            next_frame.saturating_duration_since(Instant::now())
        } else {
            Duration::from_secs(3600)
        };
        let first = match rx.recv_timeout(timeout) {
            Ok(j) => Some(j),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return Exit::Closed,
        };
        // take everything queued, keeping only the newest preview request
        for job in first.into_iter().chain(rx.try_iter()) {
            match job {
                Job::Preview { config, screen, shown, actual, reduce_motion } => {
                    // slowed as the wallpaper is; a still keeps animating here, since the preview
                    // has to show the settings, and only the preview's own frames are calmed
                    let motion = Motion::effective(&config, reduce_motion);
                    r.set_motion(motion);
                    r.set_calm(false);
                    if !warmed {
                        // every scene's shader at once, so the gallery fills in about two
                        // seconds and picking a scene doesn't wait for a compile
                        warmed = true;
                        r.warm(config.scene, &Renderer::scene_formats(&config), 8);
                    }
                    preview = Some(PreviewState { config, screen, shown, actual, calm: motion.calm });
                    next_frame = Instant::now();
                }
                Job::Pause(p) => paused = p,
                t @ Job::Thumbnail { .. } => thumbs.push(t),
                // only the newest phone preview counts
                Job::Phone { plan, shown, generation } => phone = Some((plan, shown, generation)),
                Job::Export { plan, path, movie } => exports.push((plan, path, movie)),
                // only the newest preset counts
                Job::PresetStill { config, cells, shown, generation } => preset_still = Some((config, cells, shown, generation)),
            }
        }

        if let (Some(p), false) = (&preview, paused) {
            if Instant::now() >= next_frame {
                let px = p.config.pixel_size.max(1) as u32;
                let (w, h) = cell_size(p.screen, p.config.pixel_size);
                view.resize(&r, p.screen);
                // the same moment the wallpaper's own clock would be near, kept moving (slowed
                // while reduced motion calms it)
                let time = 300.0 + r.elapsed();
                demos.poll(time);
                let demo = demos.demo(time);
                // offscreen, a frame is always drawn
                r.set_calm(p.calm);
                let _ = view.draw(&r, &p.config, &events, time, &demo, None);
                r.set_calm(false);
                let cells = r.read_rgba(view.cells().expect("drawn"));
                let frame = if p.actual {
                    actual_pixels(&cells, w, h, px, p.shown)
                } else {
                    fit(&cells, w, h, p.shown)
                };
                if out.send(Output::Preview(frame)).is_err() {
                    return Exit::Closed;
                }
                let fps = (p.config.fps.max(1) as f64).min(PREVIEW_MAX_FPS);
                next_frame += Duration::from_secs_f64(1.0 / fps);
                // after a stall (a long thumbnail, a rebake) pick up from now rather than racing
                if next_frame < Instant::now() {
                    next_frame = Instant::now();
                }
            }
        }

        // A phone export, start to finish: the user asked for it and waits on it, so the
        // previews hold still meanwhile.
        if !exports.is_empty() {
            let (plan, path, movie) = exports.remove(0);
            // A lost device can leave a blank or partial picture without an error of its own, so
            // it fails the export before anything replaces the file at `path`.
            let lost = || supervise::export_unavailable("the GPU device was lost");
            let result = if movie {
                // the movie is written beside `path` and renamed over it only when whole, so a
                // failure, or a window closed partway, leaves the old file alone
                let tx = out.clone();
                let closed = std::cell::Cell::new(false);
                deepfield::export_file::write_replacing(&path, |temp| {
                    crate::platform::write_movie(&r, &plan, temp, |p| {
                        if tx.send(Output::Progress(p)).is_err() {
                            closed.set(true);
                        }
                    })?;
                    if closed.get() {
                        Err("the window was closed".to_string())
                    } else if r.is_lost() {
                        Err(lost())
                    } else {
                        Ok(())
                    }
                })
            } else {
                let still = deepfield::mobile_export::render_still(&r, &plan);
                if r.is_lost() {
                    Err(lost())
                } else {
                    // write_png goes through a temporary file of its own
                    deepfield::capture::write_png(&path.to_string_lossy(), plan.width, plan.height, &still)
                }
            };
            if out.send(Output::Exported(result.map(|_| path))).is_err() {
                return Exit::Closed;
            }
            continue;
        }

        if let Some((plan, shown, generation)) = phone.take() {
            let still = deepfield::mobile_export::render_still(&r, &plan);
            let frame = fit(&still, plan.width, plan.height, shown);
            if out.send(Output::Phone { frame, generation }).is_err() {
                return Exit::Closed;
            }
        }

        // before the gallery: someone waits on the dialog
        if let Some((config, cells, shown, generation)) = preset_still.take() {
            let rgba = deepfield::capture::render_cells(&r, &config, cells.0, cells.1, 300.0, false, &none);
            let frame = nearest(&rgba, cells.0, cells.1, shown);
            if out.send(Output::PresetStill { frame, generation }).is_err() {
                return Exit::Closed;
            }
        }

        // one thumbnail per pass, so the preview keeps its pace while the gallery fills in
        if !thumbs.is_empty() {
            let Job::Thumbnail { kind, config, cells, shown, generation, save } = thumbs.remove(0) else { continue };
            // a newer request for the same scene replaces this one
            if thumbs.iter().any(|j| matches!(j, Job::Thumbnail { kind: k, .. } if *k == kind)) {
                continue;
            }
            let rgba = deepfield::capture::render_cells(&r, &config, cells.0, cells.1, 300.0, false, &none);
            let frame = nearest(&rgba, cells.0, cells.1, shown);
            deepfield::thumbnail_cache::save(&save.0, kind, cells, &save.1, &rgba);
            if out.send(Output::Thumbnail { kind, frame, generation }).is_err() {
                return Exit::Closed;
            }
        }
    }
}

/// Upscales with nearest-neighbor, keeping the wallpaper's square pixels.
pub(crate) fn nearest(src: &[u8], w: u32, h: u32, shown: (u32, u32)) -> Frame {
    let (dw, dh) = (shown.0.max(1), shown.1.max(1));
    let mut rgba = vec![0u8; (dw * dh * 4) as usize];
    for y in 0..dh {
        let sy = ((y as u64 * h as u64) / dh as u64) as u32;
        for x in 0..dw {
            let sx = ((x as u64 * w as u64) / dw as u64) as u32;
            let s = ((sy * w + sx) * 4) as usize;
            let d = ((y * dw + x) * 4) as usize;
            rgba[d..d + 4].copy_from_slice(&src[s..s + 4]);
        }
    }
    Frame { width: dw, height: dh, rgba }
}

/// The whole screen fitted into the preview box. Where the screen's pixels are larger than the
/// box's they're drawn nearest-neighbor; where smaller, each box pixel averages the cells it
/// covers, as a scaled-down screen would look, rather than picking every other dither dot.
fn fit(cells: &[u8], w: u32, h: u32, shown: (u32, u32)) -> Frame {
    let (dw, dh) = (shown.0.max(1), shown.1.max(1));
    if dw >= w {
        return nearest(cells, w, h, shown);
    }
    let mut rgba = vec![0u8; (dw * dh * 4) as usize];
    for y in 0..dh {
        let y0 = (y as u64 * h as u64 / dh as u64) as u32;
        let y1 = (((y + 1) as u64 * h as u64 / dh as u64) as u32).max(y0 + 1).min(h);
        for x in 0..dw {
            let x0 = (x as u64 * w as u64 / dw as u64) as u32;
            let x1 = (((x + 1) as u64 * w as u64 / dw as u64) as u32).max(x0 + 1).min(w);
            let mut sum = [0u32; 3];
            let mut n = 0u32;
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let s = ((sy * w + sx) * 4) as usize;
                    sum[0] += cells[s] as u32;
                    sum[1] += cells[s + 1] as u32;
                    sum[2] += cells[s + 2] as u32;
                    n += 1;
                }
            }
            let d = ((y * dw + x) * 4) as usize;
            rgba[d] = (sum[0] / n) as u8;
            rgba[d + 1] = (sum[1] / n) as u8;
            rgba[d + 2] = (sum[2] / n) as u8;
            rgba[d + 3] = 255;
        }
    }
    Frame { width: dw, height: dh, rgba }
}

/// The middle of the screen at its true size: each cell `px` box pixels wide.
fn actual_pixels(cells: &[u8], w: u32, h: u32, px: u32, shown: (u32, u32)) -> Frame {
    let (dw, dh) = (shown.0.max(1), shown.1.max(1));
    let mut rgba = vec![0u8; (dw * dh * 4) as usize];
    let ox = (w * px).saturating_sub(dw) / 2;
    let oy = (h * px).saturating_sub(dh) / 2;
    for y in 0..dh {
        let sy = ((oy + y) / px).min(h - 1);
        for x in 0..dw {
            let sx = ((ox + x) / px).min(w - 1);
            let s = ((sy * w + sx) * 4) as usize;
            let d = ((y * dw + x) * 4) as usize;
            rgba[d..d + 4].copy_from_slice(&cells[s..s + 4]);
        }
    }
    Frame { width: dw, height: dh, rgba }
}
