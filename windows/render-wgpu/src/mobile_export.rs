//! Phone wallpapers (Mobile/MobileExport.swift): the current scene recomposed in portrait, as a
//! still and as a short loop that runs smoothly into itself. The Mac pairs the loop with the
//! still as a Live Photo (a HEIC and a QuickTime movie sharing Apple's content identifier, added
//! to Photos); that needs Apple's frameworks, so here the loop is an H.264 MP4, written with
//! Media Foundation, that a phone can play or set as a video wallpaper.

use crate::config::{DitherPattern, Frequency, PhoneFraming, SceneKind, WallpaperConfig};
use crate::renderer::Renderer;

/// An iPhone screen, in portrait pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhoneModel {
    /// for `--device`
    pub key: &'static str,
    pub name: &'static str,
    pub width: u32,
    pub height: u32,
}

pub const PHONES: [PhoneModel; 10] = [
    PhoneModel { key: "17-pro-max", name: "iPhone 17 Pro Max, 16 Pro Max", width: 1320, height: 2868 },
    PhoneModel { key: "air", name: "iPhone Air", width: 1260, height: 2736 },
    PhoneModel { key: "17-pro", name: "iPhone 17, 17 Pro, 16 Pro", width: 1206, height: 2622 },
    PhoneModel { key: "16-plus", name: "iPhone 16 Plus, 15 Plus, 15 Pro Max, 14 Pro Max", width: 1290, height: 2796 },
    PhoneModel { key: "16", name: "iPhone 16, 15, 15 Pro, 14 Pro", width: 1179, height: 2556 },
    PhoneModel { key: "16e", name: "iPhone 16e, 14, 13, 13 Pro, 12, 12 Pro", width: 1170, height: 2532 },
    PhoneModel { key: "14-plus", name: "iPhone 14 Plus, 13 Pro Max, 12 Pro Max", width: 1284, height: 2778 },
    PhoneModel { key: "13-mini", name: "iPhone 13 mini, 12 mini", width: 1080, height: 2340 },
    PhoneModel { key: "11", name: "iPhone 11, XR", width: 828, height: 1792 },
    PhoneModel { key: "se", name: "iPhone SE (2nd and 3rd generation)", width: 750, height: 1334 },
];

/// What the Phone section (or `--mobile-export`) asks for, on top of the current scene settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MobileOptions {
    pub width: u32,
    pub height: u32,
    pub smooth: bool,
    /// 0 = automatic
    pub pixel_size: i64,
    pub framing: PhoneFraming,
    /// How much faster than the wallpaper the loop moves (its 3 s would barely show the
    /// wallpaper's slow drift).
    pub motion_speed: f64,
}

impl Default for MobileOptions {
    fn default() -> MobileOptions {
        MobileOptions {
            width: 1320, height: 2868, smooth: false, pixel_size: 0, framing: PhoneFraming::default(), motion_speed: 2.0,
        }
    }
}

/// Per side; the video encoders' limits are well above this.
pub const SIZE_RANGE: (u32, u32) = (320, 4096);

pub fn clamped_side(v: u32) -> u32 {
    v.clamp(SIZE_RANGE.0, SIZE_RANGE.1)
}

/// The pixel sizes offered besides Auto.
pub const PIXEL_SIZES: [i64; 6] = [2, 3, 4, 5, 6, 8];

impl MobileOptions {
    /// The cell size used when `pixel_size` is automatic. A phone sits about twice as close as a
    /// desktop display at about twice the density, so the wallpaper's own cell size would look
    /// about the same; one notch larger keeps the dither readable on the small screen.
    pub fn auto_pixel_size(desktop: i64) -> i64 {
        ((desktop as f64 * 1.34).round() as i64).clamp(2, 12)
    }

    pub fn resolved_pixel_size(&self, desktop: i64) -> i64 {
        if self.pixel_size > 0 { self.pixel_size.min(16) } else { Self::auto_pixel_size(desktop) }
    }
}

/// The loop's motion: `duration` seconds at `fps`, with the still in the middle, covering
/// `speed` times as much scene time. The last `fade` seconds dissolve into the frames before the
/// start, so it loops.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loop {
    pub duration: f64,
    pub fps: u32,
    pub fade: f64,
    pub speed: f64,
}

impl Loop {
    pub fn frames(&self) -> u32 {
        (self.duration * self.fps as f64).round() as u32
    }
    pub fn still_offset(&self) -> f64 {
        self.duration / 2.0
    }
}

