//! The lock screen still (App/LockScreenStill.swift), opt-in through `lock_screen_still`. The
//! Mac keeps a still as each screen's desktop picture, which its lock screen shows. Windows has a
//! lock screen picture of its own, so the still goes there instead, through WinRT's `LockScreen`
//! (one picture for every display, rendered at the primary display's size).
//!
//! Before replacing the picture it keeps a copy of the one it replaces, and puts that back when
//! the setting is turned off. The still is re-rendered, a few seconds after the look of the scene
//! changes; a picture the user has since chosen in Windows' settings is left alone until they
//! press Set Now. Quitting leaves the still in place, which is the point.
//!
//! The wallpaper does the work, since it has the renderer and runs all the time. The Customize
//! window shows its status from `lock-screen.json` and asks for Set Now with a request file.

// Off Windows only the still itself is built (--snapshot --lock-screen); setting it is Windows'.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::config::{DitherPattern, SceneKind, WallpaperConfig, DEFAULT_TILT};
use crate::renderer::Renderer;

/// Smooth stills are shaded at up to about this many pixels (larger screens render at half or a
/// third of their resolution and are scaled up smoothly), which keeps the one-off bake under
/// roughly 0.5 GB for the black hole.
pub const MAX_SHADED_PIXELS: f64 = 6_000_000.0;


pub fn folder() -> PathBuf {
    crate::config_store::dir().join("Lock Screen")
}

pub fn state_path() -> PathBuf {
    crate::config_store::dir().join("lock-screen.json")
}

/// Written by the Customize window's Set Now; the wallpaper picks it up within a second.
pub fn request_path() -> PathBuf {
    crate::config_store::dir().join("lock-screen-request")
}

/// What the wallpaper remembers between runs, and what it tells the Customize window.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LockState {
    /// a copy of the picture the still replaced, to put back
    pub original: Option<PathBuf>,
    /// A hash of the lock screen picture as Windows kept it after we set ours. Windows stores its
    /// own copy, so comparing the picture is the way to tell whether the user changed it since.
    pub ours: Option<u64>,
    /// the still the lock screen shows
    pub current: Option<PathBuf>,
    /// what was last done, or what went wrong
    pub status: String,
    /// a render is in flight
    pub busy: bool,
}

impl LockState {
    pub fn load() -> LockState {
        std::fs::read_to_string(state_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(crate::config_store::dir());
        let Ok(text) = serde_json::to_string_pretty(self) else { return };
        let p = state_path();
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
}

/// Dithered (default): exactly the wallpaper's pixel size, color levels and dither pattern.
/// Smooth: no coarse pixels and 256 levels (the fine Bayer dither then only breaks up banding).
pub fn still_config(c: &WallpaperConfig) -> WallpaperConfig {
    let mut c = c.clone();
    if c.lock_screen_smooth {
        c.pixel_size = 1;
        c.levels = 256;
        c.dither = DitherPattern::Bayer8;
    }
    c
}

/// What the still depends on: the config minus settings that don't change it (frame rate, other
/// scenes' tilts; in smooth mode also the pixel look, which `still_config` overrides).
pub fn look(c: &WallpaperConfig) -> WallpaperConfig {
    let mut c = still_config(c);
    c.fps = 24;
    c.lock_screen_still = false;
    c.scene_tilt.clear();
    c.shared_tilt = DEFAULT_TILT;
    c.normalize_tilts();
    c
}

/// A moment where each scene looks like itself (events are off anyway).
pub fn representative_time(c: &WallpaperConfig) -> f64 {
    match c.scene {
        SceneKind::BlackHole => 444.0,
        // the stream wrapping round the hole
        SceneKind::TidalDisruption => 0.55 * c.tde_cycle_minutes * 60.0,
        // whole turns: beams on the diagonals
        SceneKind::Pulsar => 20.0 * c.pulsar_period,
        // both stars clear of each other
        SceneKind::Binary => 0.72 * c.star_orbit_minutes * 60.0,
        SceneKind::Trinary => 0.33 * c.star_orbit_minutes * 60.0,
        // star close-up: between eruptions
        _ => 130.0,
    }
}

/// The still for a screen of size pixels, as RGBA rows (also --snapshot --lock-screen).
pub fn render_still(r: &Renderer, c: &WallpaperConfig, size: (u32, u32)) -> Vec<u8> {
    let cfg = still_config(c);
    let (tw, th) = size;
    // dithered: shade one pixel per wallpaper cell and blow it up with crisp edges, like the
    // live wallpaper; smooth: shade at (up to) native resolution
    let factor = if cfg.lock_screen_smooth {
        ((tw as f64 * th as f64 / MAX_SHADED_PIXELS).sqrt().ceil() as u32).max(1)
    } else {
        cfg.pixel_size.max(1) as u32
    };
    let (w, h) = (tw.div_ceil(factor), th.div_ceil(factor));
    let cells = crate::capture::render_cells(r, &cfg, w, h, representative_time(&cfg), false, &Default::default());
    crate::capture::upscaled(&cells, w, h, factor, tw, th, !cfg.lock_screen_smooth)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look_ignores_what_the_still_does_not_show() {
        let c = WallpaperConfig::default();
        let mut d = c.clone();
        d.fps = 60;
        d.lock_screen_still = true;
        assert!(look(&c) == look(&d), "the frame rate or the switch itself changed the look");
        d.saturation = 1.9;
        assert!(look(&c) != look(&d), "a color change didn't change the look");
        // smooth mode overrides the pixel look, so changing it there doesn't re-render
        let mut s = c.clone();
        s.lock_screen_smooth = true;
        let mut t = s.clone();
        t.pixel_size = 6;
        assert!(look(&s) == look(&t));
    }
}
