//! Earth from the Moon's SceneParams, planets and labels: Live Earth's Earth, seen from the top
//! of Malapert Mountain near the Moon's south pole. The Moon keeps one face toward Earth, so from
//! there Earth hangs low over the northern horizon and never sets. It only sways a few degrees
//! up, down and sideways each month (the libration), while it turns once a day and goes through
//! its phases. The peak stands about 5 km above the plains round it, high enough that Earth
//! stays above the horizon even at its lowest, which is why it was proposed for a relay station.
//! The view follows Earth's sway and keeps both Earth and the horizon in the frame.

use glam::DVec3;

use crate::astronomy;
use crate::camera::Camera;
use crate::config::WallpaperConfig;
use crate::gpu_types::{SceneParamsGpu, SkyPlanetGpu};
use crate::math::{normalize, v4w};
use crate::scenes::live_earth;

/// Malapert Mountain, selenographic latitude and longitude, degrees.
pub const SITE: (f64, f64) = (-86.0, 2.9);
/// The summit's height above the plains round it, km. The shader's ground puts the peak there.
pub const SUMMIT_KM: f64 = 5.0;
const MOON_KM: f64 = 1737.4;
const EARTH_KM: f64 = 6371.0;
/// The default view's magnification over the desktop's field of view: about 11 degrees from top
/// to bottom, so Earth fills about a sixth of the screen's height.
const BASE_ZOOM: f64 = 4.0;
/// Where the far horizon sits on screen and how high Earth's center may go, in half-heights.
const HORIZON_Y: f64 = -0.6;
const EARTH_TOP_Y: f64 = 0.7;

/// The summit at a moment: its local axes and the camera's place, Earth-fixed (Earth radii).
pub struct Site {
    pub up: DVec3,
    pub north: DVec3,
    pub east: DVec3,
    pub pos: DVec3,
}

pub fn site(date: f64) -> Site {
    let axes = astronomy::moon_axes(date);
    let local = astronomy::point(SITE.0, SITE.1);
    let up = normalize(axes[0] * local.x + axes[1] * local.y + axes[2] * local.z);
    let north = normalize(axes[2] - up * up.dot(axes[2]));
    let east = north.cross(up);
    let pos = astronomy::moon(date) + up * ((MOON_KM + SUMMIT_KM) / EARTH_KM);
    Site { up, north, east, pos }
}

/// How far the horizon lies below level, seen from the summit, radians.
fn dip() -> f64 {
    (MOON_KM / (MOON_KM + SUMMIT_KM)).acos()
}

/// Earth's center from the summit: (elevation, azimuth east of north), radians.
pub fn earth_direction(s: &Site) -> (f64, f64) {
    let e = normalize(-s.pos);
    (e.dot(s.up).asin(), e.dot(s.east).atan2(e.dot(s.north)))
}

/// Whether any of the sun shows above the summit's horizon at `date` (the ground round the peak
/// can still hide it).
pub fn sun_up(date: f64) -> bool {
    let s = site(date);
    astronomy::sun(date).dot(s.up).asin() > -dip() - 0.0047
}

/// The fraction of Earth's disk that is lit, seen from the Moon at `date`: 1 when the Moon is new.
pub fn earth_lit(date: f64) -> f64 {
    1.0 - astronomy::moon_phase(date)
}

/// The view's scale against the bake's field of view (under 1 when it's closer), its pitch and
/// its yaw east of north, radians.
fn framing(c: &WallpaperConfig, cam: &Camera, s: &Site) -> (f64, f64, f64) {
    let (elevation, azimuth) = earth_direction(s);
    let dip = dip();
    // as close as the zoom asks, but wide enough that Earth, when the libration lifts it, still
    // fits between the horizon and the top of the screen
    let base = cam.tan_half / (BASE_ZOOM * c.moon_view_zoom.max(0.1));
    let tan_v = base.max(((elevation + dip) / (EARTH_TOP_Y - HORIZON_Y)).tan());
    // tip down so the horizon lands at HORIZON_Y, turn so Earth lands at its place across
    let pitch = -dip - (HORIZON_Y * tan_v).atan();
    let yaw = azimuth - (c.moon_view_earth_x * cam.aspect * tan_v).atan();
    (tan_v / cam.tan_half, pitch, yaw)
}

/// The scene at `date`: Live Earth's parameters, from the summit. Beyond Live Earth's slots:
/// a.w = the view's scale against the bake's field of view, q = the summit's up and
/// the earthshine, r = its north.
pub fn build(c: &WallpaperConfig, date: f64, cam: &Camera, width: u32, height: u32) -> SceneParamsGpu {
    let mut p = live_earth::build(c, date, cam, width, height);
    let s = site(date);
    let (scale, pitch, yaw) = framing(c, cam, &s);
    let (sp, cp) = pitch.sin_cos();
    let (sy, cy) = yaw.sin_cos();
    let fwd = (s.east * sy + s.north * cy) * cp + s.up * sp;
    let right = s.east * cy - s.north * sy;
    let up = right.cross(fwd);
    // The bake's rays lean with the camera's roll. Turn the axes back by it so the horizon is
    // level, and shrink them by the scale so the same rays cover the narrower view.
    let (sr, cr) = cam.roll.sin_cos();
    let b = (right * cr - up * sr) * scale;
    let u = (right * sr + up * cr) * scale;
    p.a = v4w(s.pos, scale as f32);
    p.b = v4w(b, 0.0);
    p.c = v4w(u, 0.0);
    p.d = v4w(fwd, 0.0);
    // the sun always draws: the ground hides it when it's down
    p.e[3] = 1.0;
    // the Moon is underfoot, not in the sky
    p.f[3] = 0.0;
    p.q = v4w(s.up, c.moon_view_earthshine as f32);
    p.r = v4w(s.north, 0.0);
    p
}

