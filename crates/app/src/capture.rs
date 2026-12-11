//! The developer flags: snapshots, the benchmark and the phone export from the command line
//! (after Dev/DevCommands.swift, Dev/Snapshot.swift and Dev/Benchmark.swift). The frames
//! themselves come from `deepfield_render::capture`.

use std::collections::HashMap;
use std::time::Instant;

use crate::config::{SceneKind, WallpaperConfig};
use crate::events::EventSchedule;
use crate::renderer::{Purpose, Renderer};
use crate::transition::TransitionStyle;

pub use deepfield_render::capture::*;

struct Opts {
    snapshot: Option<String>,
    benchmark: bool,
    scene: Option<SceneKind>,
    size: (u32, u32),
    time: f64,
    config: Option<String>,
    events: bool,
    /// every `--demo` given, checked against the scene once the config is known
    demo_specs: Vec<String>,
    /// `--preset NAME|FILE`: a saved preset, palette, scene color preset or .deepfield file
    preset: Option<String>,
    /// `--transition-from SCENE:PROGRESS[:STYLE]`: a frame partway through a schedule transition
    transition_from: Option<String>,
    /// --lock-screen: the lock screen still as it would be set (--lock-screen-smooth for its
    /// smooth style), at --size
    lock_screen: Option<bool>,
    /// `--mobile-export OUTDIR`, with `--device`, `--live`, `--smooth`, `--phone-pixel`,
    /// `--zoom`, `--shift` and `--speed` as on the Mac
    mobile_export: Option<String>,
    device: Option<String>,
    live: bool,
    smooth: bool,
    phone_pixel: i64,
    zoom: f64,
    shift: f64,
    speed: f64,
    demo: HashMap<u64, f64>,
    frames: u32,
    /// `--warmup N`: benchmark frames rendered and dropped before the timed ones
    warmup: u32,
    /// `--bench-out FILE.json`: every timed frame, for scripts/bench/ab.py
    bench_out: Option<String>,
    /// Live Earth renders read the last fetched cloud and aurora maps instead of the bundled ones.
    live_earth_cache: bool,
    /// `--prefetch-history SECONDS`: fetch a span's real past clouds and exit.
    prefetch_history: Option<f64>,
    /// `--earth-timelapse N`: Live Earth's clock runs N Earth seconds per scene second.
    earth_time_lapse: f64,
    fetch_live_earth: bool,
    /// `--uniforms OUT.json`: with --snapshot, also the buffers the frame bound
    uniforms: Option<String>,
    /// `--reduce-motion`: frames as the wallpaper draws them with the system's reduce motion on
    /// (calmed unless the config's `reduceMotion` ignores it)
    reduce_motion: bool,
}

