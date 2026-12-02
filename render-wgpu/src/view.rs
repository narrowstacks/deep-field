//! One place a scene is drawn: a display's swap chain (a Windows wallpaper window, later a Linux
//! layer-shell output) or an offscreen frame read back by the host (the Customize preview). A
//! `View` owns the surface's configuration and recovery, the cell target at the shaded size, the
//! bake and a transition in progress, so a host only makes the surface and calls `draw`.
//!
//! No platform code: the host creates the `wgpu::Surface` from its own window handles, with the
//! renderer's instance (`Renderer::for_surface` picks an adapter that can present to it).

use std::rc::Rc;

use crate::config::WallpaperConfig;
use crate::events::{DemoMap, EventSchedule};
use crate::recovery::{SurfaceAction, SurfaceRecovery};
use crate::renderer::{Baked, FrameResources, PresentPass, Renderer, TransitionPass};
use crate::scene_params::DesktopClock;
use crate::transition::TransitionStyle;

/// What a failed frame needs made again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rebuild {
    /// the host's window and its surface
    Surface,
    /// the GPU device and renderer, then every view
    Renderer,
}

/// A transition in progress (SceneLayerDriver.Fade on the Mac): the look being left, drawn from its
/// own bake and mixed with the new look by `Renderer::encode_transition`.
struct Fade {
    baked: Rc<Baked>,
    config: WallpaperConfig,
    /// the outgoing look keeps its own shader clock while it shows
    clock_base: f64,
    /// `Renderer::elapsed` when it began
    start: f64,
    duration: f64,
    seed: f32,
    style: TransitionStyle,
    /// the two frames' targets, at the shaded size, and the pass mixing them, made once per fade
    targets: Option<(wgpu::Texture, wgpu::Texture, TransitionPass)>,
    /// the outgoing frame's buffers: it goes into the same submit as the new look's frame
    res: Option<FrameResources>,
}

impl Fade {
    /// Eased progress, or None once it's over.
    fn progress(&self, now: f64) -> Option<f64> {
        let u = (now - self.start) / self.duration.max(0.001);
        if u >= 1.0 {
            return None;
        }
        let x = u.max(0.0);
        Some(x * x * (3.0 - 2.0 * x))
    }
}

/// A surface, its configuration (kept to configure it again when the swap chain is lost or
/// outdated) and its failures in a row.
struct Presenter {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    recovery: SurfaceRecovery,
}

/// One display's (or one offscreen preview's) drawing state.
pub struct View {
    /// None for an offscreen view, which only fills `cells`
    presenter: Option<Presenter>,
    /// the output's size in pixels, which the cells are the pixel size's fraction of
    size: (u32, u32),
    /// extra usages for the cell target (COPY_SRC when the host reads frames back)
    cell_usage: wgpu::TextureUsages,
    cells: Option<wgpu::Texture>,
    /// Shared with a fade while the outgoing look is drawn from it, so a re-bake then makes new
    /// textures instead of overwriting the ones the outgoing frame still reads.
    baked: Option<Rc<Baked>>,
    fade: Option<Fade>,
    /// the frame's buffers and bind groups, kept between frames
    res: Option<FrameResources>,
    /// the present pass's bind group for `cells`
    present: Option<PresentPass>,
}

/// The swap chain's format: the frame is already gamma encoded by the shaders, so the swap chain
/// must not encode again. None when the adapter can't present to the surface at all.
pub fn choose_format(formats: &[wgpu::TextureFormat]) -> Option<wgpu::TextureFormat> {
    formats.iter().copied().find(|f| !f.is_srgb()).or(formats.first().copied())
}

/// Mailbox where offered: a new frame replaces a waiting one, so the wallpaper never blocks on a
/// display it isn't paced to (and FIFO on a hidden surface can block in some drivers). FIFO is
/// the one mode every surface has.
pub fn choose_present_mode(modes: &[wgpu::PresentMode]) -> wgpu::PresentMode {
    if modes.contains(&wgpu::PresentMode::Mailbox) {
        wgpu::PresentMode::Mailbox
    } else {
        wgpu::PresentMode::Fifo
    }
}

