//! Deep Field's scene logic, with no platform or GPU code: the saved config and its presets and
//! schedule, the event schedule, astronomy, and each scene's per-frame parameters, as the buffer
//! layouts the shaders read. The Windows port's renderer (deepfield-render) and shell (deepfield)
//! build on it, and so can other platforms'.

pub mod app_state;
pub mod astronomy;
pub mod camera;
pub mod catalog;
pub mod cloud_history;
pub mod download_limits;
pub mod color_presets;
pub mod config;
pub mod config_store;
pub mod customization;
pub mod demo;
pub mod diagnostics;
pub mod events;
pub mod frame;
pub mod cli;
pub mod keys;
pub mod gpu_types;
pub mod live_earth_feeds;
#[macro_use]
pub mod log;
pub mod math;
pub mod palette;
pub mod phone;
pub mod planets;
pub mod presets;
pub mod scene_params;
pub mod scenes;
pub mod schedule;
pub mod settings;
pub mod sky_cover;
pub mod sky_planets;
pub mod sliders;
pub mod star_map;
pub mod star_system;
pub mod store;
pub mod still;
#[cfg(feature = "system-calendar")]
pub mod system_calendar;
pub mod transition;
pub mod tweaks;
#[cfg(test)]
mod golden_frames;
