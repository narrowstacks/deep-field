//! Deep Field's wgpu renderer, for the platforms that don't have Metal: the shaders translated to
//! WGSL, the bakes and frames, offscreen captures, the Earth maps and Live Earth's feeds, the lock
//! screen still and the phone export. No platform code; the Windows shell (deepfield) drives it,
//! through a `view::View` per surface.

// the scene logic's modules at this crate's root, so `crate::config` reads the same here
pub use deepfield_core::{
    app_state, astronomy, camera, color_presets, config, config_store, customization, demo, events, frame, gpu_types,
    math, motion, palette, planets, presets, render_recipe, scene_params, scenes, schedule, sky_cover, sky_planets, star_system, transition,
    tweaks,
};

pub mod blue_noise;
pub mod capture;
pub mod earth_maps;
pub mod export_file;
pub mod historical_clouds;
pub mod http;
pub mod live_earth_feeds;
pub mod lock_screen;
pub mod mobile_export;
pub mod no_gpu;
pub mod recovery;
pub mod renderer;
pub mod shader;
pub mod uniform_tap;
pub mod view;
