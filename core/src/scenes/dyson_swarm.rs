//! The Dyson swarm's SceneParams builder.

use std::f64::consts::TAU;

use glam::DVec3;

use crate::camera::Camera;
use crate::config::WallpaperConfig;
use crate::events::{self, DemoMap, EventSchedule};
use crate::gpu_types::SceneParamsGpu;
use crate::math::{normalize, v3w, v4w};
use crate::palette::level;

/// The panel seed (`S.d.w`), which also seeds the ring radii.
const SEED: f32 = 3.7;
/// Rings the shader reads a phase for: slots h to l, four to a slot.
const MAX_RINGS: usize = 20;

/// `hash13` from `shaders/metal/common.metal`, in f32 like the shader, so the rings' radii here are
/// the ones the shader works out.
fn hash13(p: [f32; 3]) -> f32 {
    let fract = |x: f32| x - x.floor();
    let q = p.map(|x| fract(x * 0.1031));
    let d = q[0] * (q[2] + 31.32) + q[1] * (q[1] + 31.32) + q[2] * (q[0] + 31.32);
    let q = q.map(|x| x + d);
    fract((q[0] + q[1]) * q[2])
}

/// Ring `k`'s orbit phase relative to the innermost ring's: Kepler, angular speed ~ r^-1.5, with
/// the radius `dsRing` in `dyson.metal` gives the ring.
fn kepler(k: usize, rings: usize, r0: f32, r1: f32) -> f64 {
    let fk = k as f32;
    let x = (fk + 0.5 + 0.5 * (hash13([fk, SEED, 1.7]) - 0.5)) / rings as f32;
    let r = f64::from(r0 + (r1 - r0) * x);
    (f64::from(r0) / r).powf(1.5)
}

pub fn build(c: &WallpaperConfig, t: f64, cam: &Camera, _width: u32, _height: u32,
             events: &EventSchedule, demo: &DemoMap) -> SceneParamsGpu {
    let mut p = SceneParamsGpu::default();
    // the scene's own frame: camera at the origin, looking down +z; the star is 1 unit across
    let (r0, r1) = (1.7, 4.3);
    let aim = normalize(DVec3::new(0.0, cam.subject_y * cam.tan_half, 1.0));
    let center = aim * 19.0;
    let rings = c.dyson_rings.max(3).min(20);
    let sc = c.dyson_star.color();
    p.a = v4w(center, 1.0);
    p.b = [sc.r, sc.g, sc.b, 4.5];
    // The innermost ring's orbit phase. Each ring's own phase is that scaled by Kepler's law, and
    // that factor breaks the 2 pi period, so every ring is wrapped by itself in f64: a long
    // uptime then costs the f32 nothing.
    let phase = t * c.dyson_orbit_speed * 0.012;
    p.c = [rings as f32, c.dyson_density.max(0.0).min(1.0) as f32, c.dyson_glint as f32, phase.rem_euclid(TAU) as f32];
    let mut phases = [0.0f32; MAX_RINGS];
    for (k, slot) in phases.iter_mut().enumerate().take(rings as usize) {
        *slot = (phase * kepler(k, rings as usize, r0 as f32, r1 as f32)).rem_euclid(TAU) as f32;
    }
    p.h = [phases[0], phases[1], phases[2], phases[3]];
    p.i = [phases[4], phases[5], phases[6], phases[7]];
    p.j = [phases[8], phases[9], phases[10], phases[11]];
    p.k = [phases[12], phases[13], phases[14], phases[15]];
    p.l = [phases[16], phases[17], phases[18], phases[19]];
    p.d = v3w(c.dyson_panel_a.light3(level::DYSON_PANEL), SEED);
    p.e = v3w(c.dyson_panel_b.light3(level::DYSON_PANEL), r0 as f32);
    p.f = v3w(c.dyson_heat.light3(level::DYSON_HEAT), r1 as f32);
    if let Some((age, mut rng)) = events.active(events::SWARM_WAVE, c.dyson_events.rate(), t, demo) {
        // a wave of panels on three neighboring rings in the outer half turns to face us
        let half = (rings / 2) as f64;
        let ring = (half + (rng.next() * half).floor()).min((rings - 3) as f64);
        p.g = [ring as f32, age as f32, 26.0, 1.0];
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SceneKind;

    const DT: f64 = 1.0 / 60.0;
    const PI: f64 = std::f64::consts::PI;

    fn scene(t: f64) -> SceneParamsGpu {
        let mut c = WallpaperConfig::default();
        c.scene = SceneKind::DysonSwarm;
        let cam = Camera::new(&c, 1720.0 / 720.0);
        build(&c, t, &cam, 1720, 720, &EventSchedule::new(1), &DemoMap::default())
    }

    fn ring_phases(p: &SceneParamsGpu) -> Vec<f32> {
        [p.h, p.i, p.j, p.k, p.l].iter().flatten().copied().collect()
    }

    /// Distance between two angles, going the short way round.
    fn circ(a: f64, b: f64) -> f64 {
        (a - b + PI).rem_euclid(TAU) - PI
    }

    /// The shader used to scale the innermost phase by (r0/r)^1.5 in f32; the per-ring phases
    /// agree with that to f32 rounding, and the innermost phase is the old one while it is under a turn.
    #[test]
    fn rings_keep_the_old_phases_at_normal_times() {
        let rings = WallpaperConfig::default().dyson_rings.max(3).min(20) as usize;
        for t in [0.0, 1.0, 300.0, 1500.0, 3000.0] {
            let p = scene(t);
            let inner = t * 0.012;
            assert_eq!(p.c[3], inner.rem_euclid(TAU) as f32);
            if inner < TAU {
                assert_eq!(p.c[3], inner as f32);
            }
            for (k, ph) in ring_phases(&p).iter().take(rings).enumerate() {
                let old = inner * kepler(k, rings, 1.7, 4.3);
                assert!(circ(f64::from(*ph), old).abs() < 1e-4 * (1.0 + old), "t {t} ring {k}: {ph} vs {old}");
            }
        }
    }

    #[test]
    fn phases_stay_bounded_and_finite_at_huge_times() {
        for t in [1.0e6, 1.0e7, 1.0e9, 1.0e12] {
            let p = scene(t);
            for v in bytemuck::bytes_of(&p).chunks(4).map(|b| f32::from_ne_bytes(b.try_into().unwrap())) {
                assert!(v.is_finite(), "t {t}");
            }
            for ph in ring_phases(&p).into_iter().chain([p.c[3]]) {
                assert!((0.0..=TAU as f32).contains(&ph), "t {t}: {ph}");
            }
        }
    }

    /// One frame moves each ring by its own small step at any uptime, never by f32 ticks.
    #[test]
    fn one_frame_moves_each_ring_by_its_orbit_step() {
        let c = WallpaperConfig::default();
        let rings = c.dyson_rings.max(3).min(20) as usize;
        for t in [300.0, 1.0e6, 1.0e7, 1.0e8] {
            let (a, b) = (ring_phases(&scene(t)), ring_phases(&scene(t + DT)));
            for k in 0..rings {
                let want = DT * 0.012 * c.dyson_orbit_speed * kepler(k, rings, 1.7, 4.3);
                let got = circ(f64::from(b[k]), f64::from(a[k]));
                assert!((got - want).abs() < 2e-6, "t {t} ring {k}: stepped {got}, want {want}");
            }
        }
    }
}
