//! The lock screen still, opt-in through `lock_screen_still`: which config and moment it shows,
//! how finely it's shaded, and what a change must touch to need a new one. Rendering it and
//! setting it as the desktop or lock screen picture are each platform's.

use crate::config::{DitherPattern, ReduceMotion, SceneKind, WallpaperConfig, DEFAULT_TILT};

/// Smooth stills are shaded at up to about this many pixels (larger screens render at half or a
/// third of their resolution and are scaled up smoothly), which keeps the one-off bake under
/// roughly 0.5 GB for the black hole.
pub const MAX_SHADED_PIXELS: f64 = 6_000_000.0;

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
    c.reduce_motion = ReduceMotion::Calm;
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
        // every other scene, the star close-up between eruptions included
        _ => 130.0,
    }
}

/// Output pixels per shaded pixel when smooth: enough to keep the shaded size under
/// `MAX_SHADED_PIXELS`.
pub fn smooth_factor(width: u32, height: u32) -> u32 {
    ((width as f64 * height as f64 / MAX_SHADED_PIXELS).sqrt().ceil() as u32).max(1)
}

/// How to render the still for a screen of `width` x `height` pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct StillPlan {
    pub config: WallpaperConfig,
    pub time: f64,
    /// output pixels per shaded pixel
    pub factor: u32,
    /// crisp cells (dithered) or smooth upscaling
    pub nearest: bool,
}

impl StillPlan {
    /// Dithered: one shaded pixel per wallpaper cell, blown up with crisp edges like the live
    /// wallpaper. Smooth: shaded at (up to) native resolution.
    pub fn new(c: &WallpaperConfig, width: u32, height: u32) -> StillPlan {
        let config = still_config(c);
        let nearest = !config.lock_screen_smooth;
        let factor = if nearest { config.pixel_size.max(1) as u32 } else { smooth_factor(width, height) };
        StillPlan { time: representative_time(&config), config, factor, nearest }
    }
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

    #[test]
    fn smooth_factor_keeps_the_shaded_size_under_the_cap() {
        // (width, height, factor): 1, then 2 once past 6 M pixels, 3 past 24 M
        for (w, h, f) in [(1, 1, 1), (1320, 2868, 1), (3000, 2000, 1), (3000, 2001, 2), (6016, 3384, 2),
                          (7680, 4320, 3), (12000, 8000, 4)] {
            assert_eq!(smooth_factor(w, h), f, "{w}x{h}");
            let (sw, sh) = (w.div_ceil(f) as f64, h.div_ceil(f) as f64);
            assert!(sw * sh <= MAX_SHADED_PIXELS * 1.01, "{w}x{h} shades {sw}x{sh}");
        }
    }

    #[test]
    fn smooth_stills_stay_under_the_cap() {
        let mut c = WallpaperConfig::default();
        c.lock_screen_smooth = true;
        let p = StillPlan::new(&c, 6016, 3384);
        assert_eq!(p.factor, 2);
        assert!(!p.nearest);
        c.lock_screen_smooth = false;
        c.pixel_size = 3;
        assert_eq!(StillPlan::new(&c, 6016, 3384).factor, 3);
    }
}