fn parse(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts {
        snapshot: None, benchmark: false, scene: None, size: (1720, 720), time: 300.0,
        config: None, events: true, demo_specs: vec![], preset: None, transition_from: None, lock_screen: None,
        mobile_export: None, device: None, live: false, smooth: false, phone_pixel: 0, zoom: 1.0, shift: 0.0, speed: 2.0,
        demo: HashMap::new(), frames: 120, warmup: 10, bench_out: None,
        live_earth_cache: false, prefetch_history: None, earth_time_lapse: 0.0, fetch_live_earth: false, uniforms: None,
        reduce_motion: false,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = |name: &str| it.next().cloned().ok_or(format!("usage: {name} needs a value"));
        match a.as_str() {
            "--snapshot" => o.snapshot = Some(val("--snapshot")?),
            "--uniforms" => o.uniforms = Some(val("--uniforms")?),
            "--benchmark" => o.benchmark = true,
            "--scene" => {
                let s = val("--scene")?;
                o.scene = Some(SceneKind::all().iter().copied().find(|k| k.raw() == s)
                    .ok_or(format!("unknown scene {s} (see --list-scenes)"))?);
            }
            "--size" => {
                let s = val("--size")?;
                let (w, h) = s.split_once('x').ok_or("usage: --size WxH")?;
                o.size = (w.parse().map_err(|_| "bad --size")?, h.parse().map_err(|_| "bad --size")?);
                if [o.size.0, o.size.1].iter().any(|&side| side as f64 > deepfield_core::cli::render::MAX_SIDE) {
                    return Err(deepfield_core::cli::render::too_big());
                }
            }
            "--time" => o.time = val("--time")?.parse().map_err(|_| "bad --time")?,
            // at least one timed frame, or there's nothing to take a median of
            "--frames" => o.frames = val("--frames")?.parse().ok().filter(|&n| n > 0).ok_or("--frames takes a whole number above 0")?,
            "--warmup" => o.warmup = val("--warmup")?.parse().map_err(|_| "bad --warmup")?,
            "--bench-out" => o.bench_out = Some(val("--bench-out")?),
            "--config" => o.config = Some(val("--config")?),
            "--defaults" => o.config = None,
            "--no-events" => o.events = false,
            "--reduce-motion" => o.reduce_motion = true,
            "--live-earth-cache" => o.live_earth_cache = true,
            "--fetch-live-earth" => o.fetch_live_earth = true,
            "--prefetch-history" => o.prefetch_history = Some(val("--prefetch-history")?.parse().map_err(|_| "bad --prefetch-history")?),
            "--earth-timelapse" => o.earth_time_lapse = val("--earth-timelapse")?.parse().map_err(|_| "bad --earth-timelapse")?,
            "--demo" => o.demo_specs.push(val("--demo")?),
            "--preset" => o.preset = Some(val("--preset")?),
            "--transition-from" => o.transition_from = Some(val("--transition-from")?),
            "--lock-screen" => o.lock_screen = Some(false),
            "--lock-screen-smooth" => o.lock_screen = Some(true),
            "--mobile-export" => o.mobile_export = Some(val("--mobile-export")?),
            "--device" => o.device = Some(val("--device")?),
            "--live" => o.live = true,
            "--smooth" => o.smooth = true,
            "--phone-pixel" => o.phone_pixel = val("--phone-pixel")?.parse().map_err(|_| "bad --phone-pixel")?,
            "--zoom" => o.zoom = val("--zoom")?.parse().map_err(|_| "bad --zoom")?,
            "--shift" => o.shift = val("--shift")?.parse().map_err(|_| "bad --shift")?,
            "--speed" => o.speed = val("--speed")?.parse().map_err(|_| "bad --speed")?,
            other => return Err(format!("usage: unknown option {other}")),
        }
    }
    Ok(o)
}

/// The config to render, and in `o.demo` the events started with `--demo` (checked against the
/// scene, so they wait until every option that can change it is in).
fn config(o: &mut Opts) -> Result<WallpaperConfig, String> {
    let mut c = match &o.config {
        Some(path) => {
            let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
            // leniently, as the app loads its settings, so a config from another version reads
            WallpaperConfig::decode(&text).ok_or(format!("{path}: not a Deep Field config"))?
        }
        None => WallpaperConfig::default(),
    };
    if let Some(s) = o.scene {
        // as the Mac's `c.scene = ...` does, bringing in the scene's own tilt and image settings
        c.set_scene(s);
    }
    if let Some(p) = &o.preset {
        apply_preset(p, &mut c)?;
    }
    o.demo = crate::events::demo_events(&o.demo_specs, c.scene)?;
    Ok(c)
}

fn apply_preset(name: &str, c: &mut WallpaperConfig) -> Result<(), String> {
    crate::cli::keys::apply_preset(name, c, &std::env::current_dir().unwrap_or_default())
}

