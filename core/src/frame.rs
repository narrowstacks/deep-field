//! Everything the CPU hands the GPU for a bake and for a frame, in the buffer layouts the
//! shaders read. Each renderer (wgpu here, Metal on the Mac through `ffi/`) binds these and adds
//! only what depends on its own GPU resources: whether the Earth maps loaded, the live and past
//! cloud layers, the aurora's table pass.

use crate::camera::Camera;
use crate::config::{SceneKind, WallpaperConfig};
use crate::events::{DemoMap, EventSchedule};
use crate::gpu_types::*;
use crate::scene_params::{bake_params, frame_params, needs_shells};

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

/// The frame at `elapsed` seconds for a `width` by `height` target, drawn over a bake made with
/// `baked_camera` that did or didn't trace the orbit shells (`Bake::camera`, `Bake::shells`).
/// `orbit_time`, if given, holds planets and star orbits at that time instead (phone loops, which
/// are too short for an orbit to read as motion and have to come round to the start).
/// `bloom_on` is whether the bloom passes run (the scene then writes linear light).
#[allow(clippy::too_many_arguments)]
pub fn frame(c: &WallpaperConfig, elapsed: f64, width: u32, height: u32, baked_camera: &Camera, shells: bool,
             events: &EventSchedule, demo: &DemoMap, orbit_time: Option<f64>, bloom_on: bool) -> Frame {
    let aspect = width as f64 / height as f64;
    let camera = if baked_camera.aspect == aspect { *baked_camera } else { Camera::new(c, aspect) };
    let orbit = orbit_time.unwrap_or(elapsed);
    let planets = crate::planets::planets_gpu(c, orbit);
    let stars = crate::star_system::stars(c, orbit);
    let lights = crate::star_system::lights(c, &stars);
    // a lensed scene baked without shells can't show planets (until the rebake catches up)
    let planet_count = if c.scene.lensing() > 0.0 && !shells { 0 } else { planets.len() };
    let frame = frame_params(c, &camera, elapsed, width, height, planet_count, stars.len(), lights.len(), bloom_on);
    let palette = crate::palette::palette_gpu(c);
    // before the scene's parameters, as both renderers always did: this places the sky events
    let events_gpu = events.gpu_with_demo(elapsed, c, &camera, height, demo);
    let galaxy = if c.scene == SceneKind::Galaxy { crate::scenes::galaxy::galaxy_gpu(c, elapsed) } else { GalaxyGpu::default() };
    let mut scene = crate::scene_params::build(c, elapsed, &camera, width, height, events, demo);
    let (mut sky_planets, mut labels) = (Vec::new(), Vec::new());
    if c.scene == SceneKind::LiveEarth {
        sky_planets = crate::scenes::live_earth::planets(c, elapsed, &scene);
        labels = crate::scenes::live_earth::labels(c, &sky_planets, &scene, &camera, width, height);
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
