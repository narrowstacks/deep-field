//! Everything the CPU hands the GPU for a bake and for a frame, in the buffer layouts the
//! shaders read. Each renderer (wgpu here, Metal on the Mac through `crates/ffi/`) binds these and adds
//! only what depends on its own GPU resources: whether the Earth maps loaded, the live and past
//! cloud layers, the aurora's table pass.

use crate::camera::Camera;
use crate::config::{SceneKind, WallpaperConfig};
use crate::events::{DemoMap, EventSchedule};
use crate::gpu_types::*;
use crate::scene_params::{bake_params, frame_params, needs_shells, ShaderClock};

/// A bake's parameters, and the camera it was made with, which frames reuse while the screen's
/// shape stays the same.
pub struct Bake {
    pub camera: Camera,
    pub params: BakeParams,
    /// The star meets black hole's disk, which its bake reads; zeros for other scenes.
    pub scene: SceneParamsGpu,
    /// Whether the bake traced the planets' orbit shells (lensed scenes with planets).
    pub shells: bool,
}

pub fn bake(c: &WallpaperConfig, width: u32, height: u32) -> Bake {
    let camera = Camera::new(c, width as f64 / height as f64);
    let params = bake_params(c, width, height, &camera);
    let scene = if c.scene == SceneKind::TidalDisruption {
        crate::scenes::tidal_disruption::bake_params(c)
    } else {
        SceneParamsGpu::default()
    };
    Bake { camera, params, scene, shells: needs_shells(c) }
}

/// One frame's buffers. The lists can be empty; a renderer that can't bind an empty buffer pads
/// it with one zeroed item (the counts in `frame` say how many to read).
pub struct Frame {
    pub camera: Camera,
    pub frame: FrameParams,
    pub palette: PaletteGpu,
    pub events: EventsGpu,
    pub galaxy: GalaxyGpu,
    pub scene: SceneParamsGpu,
    pub planets: Vec<PlanetGpu>,
    pub stars: Vec<StarGpu>,
    pub lights: Vec<LightGpu>,
    /// Live Earth's planets and their labels (Renderer::encode_labels); empty for other scenes.
    pub sky_planets: Vec<SkyPlanetGpu>,
    pub labels: Vec<[f32; 4]>,
}

/// Everything a frame depends on besides the config and the bake. The app reads the clock once
/// per frame and hands it in, so a frame is a pure function of these (and a render or a
/// time-lapse in one process can't change what another frame shows).
#[derive(Clone, Copy)]
pub struct FrameInput<'a> {
    /// Seconds on the scene's clock.
    pub elapsed: f64,
    /// Where the shaders' clock counts from for this look (`rebase_clock`; 0 for a render).
    pub clock_base: f64,
    /// The target's size in pixels.
    pub width: u32,
    pub height: u32,
    pub events: &'a EventSchedule,
    /// The events started by hand: kind id to start time.
    pub demo: &'a DemoMap,
    /// If given, planets and star orbits are held at this time instead (phone loops, which are
    /// too short for an orbit to read as motion and have to come round to the start).
    pub orbit_time: Option<f64>,
    /// Whether the bloom passes run (the scene then writes linear light).
    pub bloom_on: bool,
    /// Now, as Unix seconds (`live_earth::now`): the moment Live Earth shows unless it's frozen.
    pub wall_clock: f64,
    /// Earth seconds per second of the scene's clock (`--earth-timelapse`, `render` videos of
    /// Live Earth); 0 for real time.
    pub earth_time_lapse: f64,
    /// Reduced motion's calm (`motion::Motion::calm`): the frame is drawn from `motion::calmed`,
    /// without the sudden brightenings, twinkles and blinking pulsars.
    pub calm: bool,
}

impl FrameInput<'_> {
    /// The moment Live Earth shows in this frame (Unix seconds).
    pub fn earth_date(&self, c: &WallpaperConfig) -> f64 {
        crate::scenes::live_earth::date(c, self.elapsed, self.wall_clock, self.earth_time_lapse)
    }
}