pub fn run_cli(args: &[String]) -> Result<(), String> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", crate::dev_usage());
        return Ok(());
    }
    if args.iter().any(|a| a == "--check-shaders") {
        return if crate::shader::check() { Ok(()) } else { Err("shader validation failed".into()) };
    }
    if crate::COMMANDS && args.iter().any(|a| a == "--quit") {
        // the older spelling of `deepfield quit`
        return crate::cli::service::run("quit", &[]);
    }
    if args.iter().any(|a| a == "--list-scenes") {
        for s in SceneKind::listed() {
            println!("{:<20} {}", s.raw(), s.title());
        }
        return Ok(());
    }
    let mut o = parse(args)?;
    if o.fetch_live_earth {
        return if crate::live_earth_feeds::fetch_now() { Ok(()) } else { Err("a Live Earth feed failed".into()) };
    }
    let c = config(&mut o)?;
    if let Some(span) = o.prefetch_history {
        // fetch a span's real clouds (from the config's frozen moment) before rendering it
        let now = crate::scenes::live_earth::now();
        let start = crate::scenes::live_earth::date(&c, 0.0, now, 0.0);
        let home = crate::astronomy::point(c.home_latitude, c.home_longitude);
        if !crate::historical_clouds::prefetch(start, span, home, c.earth_distance, now) {
            return Err("no past clouds for that moment".into());
        }
        return Ok(());
    }
    let r = Renderer::new(Purpose::Command)?;
    // Live Earth renders never fetch, and read the bundled cloud and aurora maps so they come
    // out the same every time (or the last fetched ones with --live-earth-cache); a past moment
    // waits for that day's clouds, which don't change, so it stays deterministic.
    r.earth.feeds.set_network(false);
    r.earth.feeds.set_cache(o.live_earth_cache);
    r.earth.history.set_blocking(true);
    r.earth.time_lapse.set(o.earth_time_lapse);
    // frames are timed by --time, so only the calm reaches them, not the slowed clock
    r.set_motion(crate::motion::Motion::effective(&c, o.reduce_motion));
    // GPU errors are logged rather than panicking, so each output is checked before it's
    // written, and anything else (the benchmark) fails here
    render(&r, &o, &c).and_then(|()| r.check())
}

fn render(r: &Renderer, o: &Opts, c: &WallpaperConfig) -> Result<(), String> {
    if let Some(out) = &o.mobile_export {
        return mobile_export(r, c, o, std::path::Path::new(out));
    }
    if let (Some(path), Some(smooth)) = (&o.snapshot, o.lock_screen) {
        let mut c = c.clone();
        c.lock_screen_smooth = smooth;
        let factor = crate::lock_screen::StillPlan::new(&c, o.size.0, o.size.1).factor;
        r.check_size(o.size.0.div_ceil(factor), o.size.1.div_ceil(factor))?;
        let img = crate::lock_screen::render_still(r, &c, o.size);
        r.check()?;
        write_png(path, o.size.0, o.size.1, &img)?;
        return Ok(());
    }
    let px = c.pixel_size.max(1) as u32;
    r.check_size(o.size.0.div_ceil(px), o.size.1.div_ceil(px))?;
    if let Some(path) = &o.snapshot {
        let transition = o.transition_from.as_deref().map(|s| transition_from(s, c)).transpose()?;
        if o.uniforms.is_some() {
            crate::uniform_tap::start();
        }
        let img = snapshot(r, c, o.size, o.time, o.events, &o.demo, transition.as_ref());
        r.check()?;
        write_png(path, o.size.0, o.size.1, &img)?;
        if let Some(u) = &o.uniforms {
            crate::uniform_tap::write(u)?;
        }
        return Ok(());
    }
    if o.benchmark {
        return benchmark(r, c, o);
    }
    Err("usage: nothing to do".into())
}

/// Parses `SCENE:PROGRESS[:STYLE]` (as the Mac's `--transition-from`): the look being left is the
/// current settings switched to SCENE, as picking it in the gallery would.
fn transition_from(spec: &str, c: &WallpaperConfig) -> Result<Transition, String> {
    let usage = "--transition-from expects <scene>:<progress>[:<style>]";
    let parts: Vec<&str> = spec.split(':').collect();
    if parts.len() < 2 {
        return Err(usage.into());
    }
    let kind = SceneKind::from_raw(parts[0]).ok_or(usage)?;
    let progress: f64 = parts[1].parse().map_err(|_| usage)?;
    let style = match parts.get(2) {
        Some(s) => TransitionStyle::from_raw(s).ok_or(usage)?,
        None => TransitionStyle::Dissolve,
    };
    let mut from = c.clone();
    from.set_scene(kind);
    Ok(Transition { from, progress, style })
}

