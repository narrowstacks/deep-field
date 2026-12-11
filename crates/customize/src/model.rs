//! The parts of the settings model the Customize window takes from the library: per-scene reset
//! (the core's customization), the color presets, and the catalog's notes and named choices (the
//! black hole merger's detections and the eclipse air presets), and which controls a config shows.
//! Option titles and scene blurbs are methods on the config's enums (`deepfield::catalog`).

// MARK: per-scene reset (in the library, for the schedule too)

pub use deepfield::customization::{is_customized, resetting_scene};

// MARK: color presets (in the library, for the command line too)

pub use deepfield::color_presets::*;

// MARK: notes, which controls show, eclipse air and black hole merger detections

pub use deepfield::catalog::{control_shows, has_colors, scene_note, uses_palette, Detection};
pub use deepfield::scenes::eclipse::EclipseAirPreset;