/// A surface's size in pixels, each side at least one (a configure with zero is an error) and at
/// most the device's texture limit.
pub fn surface_extent(size: (u32, u32), max: u32) -> (u32, u32) {
    let max = max.max(1);
    (size.0.clamp(1, max), size.1.clamp(1, max))
}

/// The shaded size for an output of `size` pixels at `pixel_size`: one cell per square of that
/// many pixels, a partial one at the edges (the present pass centers the overhang).
pub fn cell_size(size: (u32, u32), pixel_size: i64) -> (u32, u32) {
    let px = pixel_size.max(1) as u32;
    (size.0.div_ceil(px).max(1), size.1.div_ceil(px).max(1))
}

/// A different pattern or direction for each screen's transition, 0 to 100 like the Mac's.
fn random_seed() -> f32 {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    // spread the clock's low bits over the range with a multiplicative hash
    (n.wrapping_mul(2_654_435_761) % 100_000) as f32 / 1000.0
}

impl View {
    /// A view presenting to `surface` (made with `r.instance`) at `size` pixels. Fails when the
    /// renderer's adapter can't present to it, so the host can make a renderer for this surface.
    pub fn new(r: &Renderer, surface: wgpu::Surface<'static>, size: (u32, u32)) -> Result<View, String> {
        if !r.adapter.is_surface_supported(&surface) {
            return Err(format!("{} can't present to this surface", r.adapter_info.name));
        }
        let caps = surface.get_capabilities(&r.adapter);
        let format = choose_format(&caps.formats).ok_or_else(|| format!("{} offers no surface format", r.adapter_info.name))?;
        let size = surface_extent(size, r.device.limits().max_texture_dimension_2d);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.0,
            height: size.1,
            present_mode: choose_present_mode(&caps.present_modes),
            desired_maximum_frame_latency: 2,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: vec![],
            // the color space wgpu always chose before it could be picked
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&r.device, &config);
        Ok(View {
            presenter: Some(Presenter { surface, config, recovery: SurfaceRecovery::default() }),
            size,
            cell_usage: wgpu::TextureUsages::empty(),
            cells: None,
            baked: None,
            fade: None,
            res: None,
            present: None,
        })
    }

    /// A view with no surface, standing for an output of `size` pixels: `draw` fills `cells`,
    /// which the host reads back (`Renderer::read_rgba`).
    pub fn offscreen(size: (u32, u32)) -> View {
        View {
            presenter: None,
            size: surface_extent(size, u32::MAX),
            cell_usage: wgpu::TextureUsages::COPY_SRC,
            cells: None,
            baked: None,
            fade: None,
            res: None,
            present: None,
        }
    }

    /// The output's size in pixels.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// The swap chain's format and present mode, or None offscreen.
    pub fn format(&self) -> Option<wgpu::TextureFormat> {
        self.presenter.as_ref().map(|p| p.config.format)
    }

    pub fn present_mode(&self) -> Option<wgpu::PresentMode> {
        self.presenter.as_ref().map(|p| p.config.present_mode)
    }

    /// The output changed size (a layer surface's configure, a preview box resized). The cells
    /// and the bake follow at the next `draw`.
    pub fn resize(&mut self, r: &Renderer, size: (u32, u32)) {
        // offscreen only the cells are a texture, and `Renderer::check_size` is the host's to ask
        let max = if self.presenter.is_some() { r.device.limits().max_texture_dimension_2d } else { u32::MAX };
        let size = surface_extent(size, max);
        if size == self.size {
            return;
        }
        self.size = size;
        if let Some(p) = &mut self.presenter {
            p.config.width = size.0;
            p.config.height = size.1;
            p.surface.configure(&r.device, &p.config);
        }
    }

    /// The last frame drawn at the shaded size, CELL_FORMAT.
    pub fn cells(&self) -> Option<&wgpu::Texture> {
        self.cells.as_ref()
    }

    /// The config of the look being left while a transition runs.
    pub fn fading_config(&self) -> Option<&WallpaperConfig> {
        self.fade.as_ref().map(|f| &f.config)
    }

    /// Draws a frame of `c` at `elapsed`. Ok(true) when one was drawn (and presented), Ok(false)
    /// when this frame is skipped (the swap chain is being configured again), or what has to be
    /// made again for frames to show. `clock` is the shader clock the host's views share (the
    /// desktop's); without one the shaders count from 0, as a preview does.
    pub fn draw(&mut self, r: &Renderer, c: &WallpaperConfig, events: &EventSchedule, elapsed: f64, demo: &DemoMap,
                mut clock: Option<&mut DesktopClock>) -> Result<bool, Rebuild> {
        let px = c.pixel_size.max(1) as u32;
        let (cw, ch) = cell_size(self.size, c.pixel_size);
        if self.cells.as_ref().map(|t| (t.width(), t.height())) != Some((cw, ch)) {
            self.cells = Some(r.make_target(cw, ch, self.cell_usage));
            self.present = None;
            self.baked = None;
        }
        if let Some(f) = &mut self.fade {
            if (f.baked.width, f.baked.height) != (cw, ch) {
                // a different pixel size (or a resize) needs the outgoing look traced at the new size
                f.baked = Rc::new(r.bake(cw, ch, &f.config, None));
                f.targets = None;
            }
        }
        let stale = match &self.baked {
            Some(b) => !b.matches(c) || (b.width, b.height) != (cw, ch),
            None => true,
        };
        if stale {
            // a new scene cuts in on a fresh clock (a transition has restarted it already); the
            // clock ignores a view baking again for the scene the others already show
            if self.fade.is_none() && self.baked.as_ref().map(|b| b.key.scene) != Some(c.scene) {
                if let Some(k) = clock.as_deref_mut() {
                    k.cut(elapsed, c.scene);
                }
            }
            // while fading, the outgoing frame may still be drawing from the current textures, and
            // then the Rc is shared, so nothing is reused
            let old = self.baked.take().and_then(|b| Rc::try_unwrap(b).ok());
            self.baked = Some(Rc::new(r.bake(cw, ch, c, old)));
        }
        let frame = match &mut self.presenter {
            None => None,
            Some(p) => match p.surface.get_current_texture() {
                // a suboptimal frame still shows, as it did before wgpu reported it apart
                wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => {
                    p.recovery.acquired();
                    Some(f)
                }
                e => {
                    return match p.recovery.failed(&e) {
                        SurfaceAction::Skip => Ok(false),
                        SurfaceAction::Reconfigure => {
                            p.surface.configure(&r.device, &p.config);
                            Ok(false)
                        }
                        SurfaceAction::RebuildSurface => Err(Rebuild::Surface),
                        SurfaceAction::RebuildRenderer => Err(Rebuild::Renderer),
                    };
                }
            },
        };
        let cells = self.cells.as_ref().unwrap();
        let baked = self.baked.as_ref().unwrap();
        let clock_base = clock.as_deref().map_or(0.0, DesktopClock::base);
        let res = self.res.get_or_insert_with(|| r.frame_resources());
        let mut enc = r.device.create_command_encoder(&Default::default());
        // the clock, read once: both looks of a transition show Live Earth at the same moment
        let now = crate::scenes::live_earth::now();
        let progress = self.fade.as_ref().and_then(|f| f.progress(elapsed));
        match (progress, &mut self.fade) {
            (Some(progress), Some(f)) => {
                if f.targets.is_none() {
                    let a = r.make_target(cw, ch, wgpu::TextureUsages::empty());
                    let b = r.make_target(cw, ch, wgpu::TextureUsages::empty());
                    let pass = r.transition_pass(&a, &b);
                    f.targets = Some((a, b, pass));
                }
                let (a, b, pass) = f.targets.as_ref().unwrap();
                let from_res = f.res.get_or_insert_with(|| r.frame_resources());
                r.encode_frame_clocked(from_res, &mut enc, a, &f.baked, elapsed, f.clock_base, now, &f.config, events, demo);
                r.encode_frame_clocked(res, &mut enc, b, baked, elapsed, clock_base, now, c, events, demo);
                r.encode_transition_pass(&mut enc, pass, cells, progress, f.seed, f.style, &f.config, c);
            }
            _ => {
                self.fade = None;
                r.encode_frame_clocked(res, &mut enc, cells, baked, elapsed, clock_base, now, c, events, demo);
            }
        }
        match (frame, &self.presenter) {
            (Some(frame), Some(p)) => {
                let view = frame.texture.create_view(&Default::default());
                let present = self.present.get_or_insert_with(|| r.present_pass(cells));
                r.encode_present(&mut enc, present, &view, p.config.format, self.size, px);
                r.queue.submit([enc.finish()]);
                r.queue.present(frame);
            }
            _ => {
                r.queue.submit([enc.finish()]);
            }
        }
        Ok(true)
    }

    /// Keeps the bake on screen as the outgoing frame (SceneLayerDriver.startFade), counted on
    /// `clock_base`, from `start` (`Renderer::elapsed`) over `seconds`. With nothing of the old
    /// look on screen yet, there's nothing to fade from, so the switch just cuts.
    pub fn start_fade(&mut self, from: &WallpaperConfig, clock_base: f64, start: f64, seconds: f64, style: TransitionStyle) {
        self.fade = match &self.baked {
            Some(old) if seconds > 0.0 && old.matches(from) => Some(Fade {
                baked: old.clone(),
                config: from.clone(),
                clock_base,
                start,
                duration: seconds,
                seed: random_seed(),
                style,
                targets: None,
                res: None,
            }),
            _ => None,
        };
    }

    /// Paused partway through a transition: ends it, so the next frame drawn is the new look.
    pub fn end_fade(&mut self) -> bool {
        self.fade.take().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::Purpose;
    use wgpu::PresentMode as P;
    use wgpu::TextureFormat as F;

    #[test]
    fn the_swap_chain_never_encodes_gamma_again() {
        assert_eq!(choose_format(&[F::Bgra8UnormSrgb, F::Bgra8Unorm, F::Rgba8Unorm]), Some(F::Bgra8Unorm));
        assert_eq!(choose_format(&[F::Rgba16Float, F::Bgra8UnormSrgb]), Some(F::Rgba16Float));
        // only sRGB offered: take it rather than nothing
        assert_eq!(choose_format(&[F::Bgra8UnormSrgb]), Some(F::Bgra8UnormSrgb));
        // an adapter that can't present to the surface offers none
        assert_eq!(choose_format(&[]), None);
    }

    #[test]
    fn mailbox_where_offered_else_fifo() {
        assert_eq!(choose_present_mode(&[P::Fifo, P::Mailbox, P::Immediate]), P::Mailbox);
        assert_eq!(choose_present_mode(&[P::Fifo, P::Immediate]), P::Fifo);
        assert_eq!(choose_present_mode(&[P::FifoRelaxed]), P::Fifo);
        assert_eq!(choose_present_mode(&[]), P::Fifo);
    }

    #[test]
    fn surface_sizes_are_clamped_to_one_and_the_limit() {
        assert_eq!(surface_extent((2560, 1440), 8192), (2560, 1440));
        assert_eq!(surface_extent((0, 0), 8192), (1, 1));
        assert_eq!(surface_extent((0, 720), 8192), (1, 720));
        assert_eq!(surface_extent((16384, 9000), 8192), (8192, 8192));
        assert_eq!(surface_extent((5, 5), 0), (1, 1));
    }

    #[test]
    fn cells_cover_the_output_with_partial_edges() {
        assert_eq!(cell_size((2560, 1440), 3), (854, 480));
        assert_eq!(cell_size((1920, 1080), 1), (1920, 1080));
        assert_eq!(cell_size((1921, 1080), 2), (961, 540));
        // a pixel size under 1 counts as 1, and a tiny output still has a cell
        assert_eq!(cell_size((100, 50), 0), (100, 50));
        assert_eq!(cell_size((1, 1), 8), (1, 1));
    }

    /// The frames a view draws are the ones the renderer's calls drew before views, byte for byte:
    /// with and without bloom, after a pixel size change, and through a transition.
    #[test]
    #[ignore = "needs a GPU: cargo test -p deepfield-render --lib -- --ignored"]
    fn a_view_draws_what_the_renderer_draws() {
        use crate::config::SceneKind;
        let r = Renderer::new(Purpose::Command).expect("a GPU");
        let events = EventSchedule::new(1);
        let demo = DemoMap::new();
        let screen = (301, 170);
        let direct = |c: &WallpaperConfig, t: f64, base: f64| {
            let (w, h) = cell_size(screen, c.pixel_size);
            let baked = r.bake(w, h, c, None);
            let target = r.make_target(w, h, wgpu::TextureUsages::COPY_SRC);
            let mut enc = r.device.create_command_encoder(&Default::default());
            let now = crate::scenes::live_earth::now();
            r.encode_frame_clocked(&mut r.frame_resources(), &mut enc, &target, &baked, t, base, now, c, &events, &demo);
            r.queue.submit([enc.finish()]);
            r.read_rgba(&target)
        };
        let mut view = View::offscreen(screen);
        let mut clock = DesktopClock::default();
        for (scene, bloom, px) in [(SceneKind::BlackHole, 0.0, 3), (SceneKind::GasGiant, 0.6, 3), (SceneKind::RingedPlanet, 0.0, 2)] {
            let mut c = WallpaperConfig::default();
            c.set_scene(scene);
            c.bloom = bloom;
            c.pixel_size = px;
            for t in [300.0, 300.5] {
                assert!(view.draw(&r, &c, &events, t, &demo, None).unwrap());
                let drawn = r.read_rgba(view.cells().unwrap());
                // a scene, not a black frame from a missing pipeline
                assert!(drawn.chunks(4).any(|p| p[0] > 8 || p[1] > 8 || p[2] > 8), "{scene:?} drew black");
                assert_eq!(drawn, direct(&c, t, 0.0), "{scene:?} at {t}");
            }
            // On a shared clock: the cut to a new scene restarts it, as the wallpaper's did. Past
            // a clock period, so the restart moves the base (rebase_clock floors to a period).
            let t = 20_000.0 * (clock.base() / 19_200.0 + 1.0) + 100.0;
            let before = clock.base();
            let mut shared = View::offscreen(screen);
            assert!(shared.draw(&r, &c, &events, t, &demo, Some(&mut clock)).unwrap());
            assert!(clock.base() > before, "{scene:?}: the cut restarted the clock ({before} to {})", clock.base());
            let drawn = r.read_rgba(shared.cells().unwrap());
            assert_eq!(drawn, direct(&c, t, clock.base()), "{scene:?} clocked");
            // Ringed Planet's shader terms repeat over a clock period, so a restart looks the same
            if scene != SceneKind::RingedPlanet {
                assert_ne!(drawn, direct(&c, t, 0.0), "{scene:?}: the restarted clock shows");
            }
        }
        // a transition from the last look to another, half way
        let from = { let mut c = WallpaperConfig::default(); c.set_scene(SceneKind::RingedPlanet); c.pixel_size = 2; c };
        let mut to = from.clone();
        to.set_scene(SceneKind::Galaxy);
        view.start_fade(&from, 0.0, 500.0, 2.0, TransitionStyle::Dissolve);
        assert_eq!(view.fading_config().map(|c| c.scene), Some(SceneKind::RingedPlanet));
        assert!(view.draw(&r, &to, &events, 501.0, &demo, None).unwrap());
        assert!(view.fading_config().is_some(), "still fading half way");
        // both looks' frames went into one submit, each with its own buffers
        let (w, h) = cell_size(screen, to.pixel_size);
        let mixed = {
            let f = view.fade.as_ref().unwrap();
            let (from_baked, to_baked) = (r.bake(w, h, &from, None), r.bake(w, h, &to, None));
            let target = r.make_target(w, h, wgpu::TextureUsages::COPY_SRC);
            let (a, b) = (r.make_target(w, h, wgpu::TextureUsages::empty()), r.make_target(w, h, wgpu::TextureUsages::empty()));
            let mut enc = r.device.create_command_encoder(&Default::default());
            r.encode_frame(&mut enc, &a, &from_baked, 501.0, &from, &events, &demo);
            r.encode_frame(&mut enc, &b, &to_baked, 501.0, &to, &events, &demo);
            r.encode_transition(&mut enc, &target, &a, &b, f.progress(501.0).unwrap(), f.seed, f.style, &from, &to);
            r.queue.submit([enc.finish()]);
            r.read_rgba(&target)
        };
        assert_eq!(r.read_rgba(view.cells().unwrap()), mixed, "half way through the transition");
        assert!(view.draw(&r, &to, &events, 503.0, &demo, None).unwrap());
        assert!(view.fading_config().is_none(), "over after its duration");
        assert_eq!(r.read_rgba(view.cells().unwrap()), direct(&to, 503.0, 0.0));
        r.check().unwrap();
    }

    /// A view reads the Earth maps in the background and then draws what a one-off render does,
    /// which waits for the read the view started.
    #[test]
    #[ignore = "needs a GPU: cargo test -p deepfield-render --lib -- --ignored"]
    fn a_view_shows_the_earth_maps_once_read() {
        use crate::config::SceneKind;
        if crate::earth_maps::directory().is_none() {
            return;
        }
        let r = Renderer::new(Purpose::Command).expect("a GPU");
        r.earth.feeds.allow_network.set(false);
        r.earth.feeds.use_cache.set(false);
        let events = EventSchedule::new(1);
        let demo = DemoMap::new();
        let mut c = WallpaperConfig::default();
        c.set_scene(SceneKind::LiveEarth);
        // a moment far ahead keeps the bundled clouds
        c.earth_freeze_time = true;
        c.earth_frozen_time = 4_102_444_800.0;
        let screen = (301, 170);
        let mut view = View::offscreen(screen);
        assert!(view.draw(&r, &c, &events, 300.0, &demo, None).unwrap());
        let one_off = {
            let (w, h) = cell_size(screen, c.pixel_size);
            let baked = r.bake(w, h, &c, None);
            let target = r.make_target(w, h, wgpu::TextureUsages::COPY_SRC);
            let mut enc = r.device.create_command_encoder(&Default::default());
            r.encode_frame(&mut enc, &target, &baked, 300.0, &c, &events, &demo);
            r.queue.submit([enc.finish()]);
            r.read_rgba(&target)
        };
        let start = std::time::Instant::now();
        loop {
            assert!(view.draw(&r, &c, &events, 300.0, &demo, None).unwrap());
            if r.read_rgba(view.cells().unwrap()) == one_off {
                break;
            }
            assert!(start.elapsed().as_secs() < 20, "the view never drew the maps");
        }
        r.check().unwrap();
    }

    #[test]
    fn an_offscreen_view_keeps_a_readable_size() {
        let v = View::offscreen((0, 300));
        assert_eq!(v.size(), (1, 300));
        assert_eq!(v.format(), None);
        assert_eq!(v.present_mode(), None);
        assert!(v.cells().is_none() && v.fading_config().is_none());
    }
}
