//! Deep Field's scene logic, with no platform or GPU code: the saved config and its presets and
//! schedule, the event schedule, astronomy, and each scene's per-frame parameters, as the buffer
//! layouts the shaders read. The Windows port's renderer (deepfield-render) and shell (deepfield)
//! build on it, and so can other platforms'.

// Three lints are allowed crate-wide on purpose. `manual_clamp`: `x.max(a).min(b)` turns a NaN into
// `a`, while `f64::clamp` passes it on to the GPU, and the golden frames pin the former.
// `neg_cmp_op_on_partial_ord`: `!(a < b)` is written to be true for a NaN.
// `field_reassign_with_default` is a style call in this config-heavy crate: a config is built from its defaults by overriding the few
// fields that matter, which reads better than a struct-update literal over dozens of fields.
#![allow(clippy::manual_clamp, clippy::neg_cmp_op_on_partial_ord, clippy::field_reassign_with_default)]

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
pub mod fetch;
pub mod frame;
pub mod cli;
pub mod keys;
pub mod gpu_types;
pub mod live_earth_feeds;
#[macro_use]
pub mod log;
pub mod math;
pub mod motion;
pub mod palette;
pub mod phone;
pub mod planets;
pub mod png_codec;
pub mod presets;
pub mod render_recipe;
pub mod saved;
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
pub mod text;
pub mod thumbnail_cache;
pub mod transition;
pub mod tweaks;
#[cfg(test)]
mod golden_frames;