/// Everything needed to render: the adjusted config, the output size, and the shaded size.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub config: WallpaperConfig,
    pub width: u32,
    pub height: u32,
    /// output pixels per shaded pixel
    pub factor: u32,
    /// crisp cells (dithered) or smooth upscaling
    pub nearest: bool,
    pub still_time: f64,
    pub loop_: Loop,
}

impl Plan {
    pub fn shaded(&self) -> (u32, u32) {
        (self.width.div_ceil(self.factor), self.height.div_ceil(self.factor))
    }
}

pub fn plan(base: &WallpaperConfig, o: &MobileOptions) -> Plan {
    let mut c = base.clone();
    c.lock_screen_still = false;
    c.phone_framing = Some(o.framing);
    // only continuous motion: no transient events of any kind
    c.supernovae = Frequency::Off;
    c.comets = Frequency::Off;
    c.wormhole_events = Frequency::Off;
    c.comet_events = Frequency::Off;
    c.star_flares = Frequency::Off;
    let (w, h) = (clamped_side(o.width), clamped_side(o.height));
    let factor = if o.smooth {
        c.pixel_size = 1;
        c.levels = 256;
        c.dither = DitherPattern::Bayer8;
        ((w as f64 * h as f64 / crate::lock_screen::MAX_SHADED_PIXELS).sqrt().ceil() as u32).max(1)
    } else {
        let f = o.resolved_pixel_size(base.pixel_size);
        c.pixel_size = f;
        f as u32
    };
    c.lock_screen_smooth = false;
    Plan { still_time: still_time(&c), loop_: loop_for(&c, o.motion_speed), config: c, width: w, height: h, factor,
           nearest: !o.smooth }
}

/// The lock screen still's moment, except that the binary pair is caught further apart across
/// the narrow frame (there the lock screen's moment has one star behind the other).
pub fn still_time(c: &WallpaperConfig) -> f64 {
    if c.scene == SceneKind::Binary {
        0.62 * c.star_orbit_minutes * 60.0
    } else {
        crate::lock_screen::representative_time(c)
    }
}

/// About 3 s. The pulsar's loop is a whole number of turns, so its beams come round exactly.
pub fn loop_for(c: &WallpaperConfig, speed: f64) -> Loop {
    let speed = speed.clamp(0.25, 8.0);
    let mut d = 3.0;
    if c.scene == SceneKind::Pulsar {
        let p = c.pulsar_period.max(0.2) / speed;
        let turns = (3.0 / p).round().max(1.0);
        if turns * p >= 1.5 && turns * p <= 4.0 {
            d = turns * p;
        }
    }
    Loop { duration: d, fps: 30, fade: d * 0.3, speed }
}

/// A file name for the current scene and size, e.g. "Deep Field Black Hole 1320x2868".
pub fn base_name(plan: &Plan) -> String {
    format!("Deep Field {} {}x{}", plan.config.scene.title(), plan.width, plan.height)
}

// MARK: rendering

/// Many frames of one config from a single bake, at the shaded size.
pub struct Sequence<'a> {
    r: &'a Renderer,
    config: WallpaperConfig,
    baked: crate::renderer::Baked,
    target: wgpu::Texture,
    events: crate::events::EventSchedule,
}

