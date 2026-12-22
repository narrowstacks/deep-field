//! Live Moon's SceneParams, planets and labels: the Moon now, close up, as a telescope on Earth
//! shows it. The view stays locked on the Moon with the celestial north pole up, as from the
//! northern hemisphere, or turned half round with south up, as from the southern hemisphere.
//! The phase, the libration (the slow nod and sway that shows a little more of one edge, then
//! of the other), lunar eclipses and the stars and planets behind the Moon are all real. The
//! view is from Earth's center: from a real place, parallax moves the Moon by up to about two
//! of its own widths against the stars, but its face and phase look the same.

use glam::DVec3;

use crate::astronomy;
use crate::camera::Camera;
use crate::config::WallpaperConfig;
use crate::gpu_types::{SceneParamsGpu, SkyPlanetGpu};
use crate::math::{normalize, v4w};
use crate::scenes::live_earth;

const MOON_KM: f64 = 1737.4;
const EARTH_KM: f64 = 6371.0;
/// The Moon's height on screen at size 1, as a fraction of the screen's height.
const BASE_SIZE: f64 = 0.75;

/// The view's axes at `date`: right, up and forward, Earth-fixed, and the tangent of half the
/// view's height.
pub fn view(c: &WallpaperConfig, date: f64, aspect: f64) -> (DVec3, DVec3, DVec3, f64) {
    let moon = astronomy::moon(date);
    let to_moon = normalize(moon);
    let tan_r = (MOON_KM / EARTH_KM / moon.length()).asin().tan();
    let tan_v = tan_r / (BASE_SIZE * c.live_moon_size.max(0.05));
    // the celestial pole up (Earth's axis, z), or the south pole from the southern hemisphere
    let pole = if c.live_moon_southern { -DVec3::Z } else { DVec3::Z };
    let up0 = normalize(pole - to_moon * to_moon.dot(pole));
    let right0 = to_moon.cross(up0);
    // turn the view so the Moon sits where asked across the screen
    let fwd = normalize(to_moon - right0 * (c.live_moon_x * aspect * tan_v));
    let up = normalize(up0 - fwd * fwd.dot(up0));
    let right = fwd.cross(up);
    (right, up, fwd, tan_v)
}

/// Whether the lit part of the Moon grows at `date` (waxing, from new to full).
pub fn waxing(date: f64) -> bool {
    astronomy::moon_phase(date + 3600.0) > astronomy::moon_phase(date)
}

/// The scene at `date`: Live Earth's sun, Moon, stars and planets, from Earth's center. Beyond
/// Live Earth's slots: a.w = the view's field of view against the bake's, f.w = the Moon's true
/// radius, q = the Moon's own x axis (toward 0 N 0 E on the Moon) and the earthshine, r = its
/// y axis (toward 0 N 90 E) and the relief.
pub fn build(c: &WallpaperConfig, date: f64, cam: &Camera, width: u32, height: u32) -> SceneParamsGpu {
    let mut p = live_earth::build(c, date, cam, width, height);
    let aspect = width as f64 / height.max(1) as f64;
    let (right, up, fwd, tan_v) = view(c, date, aspect);
    let scale = tan_v / cam.tan_half;
    // the bake's rays lean with the camera's roll: turn the axes back by it, and shrink them by
    // the scale so the same rays cover the narrower view
    let (sr, cr) = cam.roll.sin_cos();
    p.a = v4w(DVec3::ZERO, scale as f32);
    p.b = v4w((right * cr - up * sr) * scale, 0.0);
    p.c = v4w((right * sr + up * cr) * scale, 0.0);
    p.d = v4w(fwd, 0.0);
    // the sun draws when it's in view (in a solar eclipse, behind the Moon)
    p.e[3] = 1.0;
    p.f[3] = (MOON_KM / EARTH_KM) as f32;
    // the planets at their true size: through a telescope's narrow view, Jupiter and Saturn show
    // as small disks
    p.o[1] = 1.0;
    let axes = astronomy::moon_axes(date);
    p.q = v4w(axes[0], c.live_moon_earthshine as f32);
    p.r = v4w(axes[1], c.live_moon_relief as f32);
    p
}

/// The planets for the shader: Live Earth's, with those behind the Moon marked hidden so they
/// get no label.
pub fn planets(c: &WallpaperConfig, date: f64, p: &SceneParamsGpu) -> Vec<SkyPlanetGpu> {
    live_earth::planets(c, date, p)
}

/// The planets' labels, placed through the view's narrower field of view, beside the planets'
/// true-size disks.
pub fn labels(c: &WallpaperConfig, planets: &[SkyPlanetGpu], p: &SceneParamsGpu, cam: &Camera, width: u32,
              height: u32) -> Vec<[f32; 4]> {
    let true_size = WallpaperConfig { earth_planet_size: 1.0, ..c.clone() };
    crate::scenes::earth_from_moon::labels(&true_size, planets, p, cam, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(southern: bool) -> WallpaperConfig {
        WallpaperConfig { scene: crate::config::SceneKind::LiveMoon, live_moon_southern: southern, ..Default::default() }
    }

    #[test]
    fn the_moon_fills_the_asked_part_of_the_screen() {
        let c = config(false);
        for step in 0..30 {
            let t = 1_765_000_000.0 + step as f64 * 86_400.0;
            let (_, _, fwd, tan_v) = view(&c, t, 16.0 / 9.0);
            let moon = astronomy::moon(t);
            let r = (MOON_KM / EARTH_KM / moon.length()).asin().tan() / tan_v;
            assert!((r - BASE_SIZE).abs() < 1e-6, "{t}: {r}");
            assert!(fwd.dot(normalize(moon)) > 0.9999);
        }
    }

    #[test]
    fn the_south_view_is_the_north_view_turned_half_round() {
        let t = 1_765_000_000.0;
        let (rn, un, fnn, _) = view(&config(false), t, 1.5);
        let (rs, us, fs, _) = view(&config(true), t, 1.5);
        assert!((fnn - fs).length() < 1e-9);
        assert!((un + us).length() < 1e-9 && (rn + rs).length() < 1e-9);
        // from the north, celestial north is up and east (the way the sky turns from) is left
        assert!(un.z > 0.0 && rn.dot(DVec3::Z.cross(fnn)) < 0.0);
    }

    #[test]
    fn waxing_follows_the_phase() {
        // the full Moon of 2025-12-04 23:14 UTC
        let full = 1_764_890_040.0;
        assert!(waxing(full - 3.0 * 86_400.0));
        assert!(!waxing(full + 3.0 * 86_400.0));
    }
}
