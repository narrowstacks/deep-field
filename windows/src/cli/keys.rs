//! Settings by key for the command line: the core's (deepfield_core::keys), plus Windows' own
//! path rules and preset list.

use std::path::{Path, PathBuf};

pub use deepfield_core::keys::*;

use crate::config::WallpaperConfig;

/// A path from the command line, relative to the folder it was run in, with `~` for the home
/// folder.
pub fn resolve(path: &str, cwd: &Path) -> PathBuf {
    deepfield_core::cli::resolve(path, cwd, &home(), deepfield_core::cli::Platform::Windows)
}

pub fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default()
}

/// Presets by name: a `.deepfield` file, the user's saved presets, the palette presets, then the
/// scene's own color presets.
pub fn apply_preset(name: &str, c: &mut WallpaperConfig, cwd: &Path) -> Result<(), String> {
    let saved = crate::presets::PresetStore::load().presets().to_vec();
    deepfield_core::keys::apply_preset(name, &resolve(name, cwd), &saved, c)
}