impl<'a> Sequence<'a> {
    pub fn new(r: &'a Renderer, plan: &Plan) -> Sequence<'a> {
        let (w, h) = plan.shaded();
        let mut events = crate::events::EventSchedule::new(1);
        events.enabled = false;
        Sequence {
            r,
            config: plan.config.clone(),
            baked: r.bake(w, h, &plan.config, None),
            target: r.make_target(w, h, wgpu::TextureUsages::COPY_SRC),
            events,
        }
    }

    /// The frame at `time`, with planets and star orbits held at `orbit_time`, as RGBA rows.
    pub fn frame(&self, time: f64, orbit_time: f64) -> Vec<u8> {
        let mut enc = self.r.device.create_command_encoder(&Default::default());
        self.r.encode_frame_orbit(&mut enc, &self.target, &self.baked, time, &self.config, &self.events,
                                  &Default::default(), Some(orbit_time));
        self.r.queue.submit([enc.finish()]);
        self.r.read_rgba(&self.target)
    }
}

/// The portrait still at the output size, as RGBA rows.
pub fn render_still(r: &Renderer, plan: &Plan) -> Vec<u8> {
    let cells = Sequence::new(r, plan).frame(plan.still_time, plan.still_time);
    upscale(&cells, plan)
}

pub fn upscale(cells: &[u8], plan: &Plan) -> Vec<u8> {
    let (w, h) = plan.shaded();
    crate::capture::upscaled(cells, w, h, plan.factor, plan.width, plan.height, plan.nearest)
}

const BAYER8: [u8; 64] = [
    0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26,
    12, 44, 4, 36, 14, 46, 6, 38, 60, 28, 52, 20, 62, 30, 54, 22,
    3, 35, 11, 43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57, 25,
    15, 47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21,
];

/// `a` moving towards `b` by `weight`: cell by cell along an ordered-dither threshold when
/// dithered (every cell keeps a palette color), a plain cross-fade when smooth.
pub fn dissolve(a: &mut [u8], b: &[u8], w: u32, weight: f64, cells: bool) {
    if cells {
        // a cell switches to b once the weight passes its threshold
        let level = (weight * 64.0) as u8;
        for (i, (pa, pb)) in a.chunks_exact_mut(4).zip(b.chunks_exact(4)).enumerate() {
            let (x, y) = (i as u32 % w, i as u32 / w);
            if BAYER8[((y & 7) * 8 + (x & 7)) as usize] < level {
                pa[..3].copy_from_slice(&pb[..3]);
            }
        }
    } else {
        let k = weight as f32;
        for (pa, pb) in a.iter_mut().zip(b) {
            *pa = (*pa as f32 * (1.0 - k) + *pb as f32 * k).round() as u8;
        }
    }
}

/// Calls `body` with each frame of the loop at the shaded size, in order. Frames in the last
/// `fade` seconds dissolve into the frames one loop earlier, so the last frame leads into the
/// first.
pub fn render_loop(r: &Renderer, plan: &Plan, mut body: impl FnMut(u32, Vec<u8>) -> Result<(), String>)
                   -> Result<(), String> {
    let l = plan.loop_;
    let seq = Sequence::new(r, plan);
    let k = l.speed;
    let (start, orbit) = (plan.still_time - l.still_offset() * k, plan.still_time);
    let fade_start = l.duration - l.fade;
    for i in 0..l.frames() {
        let tau = i as f64 / l.fps as f64;
        let mut a = seq.frame(start + tau * k, orbit);
        if tau > fade_start {
            let x = (tau - fade_start) / l.fade;
            let weight = x * x * (3.0 - 2.0 * x);
            let b = seq.frame(start + (tau - l.duration) * k, orbit);
            dissolve(&mut a, &b, plan.shaded().0, weight, plan.nearest);
        }
        body(i, a)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_follow_the_mac() {
        let mut c = WallpaperConfig::default();
        c.pixel_size = 3;
        let p = plan(&c, &MobileOptions::default());
        // the automatic cell size is one notch above the desktop's
        assert_eq!(p.factor, 4);
        assert_eq!(p.shaded(), (330, 717));
        assert_eq!(p.config.supernovae, Frequency::Off);
        assert_eq!(p.loop_.frames(), 90);
        let smooth = plan(&c, &MobileOptions { smooth: true, ..Default::default() });
        // 1320 x 2868 is under the smooth shading cap, so it shades every pixel
        assert_eq!(smooth.factor, 1);
        assert_eq!(smooth.config.levels, 256);
        // a pulsar loop is whole turns long
        c.set_scene(SceneKind::Pulsar);
        let l = loop_for(&c, 2.0);
        let turns = l.duration / (c.pulsar_period / 2.0);
        assert!((turns - turns.round()).abs() < 1e-9, "{turns} turns");
        assert_eq!(clamped_side(100), 320);
    }

    #[test]
    fn dissolve_switches_whole_cells() {
        let mut a = vec![0u8; 8 * 8 * 4];
        let b = vec![200u8; 8 * 8 * 4];
        dissolve(&mut a, &b, 8, 0.5, true);
        let switched = a.chunks_exact(4).filter(|p| p[0] == 200).count();
        assert_eq!(switched, 32, "half the cells");
        assert!(a.chunks_exact(4).all(|p| p[0] == 0 || p[0] == 200), "a cell between colors");
    }

    #[test]
    fn upscale_keeps_crisp_cells_from_the_top_left() {
        let cells = [0u8, 0, 0, 255, 200, 100, 50, 255];
        let crisp = crate::capture::upscaled(&cells, 2, 1, 3, 5, 2, true);
        assert_eq!(&crisp[8..12], &[0, 0, 0, 255]);
        assert_eq!(&crisp[12..16], &[200, 100, 50, 255]);
        let smooth = crate::capture::upscaled(&cells, 2, 1, 2, 4, 1, false);
        // the second pixel sits a quarter of the way from the first cell's center to the second's
        assert_eq!(smooth[4], 50);
    }
}