/// The planets for the shader, from the summit: Live Earth's, with those below the horizon
/// marked hidden so they get no label.
pub fn planets(c: &WallpaperConfig, date: f64, p: &SceneParamsGpu) -> Vec<SkyPlanetGpu> {
    let mut q = *p;
    q.f[3] = (MOON_KM / EARTH_KM) as f32;
    live_earth::planets(c, date, &q)
}

/// The planets' labels, placed through the view's narrower field of view.
pub fn labels(c: &WallpaperConfig, planets: &[SkyPlanetGpu], p: &SceneParamsGpu, cam: &Camera, width: u32,
              height: u32) -> Vec<[f32; 4]> {
    let scale = p.a[3].max(1e-6);
    let mut q = *p;
    for v in [&mut q.b, &mut q.c] {
        for x in v.iter_mut().take(3) {
            *x /= scale;
        }
    }
    let mut view = *cam;
    view.tan_half *= scale as f64;
    live_earth::labels(c, planets, &q, &view, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Over three years of libration, Earth's center stays between a few degrees below level and
    /// about 11 above, so it never drops behind the horizon the summit sees.
    #[test]
    fn earth_never_sets_from_the_summit() {
        let (mut low, mut high) = (f64::MAX, f64::MIN);
        let mut t = 1_767_225_600.0; // 2026-01-01
        while t < 1_767_225_600.0 + 3.0 * 365.25 * 86400.0 {
            let (e, _) = earth_direction(&site(t));
            low = low.min(e);
            high = high.max(e);
            t += 3.0 * 3600.0;
        }
        let deg = 180.0 / std::f64::consts::PI;
        // Earth's own radius is about 0.95 degrees from here
        assert!(low > -dip() + 1.0 / 60.0, "lowest {}", low * deg);
        assert!(low * deg > -3.5 && high * deg < 11.5 && high - low > 10.0 / deg, "{} to {}", low * deg, high * deg);
    }

    /// The Moon's axes are a right-handed rotation, and x points at Earth to within the
    /// libration's 10 degrees or so.
    #[test]
    fn moon_axes_face_earth() {
        for t in [1.7e9, 1.75e9, 1.8e9] {
            let a = astronomy::moon_axes(t);
            assert!((a[0].cross(a[1]) - a[2]).length() < 1e-9);
            let to_earth = normalize(-astronomy::moon(t));
            assert!(to_earth.dot(a[0]) > (11.0f64).to_radians().cos());
        }
    }

    /// The view puts Earth where the settings say and the horizon in the lower part of the screen.
    #[test]
    fn framing_shows_earth_and_the_horizon() {
        let c = WallpaperConfig { scene: crate::config::SceneKind::EarthFromMoon, ..Default::default() };
        let cam = Camera::new(&c, 16.0 / 9.0);
        for t in [1.77e9, 1.775e9, 1.78e9, 1.785e9] {
            let p = build(&c, t, &cam, 1600, 900);
            let s = site(t);
            let scale = p.a[3] as f64;
            let axes = [DVec3::new(p.b[0] as f64, p.b[1] as f64, p.b[2] as f64) / scale,
                        DVec3::new(p.c[0] as f64, p.c[1] as f64, p.c[2] as f64) / scale,
                        DVec3::new(p.d[0] as f64, p.d[1] as f64, p.d[2] as f64)];
            let screen = |d: DVec3| {
                let l = DVec3::new(d.dot(axes[0]), d.dot(axes[1]), d.dot(axes[2]));
                let (rx, ry) = (l.x / l.z / (cam.tan_half * scale), l.y / l.z / (cam.tan_half * scale));
                let (sr, cr) = cam.roll.sin_cos();
                ((cr * rx + sr * ry) / cam.aspect, -sr * rx + cr * ry)
            };
            let (ex, ey) = screen(normalize(-s.pos));
            assert!((ex - c.moon_view_earth_x).abs() < 0.03 && ey > HORIZON_Y && ey <= EARTH_TOP_Y + 0.01, "{t}: {ex}, {ey}");
            // straight ahead at the horizon's dip, below Earth
            let (_, az) = earth_direction(&s);
            let level = (s.east * az.sin() + s.north * az.cos()) * dip().cos() - s.up * dip().sin();
            let (_, hy) = screen(level);
            assert!((hy - HORIZON_Y).abs() < 0.02, "{t}: horizon at {hy}");
        }
    }
}
