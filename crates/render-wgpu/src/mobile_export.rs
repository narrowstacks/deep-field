//! Phone wallpapers, rendered from the core's plan (deepfield_core::phone): the portrait still
//! and the loop's frames. The Mac pairs the loop with the still as a Live Photo (a HEIC and a
//! QuickTime movie sharing Apple's content identifier, added to Photos); that needs Apple's
//! frameworks, so here the loop is an H.264 MP4, written with Media Foundation, that a phone can
//! play or set as a video wallpaper.

pub use deepfield_core::phone::*;

use crate::config::WallpaperConfig;
use crate::renderer::Renderer;

// MARK: rendering

/// Many frames of one config from a single bake, at the shaded size.
pub struct Sequence<'a> {
    r: &'a Renderer,
    config: WallpaperConfig,
    baked: crate::renderer::Baked,
    target: wgpu::Texture,
    events: crate::events::EventSchedule,
    res: crate::renderer::FrameResources,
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
            res: r.frame_resources(),
        }
    }

    /// The frame at `time`, with planets and star orbits held at `orbit_time`, as RGBA rows.
    pub fn frame(&mut self, time: f64, orbit_time: f64) -> Vec<u8> {
        let mut enc = self.r.device.create_command_encoder(&Default::default());
        self.r.encode_frame_orbit(&mut self.res, &mut enc, &self.target, &self.baked, time, 0.0, &self.config, &self.events,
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

/// Calls `body` with each frame of the loop at the shaded size, in order. Frames in the last
/// `fade` seconds dissolve into the frames one loop earlier, so the last frame leads into the
/// first.
pub fn render_loop(r: &Renderer, plan: &Plan, mut body: impl FnMut(u32, Vec<u8>) -> Result<(), String>)
                   -> Result<(), String> {
    let l = plan.loop_;
    let mut seq = Sequence::new(r, plan);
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