/// GPU time per frame from timestamps (where the GPU has them) and wall time with the GPU drained
/// after each frame, which bounds the GPU time from above (the budget is about 2 ms per frame).
/// Frames start at `--time` and step at 24 fps, after `--warmup` dropped ones. One run is noisy:
/// another app on the GPU or a clock change moves it by more than most shader edits, so compare
/// builds with scripts/bench/ab.py, which interleaves runs and writes each one with `--bench-out`.
fn benchmark(r: &Renderer, c: &WallpaperConfig, o: &Opts) -> Result<(), String> {
    let (size, frames, warmup) = (o.size, o.frames, o.warmup);
    let px = c.pixel_size.max(1) as u32;
    let (w, h) = (size.0.div_ceil(px), size.1.div_ceil(px));
    let t0 = Instant::now();
    let baked = r.bake(w, h, c, None);
    r.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
    let bake_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let target = r.make_target(w, h, wgpu::TextureUsages::empty());
    let mut events = EventSchedule::new(1);
    events.enabled = o.events;
    // GPU time from timestamps written before and after each frame's passes, where supported
    let gpu = r.device.features().contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);
    let queries = gpu.then(|| r.device.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: 2 }));
    let resolve = r.device.create_buffer(&wgpu::BufferDescriptor {
        label: None, size: 16, usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false,
    });
    let readback = r.device.create_buffer(&wgpu::BufferDescriptor {
        label: None, size: 16, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
    });
    let period = r.queue.get_timestamp_period() as f64;
    // kept between frames, as a view keeps them
    let mut res = r.frame_resources();
    let mut wall = Vec::new();
    let mut gpu_ms = Vec::new();
    for i in 0..frames + warmup {
        let t = Instant::now();
        let mut enc = r.device.create_command_encoder(&Default::default());
        if let Some(q) = &queries {
            enc.write_timestamp(q, 0);
        }
        r.encode_frame_orbit(&mut res, &mut enc, &target, &baked, o.time + i as f64 / 24.0, 0.0, c, &events, &o.demo, None);
        if let Some(q) = &queries {
            enc.write_timestamp(q, 1);
            enc.resolve_query_set(q, 0..2, &resolve, 0);
            enc.copy_buffer_to_buffer(&resolve, 0, &readback, 0, 16);
        }
        r.queue.submit([enc.finish()]);
        r.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
        if queries.is_some() {
            let slice = readback.slice(..);
            slice.map_async(wgpu::MapMode::Read, |_| {});
            r.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
            let ts: [u64; 2] = bytemuck::pod_read_unaligned(&slice.get_mapped_range().map_err(|e| e.to_string())?[..16]);
            readback.unmap();
            if i >= warmup {
                gpu_ms.push(ts[1].wrapping_sub(ts[0]) as f64 * period / 1e6);
            }
        }
        if i >= warmup {
            wall.push(t.elapsed().as_secs_f64() * 1000.0);
        }
    }
    if let Some(path) = &o.bench_out {
        // the samples in frame order, before the sorting below
        let run = serde_json::json!({
            "scene": c.scene.raw(), "size": [size.0, size.1], "shaded": [w, h], "time": o.time,
            "warmup": warmup, "bake_ms": bake_ms,
            "gpu_ms": if gpu_ms.is_empty() { serde_json::Value::Null } else { serde_json::json!(gpu_ms) },
            "wall_ms": wall,
        });
        let out = serde_json::json!({
            "app": "wgpu", "device": r.adapter_info.name, "backend": format!("{:?}", r.adapter_info.backend),
            "shaders": crate::shader::source(), "runs": [run],
        });
        std::fs::write(path, out.to_string()).map_err(|e| format!("{path}: {e}"))?;
    }
    let stats = |v: &mut Vec<f64>| {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        (v[v.len() / 2], v[v.len() * 95 / 100])
    };
    println!("{} at {}x{} ({}x{} shaded) on {}", c.scene.title(), size.0, size.1, w, h, r.adapter_info.name);
    println!("  bake {bake_ms:.1} ms");
    if !gpu_ms.is_empty() {
        let (m, p) = stats(&mut gpu_ms);
        println!("  GPU per frame: median {m:.2} ms, p95 {p:.2} ms");
    }
    let (m, p) = stats(&mut wall);
    println!("  wall clock per frame (GPU drained each time): median {m:.2} ms, p95 {p:.2} ms");
    Ok(())
}