/// The frame `input` describes, drawn over `bake` (its camera is reused while the target keeps
/// the bake's shape; a lensed scene baked without the orbit shells shows no planets).
pub fn frame(c: &WallpaperConfig, bake: &Bake, input: &FrameInput) -> Frame {
    let calmed;
    let c = if input.calm {
        calmed = crate::motion::calmed(c);
        &calmed
    } else {
        c
    };
    let FrameInput { elapsed, clock_base, width, height, events, demo, orbit_time, bloom_on, .. } = *input;
    let aspect = width as f64 / height as f64;
    let camera = if bake.camera.aspect == aspect { bake.camera } else { Camera::new(c, aspect) };
    let orbit = orbit_time.unwrap_or(elapsed);
    let planets = crate::planets::planets_gpu(c, orbit);
    let stars = crate::star_system::stars(c, orbit);
    let lights = crate::star_system::lights(c, &stars);
    // a lensed scene baked without shells can't show planets (until the rebake catches up)
    let planet_count = if c.scene.lensing() > 0.0 && !bake.shells { 0 } else { planets.len() };
    let clock = ShaderClock::at(elapsed, clock_base);
    let frame = frame_params(c, &camera, clock, width, height, planet_count, stars.len(), lights.len(), bloom_on);
    let palette = crate::palette::palette_gpu(c);
    // before the scene's parameters, as both renderers always did: this places the sky events
    let events_gpu = events.gpu_with_demo(elapsed, c, &camera, height, demo);
    let galaxy = if c.scene == SceneKind::Galaxy { crate::scenes::galaxy::galaxy_gpu(c, elapsed) } else { GalaxyGpu::default() };
    let earth_date = input.earth_date(c);
    let mut scene = crate::scene_params::build(c, elapsed, clock, earth_date, &camera, width, height, events, demo);
    let (mut sky_planets, mut labels) = (Vec::new(), Vec::new());
    if c.scene == SceneKind::LiveEarth {
        sky_planets = crate::scenes::live_earth::planets(c, earth_date, &scene);
        labels = crate::scenes::live_earth::labels(c, &sky_planets, &scene, &camera, width, height);
        scene.o[0] = sky_planets.len() as f32;
    } else if c.scene == SceneKind::EarthFromMoon {
        use crate::scenes::earth_from_moon;
        sky_planets = earth_from_moon::planets(c, earth_date, &scene);
        labels = earth_from_moon::labels(c, &sky_planets, &scene, &camera, width, height);
        scene.o[0] = sky_planets.len() as f32;
    } else if c.scene == SceneKind::LiveMoon {
        use crate::scenes::live_moon;
        sky_planets = live_moon::planets(c, earth_date, &scene);
        labels = live_moon::labels(c, &sky_planets, &scene, &camera, width, height);
        scene.o[0] = sky_planets.len() as f32;
    }
    Frame {
        camera,
        frame,
        palette,
        events: events_gpu,
        galaxy,
        scene,
        planets,
        stars,
        lights,
        sky_planets,
        labels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene_params::{rebase_clock, CLOCK_FADE, CLOCK_MAX_AGE, CLOCK_PERIOD};

    const DT: f64 = 1.0 / 60.0;
    const SIZE: (u32, u32) = (860, 360);

    fn config(kind: SceneKind) -> WallpaperConfig {
        let mut c = WallpaperConfig::default();
        c.scene = kind;
        if kind == SceneKind::BlackHoleMerger {
            c.bbh_speed = 4.0;
        }
        if kind == SceneKind::Quasar {
            c.quasar_knot_speed = 3.0;
        }
        c
    }

    /// The frames of a look at `elapsed` with its clock counted from `base`.
    fn look<'a>(c: &'a WallpaperConfig, demo: &DemoMap) -> impl Fn(f64, f64) -> Frame + 'a {
        let b = bake(c, SIZE.0, SIZE.1);
        let events = EventSchedule::new(7);
        let demo = demo.clone();
        move |t, base| {
            let input = FrameInput {
                elapsed: t, clock_base: base, width: SIZE.0, height: SIZE.1, events: &events, demo: &demo,
                orbit_time: None, bloom_on: false, wall_clock: 0.0, earth_time_lapse: 0.0, calm: false,
            };
            frame(c, &b, &input)
        }
    }

    /// Every float the CPU hands the shaders for a frame, but the clock's own fields, as the pass
    /// that counts most sees them: on the clock before a forced wrap, Ringed Planet's storm head
    /// moves on by the band's drift (ringedScene), and Black Hole Merger and Quasar read their
    /// own clocks from the slots that hold them for that side (Quasar's knot travel whole).
    fn floats(f: &Frame, kind: SceneKind) -> Vec<f32> {
        let mut scene = f.scene;
        if kind == SceneKind::RingedPlanet && f.frame.clock[1] > 0.5 && scene.d[3] > 0.0 {
            let wind = scene.i[2] as f64;
            scene.c[3] += (CLOCK_MAX_AGE * wind * (0.0025 + 0.004 * (0.52f64 * 19.0).cos())) as f32;
        }
        if kind == SceneKind::BlackHoleMerger && f.frame.clock[1] > 0.5 {
            scene.p[3] = f.frame.clock[2];
        }
        if kind == SceneKind::Quasar {
            if f.frame.clock[1] > 0.5 {
                (scene.b[3], scene.c[3], scene.g[1]) = (scene.h[0], scene.h[1], scene.h[2]);
                scene.i = scene.j;
            }
            // the knots' travel, whole cells and the rest put back together
            scene.b[3] += 1.4 * scene.i[0];
            scene.c[3] += 1.4 * scene.i[1];
            (scene.h, scene.i, scene.j) = ([0.0; 4], [0.0; 4], [0.0; 4]);
        }
        let mut v: Vec<f32> = bytemuck::cast_slice(bytemuck::bytes_of(&f.frame)).to_vec();
        v.truncate(v.len() - 4);
        v.remove(0);
        for b in [bytemuck::bytes_of(&f.palette), bytemuck::bytes_of(&f.events), bytemuck::bytes_of(&f.galaxy),
                  bytemuck::bytes_of(&scene), bytemuck::cast_slice(&f.planets), bytemuck::cast_slice(&f.stars),
                  bytemuck::cast_slice(&f.lights), bytemuck::cast_slice(&f.sky_planets)] {
            v.extend_from_slice(bytemuck::cast_slice(b));
        }
        v
    }

    /// The largest change between two frames' floats; a whole turn counts as none, since angles
    /// (a star's spin, say) wrap at their own periods, some of which divide the clock's.
    fn largest_change(a: &Frame, b: &Frame, kind: SceneKind) -> f32 {
        let turn = std::f32::consts::TAU;
        floats(a, kind).iter().zip(floats(b, kind)).map(|(x, y)| (x - y).abs()).map(|d| d.min((d - turn).abs())).fold(0.0, f32::max)
    }

    /// The clock the picture is mostly drawn at, and Black Hole Merger's own.
    fn clocks(f: &Frame) -> (f32, f32) {
        if f.frame.clock[1] > 0.5 { (f.frame.clock[0], f.frame.clock[2]) } else { (f.frame.time, f.scene.p[3]) }
    }

    /// The frame from `t - DT/2` to `t + DT/2` changes the buffers no more than the frame before,
    /// and the clocks move on by a frame (to a float's step at their size; Black Hole Merger's at
    /// its top speed, 4x).
    fn carries_on(at: &impl Fn(f64, f64) -> Frame, t: f64, base: f64, kind: SceneKind) {
        let (before, after) = (at(t - DT / 2.0, base), at(t + DT / 2.0, base));
        let normal = largest_change(&at(t - 1.5 * DT, base), &before, kind);
        let step = largest_change(&before, &after, kind);
        assert!(step <= 2.0 * normal + 1e-3, "{kind:?} at {t} from {base}: {step} against {normal}");
        let ((a, am), (b, bm)) = (clocks(&before), clocks(&after));
        let tol = |x: f32| 2.0 * x.abs() * f32::EPSILON + 1e-3;
        assert!((b - a - DT as f32).abs() < tol(b), "{kind:?} at {t} from {base}: {a} to {b}");
        if kind == SceneKind::BlackHoleMerger {
            assert!((bm - am - 4.0 * DT as f32).abs() < tol(bm), "merger at {t} from {base}: {am} to {bm}");
        }
    }

    /// A screen seen for a long time without a re-base: across each forced wrap of the shaders'
    /// clock, and across the end of the cross-fade after it, nothing jumps.
    #[test]
    fn frames_carry_on_across_a_forced_wrap() {
        for &kind in SceneKind::ALL {
            let c = config(kind);
            let at = look(&c, &DemoMap::new());
            for base in [0.0, rebase_clock(5e5)] {
                for n in [1.0, 2.0, 3.0, 52.0, 2000.0] {
                    let wrap = base + n * CLOCK_MAX_AGE;
                    carries_on(&at, wrap, base, kind);
                    carries_on(&at, wrap + CLOCK_FADE, base, kind);
                }
            }
        }
    }

    /// A re-base while the wallpaper is hidden needn't be continuous (nobody sees it), but the
    /// clock restarts short with one pass, the periodic motions keep their phase, and nothing
    /// but the clock changes: events (Show Me ones too), orbits and colors are the same frame.
    #[test]
    fn a_rebase_changes_only_the_clock() {
        for &kind in SceneKind::ALL {
            let c = config(kind);
            let demo: DemoMap = (1..=24u64).map(|id| (id, 3e5 - 20.0)).collect();
            let at = look(&c, &demo);
            for t in [3e5, 1e6 + 5.0, 9.7e7] {
                let base = rebase_clock(t);
                let (old, new) = (at(t, 0.0), at(t, base));
                assert!(new.frame.time < CLOCK_PERIOD as f32 && new.frame.clock[1] == 0.0);
                for period in [48.0, 400.0] {
                    assert_eq!((t - base) % period, t % period);
                }
                let (a, b) = (floats(&old, kind), floats(&new, kind));
                let differ: Vec<usize> = (0..a.len()).filter(|&i| a[i] != b[i]).collect();
                // only the slots that hold a clock: Black Hole Merger's, Quasar's knots and lobes,
                // Ringed Planet's storm head
                let clock_slots = match kind {
                    SceneKind::BlackHoleMerger | SceneKind::Quasar | SceneKind::RingedPlanet => 4,
                    // the sun and Moon follow the wall clock, which moves on between the two frames
                    SceneKind::LiveEarth | SceneKind::EarthFromMoon | SceneKind::LiveMoon => usize::MAX,
                    _ => 0,
                };
                assert!(differ.len() <= clock_slots, "{kind:?} at {t}: {} floats differ", differ.len());
                carries_on(&at, t + 10.0, base, kind);
            }
        }
    }

    /// A transition re-bases the incoming look as it starts and leaves the outgoing one on its own
    /// clock, so neither jumps while both show, even when the outgoing one was due a forced wrap.
    #[test]
    fn a_transition_rebases_only_the_incoming_look() {
        for (from, to) in [(SceneKind::GasGiant, SceneKind::AuroraOrbit), (SceneKind::Quasar, SceneKind::BlackHoleMerger),
                           (SceneKind::BlackHoleMerger, SceneKind::RingedPlanet)] {
            let (cf, ct) = (config(from), config(to));
            let (outgoing, incoming) = (look(&cf, &DemoMap::new()), look(&ct, &DemoMap::new()));
            let old_base = 0.0;
            // starting just before the outgoing look's forced wrap, so it wraps during the fade
            let start = CLOCK_MAX_AGE - 1.0;
            let new_base = rebase_clock(start);
            for t in [start + DT, start + 1.0, start + 5.0] {
                carries_on(&outgoing, t, old_base, from);
                carries_on(&incoming, t, new_base, to);
                assert_eq!(incoming(t, new_base).frame.clock[1], 0.0);
            }
        }
    }

    /// Quasar's knots at their top speed, late in a look the clock never re-based for, still move
    /// in steps far finer than a frame's: the travel past whole cells stays small.
    #[test]
    fn quasar_knots_keep_their_precision() {
        let c = config(SceneKind::Quasar);
        let at = look(&c, &DemoMap::new());
        for t in [300.0, 3e4, CLOCK_MAX_AGE - 1.0, CLOCK_MAX_AGE + 30.0] {
            let s = at(t, 0.0).scene;
            for (rest, cells) in [(s.b[3], s.i[0]), (s.c[3], s.i[1]), (s.h[0], s.j[0]), (s.h[1], s.j[1])] {
                assert!((0.0..1400.0).contains(&rest) && cells % 1000.0 == 0.0, "{t}: {rest} past {cells}");
            }
        }
    }
}