/// A phone movie written beside `path` and renamed over it only if the GPU hit no error, so a
/// failure leaves any earlier file at `path` alone.
fn write_movie_checked(r: &Renderer, plan: &crate::mobile_export::Plan, path: &std::path::Path, repeats: u32)
                       -> Result<(), String> {
    crate::export_file::write_replacing(path, |temp| {
        crate::mobile_export::write_movie(r, plan, temp, repeats, |_| {})?;
        r.check()
    })
}

/// `--mobile-export OUTDIR` (Dev/MobileExportCommand.swift on the Mac): the Phone section's
/// exports without the UI. Always writes the portrait still as `<name>.png` (deterministic for a given config and
/// device). With `--live` it also writes the loop, `<name>.mp4`, standing in for the Mac's Live
/// Photo pair, and `<name> preview.mp4`, the loop played three times.
fn mobile_export(r: &Renderer, c: &WallpaperConfig, o: &Opts, folder: &std::path::Path) -> Result<(), String> {
    use crate::mobile_export::{self as m, MobileOptions, PHONES};
    let mut opts = MobileOptions::default();
    let device = o.device.clone().unwrap_or_else(|| PHONES[0].key.to_string());
    if let Some(p) = PHONES.iter().find(|p| p.key == device) {
        (opts.width, opts.height) = (p.width, p.height);
    } else {
        let keys: Vec<_> = PHONES.iter().map(|p| p.key).collect();
        let usage = format!("--device expects one of {} or WIDTHxHEIGHT", keys.join(", "));
        let (w, h) = device.split_once('x').ok_or(usage.clone())?;
        opts.width = w.parse().map_err(|_| usage.clone())?;
        opts.height = h.parse().map_err(|_| usage)?;
    }
    opts.smooth = o.smooth;
    opts.pixel_size = o.phone_pixel;
    opts.framing.zoom = o.zoom;
    opts.framing.shift = o.shift;
    opts.motion_speed = o.speed;
    let plan = m::plan(c, &opts);
    let (sw, sh) = plan.shaded();
    r.check_size(sw, sh)?;
    let name = m::base_name(&plan);
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let png = folder.join(format!("{name}.png"));
    let still = m::render_still(r, &plan);
    r.check()?;
    write_png(&png.to_string_lossy(), plan.width, plan.height, &still)?;
    println!("{} ({}x{}, shaded {sw}x{sh}, cells {} px)", png.display(), plan.width, plan.height, plan.factor);
    if !o.live {
        return Ok(());
    }
    let t0 = std::time::Instant::now();
    let movie = folder.join(format!("{name}.mp4"));
    write_movie_checked(r, &plan, &movie, 1)?;
    println!("{} ({} frames, {} s at {}x, in {} ms)", movie.display(), plan.loop_.frames(), plan.loop_.duration,
             plan.loop_.speed, t0.elapsed().as_millis());
    let preview = folder.join(format!("{name} preview.mp4"));
    write_movie_checked(r, &plan, &preview, 3)?;
    println!("{}", preview.display());
    Ok(())
}
