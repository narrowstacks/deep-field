//! The Wayland side of the wallpaper: one wlr-layer-shell surface per output on the background
//! layer, which the compositor keeps under every window, as `x11` does with a desktop-type window.
//!
//! Each surface is anchored to all four edges of its output with no exclusive zone (panels keep
//! their room and the wallpaper fills behind them), takes no keyboard focus and has an empty input
//! region, so clicks reach whatever is under it. KWin, Sway, Hyprland, niri, COSMIC, labwc, Wayfire
//! and Cinnamon's Muffin offer layer-shell. GNOME's Mutter does not, and there the wallpaper falls
//! back to Xwayland (`backend`).
//!
//! The scene is drawn at the output's physical pixels and the compositor told the logical size
//! through `wp_viewporter`, with the scale from `wp_fractional_scale_v1`, so a fractionally scaled
//! output never resamples the dither. Without a viewporter the integer buffer scale is used.

use std::cell::RefCell;
use std::os::fd::AsRawFd;
use std::ptr::NonNull;
use std::time::{Duration, Instant};

use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState, FrameCallbackData, Region};
use smithay_client_toolkit::dispatch2::Dispatch2;
use smithay_client_toolkit::output::{OutputHandler, OutputInfo, OutputState};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure,
};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::{delegate_dispatch2, delegate_registry, registry_handlers};
use wayland_client::backend::WaylandError;
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_output, wl_surface};
use wayland_client::{Connection, EventQueue, Proxy, QueueHandle};
use wayland_protocols::wp::fractional_scale::v1::client::{wp_fractional_scale_manager_v1, wp_fractional_scale_v1};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};

use super::backend::Happening;
use super::kwin::KwinFeed;
use super::rect::Rect;

/// The layer surfaces' namespace, which compositors match rules on (niri's `^deepfield$` puts it
/// in the overview's backdrop, Hyprland's `layerrule` can blur or hide it).
const NAMESPACE: &str = "deepfield";

/// How long a frame callback can stay unanswered before the surface counts as covered. A shown
/// surface's comes back by the next repaint, a few milliseconds at any refresh rate; compositors
/// that skip surfaces nobody sees (wlroots, niri, Hyprland) hold it until the surface shows again.
const FRAME_SILENCE: Duration = Duration::from_millis(500);

/// How often a surface whose last frame callback came back is asked again. Each ask repaints one
/// pixel, so the compositor wakes this often even while the scene is paused.
const FRAME_ASK_EVERY: Duration = Duration::from_secs(1);

/// A layer surface the wallpaper draws to, and what the compositor last told it.
struct Surf {
    id: u32,
    monitor: Rect,
    layer: LayerSurface,
    viewport: Option<wp_viewport::WpViewport>,
    fractional: Option<wp_fractional_scale_v1::WpFractionalScaleV1>,
    /// The size the compositor gave the surface, in logical pixels; none before its first configure.
    logical: Option<(u32, u32)>,
    /// The fractional scale in 120ths (`wp_fractional_scale_v1`'s unit), or the output's guess.
    scale120: u32,
    /// The integer scale, for compositors without a viewporter.
    int_scale: i32,
    /// The physical size the GPU surface was made at. A configure or scale that changes it makes
    /// the surface again (`Happening::Gone`), since the view's textures are that size.
    made_at: Option<(u32, u32)>,
    /// When the frame callback still unanswered was asked for.
    frame_asked: Option<Instant>,
    /// When the last one came back.
    frame_answered: Option<Instant>,
    covered: bool,
    gone: bool,
}

impl Surf {
    fn physical(&self) -> Option<(u32, u32)> {
        let (w, h) = self.logical?;
        Some(if self.viewport.is_some() { scaled(w, h, self.scale120) } else { scaled(w, h, self.int_scale.max(1) as u32 * 120) })
    }

    /// The viewport's destination or the buffer scale, applied with the GPU's next present.
    fn apply_scale(&self) {
        let Some((w, h)) = self.logical else { return };
        match &self.viewport {
            Some(v) => v.set_destination(w as i32, h as i32),
            None => self.layer.wl_surface().set_buffer_scale(self.int_scale.max(1)),
        }
    }

    /// A size or scale change after the GPU surface was made: it is made again at the new size.
    fn check_size(&mut self, happenings: &mut Vec<Happening>) {
        if let (Some(made), Some(now)) = (self.made_at, self.physical()) {
            if made != now && !self.gone {
                log_info!("the wallpaper surface on the display at {},{} is now {}x{} pixels (was {}x{}); making it again",
                          self.monitor.x, self.monitor.y, now.0, now.1, made.0, made.1);
                self.gone = true;
                happenings.push(Happening::Gone(self.id));
            }
        }
    }
}

/// `w`x`h` logical pixels at a scale in 120ths, rounded as the fractional scale protocol says.
fn scaled(w: u32, h: u32, scale120: u32) -> (u32, u32) {
    let s = scale120.max(1) as u64;
    let f = |v: u32| ((v as u64 * s + 60) / 120).max(1) as u32;
    (f(w), f(h))
}

struct State {
    registry: RegistryState,
    outputs: OutputState,
    compositor: Option<CompositorState>,
    layer_shell: Option<LayerShell>,
    fractional: Option<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1>,
    viewporter: Option<wp_viewporter::WpViewporter>,
    surfs: Vec<Surf>,
    happenings: Vec<Happening>,
}

impl State {
    fn surf_of(&mut self, surface: &wl_surface::WlSurface) -> Option<&mut Surf> {
        self.surfs.iter_mut().find(|s| s.layer.wl_surface() == surface)
    }
}

/// The connection to the compositor.
pub struct Wayland {
    conn: Connection,
    queue: RefCell<EventQueue<State>>,
    state: RefCell<State>,
    qh: QueueHandle<State>,
    next_id: std::cell::Cell<u32>,
    /// KWin's windows, which tell when they cover a display where frame callbacks don't.
    kwin: Option<KwinFeed>,
}

impl Wayland {
    /// Connects to `$WAYLAND_DISPLAY`. With `layer_shell`, an error when the compositor has no
    /// wlr-layer-shell (GNOME); without, only the outputs are wanted (the one-off questions).
    pub fn connect(layer_shell: bool) -> Result<Wayland, String> {
        let conn = Connection::connect_to_env().map_err(|e| e.to_string())?;
        let (globals, mut queue) = registry_queue_init::<State>(&conn).map_err(|e| e.to_string())?;
        let qh = queue.handle();
        let (compositor, shell, fractional, viewporter) = if layer_shell {
            let compositor = CompositorState::bind(&globals, &qh).map_err(|e| e.to_string())?;
            let shell = LayerShell::bind(&globals, &qh).map_err(|e| format!("no wlr-layer-shell ({e})"))?;
            (Some(compositor), Some(shell), globals.bind(&qh, 1..=1, NoEvents).ok(), globals.bind(&qh, 1..=1, NoEvents).ok())
        } else {
            (None, None, None, None)
        };
        let mut state = State {
            registry: RegistryState::new(&globals),
            outputs: OutputState::new(&globals, &qh),
            compositor,
            layer_shell: shell,
            fractional,
            viewporter,
            surfs: Vec::new(),
            happenings: Vec::new(),
        };
        // the outputs, then their xdg-output names and logical geometry
        for _ in 0..2 {
            queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
        }
        state.happenings.clear();
        if layer_shell {
            log_info!("drawing through wlr-layer-shell (fractional scale: {}, viewporter: {})",
                      state.fractional.is_some(), state.viewporter.is_some());
        }
        Ok(Wayland { conn, queue: RefCell::new(queue), state: RefCell::new(state), qh, next_id: std::cell::Cell::new(1), kwin: None })
    }

    /// Follows KWin's windows too, where KWin is the compositor.
    pub fn following_kwin(mut self, wake: &super::Waker) -> Wayland {
        self.kwin = KwinFeed::start(wake.clone());
        self
    }

    pub fn fd(&self) -> i32 {
        self.conn.backend().poll_fd().as_raw_fd()
    }

    pub fn flush(&self) {
        let _ = self.conn.flush();
    }

    /// Reads what the compositor sent without waiting, and returns what it means for the screens.
    /// An error when the connection is lost (the compositor stopped).
    pub fn poll_events(&self) -> Result<Vec<Happening>, String> {
        let mut queue = self.queue.borrow_mut();
        let mut state = self.state.borrow_mut();
        queue.dispatch_pending(&mut state).map_err(|e| e.to_string())?;
        // Read only when the socket has data. The GPU driver reads this connection from its own
        // thread, and libwayland makes a read wait until every thread that prepared one reads too,
        // so reading an empty socket could wait on the driver's thread until the compositor sends
        // something. Dropping the guard cancels the read.
        if let Some(guard) = queue.prepare_read() {
            let mut fd = [libc::pollfd { fd: guard.connection_fd().as_raw_fd(), events: libc::POLLIN, revents: 0 }];
            if unsafe { libc::poll(fd.as_mut_ptr(), 1, 0) } > 0 {
                match guard.read() {
                    Ok(_) => {}
                    Err(WaylandError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(e) => return Err(e.to_string()),
                }
            }
        }
        queue.dispatch_pending(&mut state).map_err(|e| e.to_string())?;
        Ok(std::mem::take(&mut state.happenings))
    }

    fn roundtrip(&self) -> Result<(), String> {
        let mut queue = self.queue.borrow_mut();
        let mut state = self.state.borrow_mut();
        queue.roundtrip(&mut state).map(|_| ()).map_err(|e| e.to_string())
    }

    /// Each output's logical rectangle, its physical size and refresh rate, ordered by position.
    pub fn outputs(&self) -> Vec<(Rect, wl_output::WlOutput, OutputInfo)> {
        let state = self.state.borrow();
        let mut list: Vec<_> = state.outputs.outputs()
            .filter_map(|o| {
                let info = state.outputs.info(&o)?;
                Some((logical_rect(&info)?, o, info))
            })
            .collect();
        list.sort_by_key(|(r, _, _)| (r.x, r.y));
        list
    }

    pub fn monitors(&self) -> Vec<Rect> {
        self.outputs().into_iter().map(|(r, _, _)| r).collect()
    }

    /// The first output's size in physical pixels.
    pub fn primary_size(&self) -> Option<(u32, u32)> {
        let (r, _, info) = self.outputs().into_iter().next()?;
        Some(physical_size(&info).unwrap_or((r.w, r.h)))
    }

    pub fn refresh_rates(&self) -> Vec<i64> {
        self.outputs().iter().filter_map(|(_, _, info)| refresh_hz(info)).collect()
    }

    /// A background layer surface on the output at `m`, configured and scaled: its id, the handles
    /// wgpu makes a Vulkan surface from, and its size in physical pixels.
    pub fn make_surface(&self, m: Rect) -> Result<(u32, wgpu::SurfaceTargetUnsafe, (u32, u32)), String> {
        let (_, output, info) = self.outputs().into_iter().find(|(r, _, _)| *r == m).ok_or("the output is gone")?;
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        {
            let mut state = self.state.borrow_mut();
            let state = &mut *state;
            let (Some(compositor), Some(shell)) = (&state.compositor, &state.layer_shell) else {
                return Err("not connected for drawing".into());
            };
            let qh = &self.qh;
            let surface = compositor.create_surface(qh);
            let fractional = state.fractional.as_ref().map(|f| f.get_fractional_scale(&surface, qh, SurfTag(id)));
            let viewport = state.viewporter.as_ref().map(|v| v.get_viewport(&surface, qh, NoEvents));
            let layer = shell.create_layer_surface(qh, surface.clone(), Layer::Background, Some(NAMESPACE), Some(&output));
            layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
            // -1: drawn under panels rather than beside them
            layer.set_exclusive_zone(-1);
            layer.set_keyboard_interactivity(KeyboardInteractivity::None);
            layer.set_size(0, 0);
            // clicks pass through to the desktop's own surface, if there is one under ours
            if let Ok(region) = Region::new(compositor) {
                surface.set_input_region(Some(region.wl_region()));
            }
            // opaque, so the compositor skips what's under it
            if let Ok(region) = Region::new(compositor) {
                region.add(0, 0, i32::MAX, i32::MAX);
                surface.set_opaque_region(Some(region.wl_region()));
            }
            layer.commit();
            state.surfs.push(Surf {
                id,
                monitor: m,
                layer,
                viewport,
                fractional,
                logical: None,
                scale120: scale_guess(&info),
                int_scale: info.scale_factor.max(1),
                made_at: None,
                frame_asked: None,
                frame_answered: None,
                covered: false,
                gone: false,
            });
        }
        // the first configure, then the preferred scale the compositor sends once it is placed
        let configured = |w: &Wayland| w.state.borrow().surfs.iter().find(|s| s.id == id).and_then(|s| s.logical).is_some();
        for _ in 0..3 {
            if configured(self) {
                break;
            }
            self.roundtrip().inspect_err(|_| self.destroy_surface(id))?;
        }
        self.roundtrip().inspect_err(|_| self.destroy_surface(id))?;
        let mut state = self.state.borrow_mut();
        let Some(s) = state.surfs.iter_mut().find(|s| s.id == id) else { return Err("the compositor closed the surface".into()) };
        let Some(size) = s.physical() else {
            drop(state);
            self.destroy_surface(id);
            return Err("the compositor did not configure the surface".into());
        };
        s.apply_scale();
        s.made_at = Some(size);
        let display = NonNull::new(self.conn.backend().display_ptr().cast()).ok_or("no wl_display")?;
        let surface = NonNull::new(s.layer.wl_surface().id().as_ptr().cast()).ok_or("no wl_surface")?;
        use raw_window_handle::{RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle};
        let target = wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: Some(RawDisplayHandle::Wayland(WaylandDisplayHandle::new(display))),
            raw_window_handle: RawWindowHandle::Wayland(WaylandWindowHandle::new(surface)),
        };
        log_info!("wallpaper surface {id} on the display at {},{} ({}x{} logical, {}x{} pixels, scale {:.3})", m.x, m.y,
                  s.logical.unwrap_or_default().0, s.logical.unwrap_or_default().1, size.0, size.1, s.scale120 as f64 / 120.0);
        Ok((id, target, size))
    }

    pub fn destroy_surface(&self, id: u32) {
        let mut state = self.state.borrow_mut();
        if let Some(i) = state.surfs.iter().position(|s| s.id == id) {
            let s = state.surfs.remove(i);
            if let Some(v) = &s.viewport {
                v.destroy();
            }
            if let Some(f) = &s.fractional {
                f.destroy();
            }
            // the LayerSurface destroys the layer surface and its wl_surface when dropped
            drop(s);
        }
        drop(state);
        self.flush();
    }

    /// For each `(surface, display, shown)`, whether the compositor still shows it. A shown surface
    /// is asked for a frame callback (with a commit of one damaged pixel, so even a still frame is
    /// repainted); one whose callback has not come back for `FRAME_SILENCE` counts as covered until
    /// it does (`Happening::Shown`). KWin answers for covered surfaces too, so there its windows
    /// (`KwinFeed`) are cut out of each display as well.
    pub fn uncovered(&self, screens: &[(u32, Rect, bool)]) -> Vec<bool> {
        let by_callbacks = self.uncovered_by_callbacks(screens);
        match self.kwin.as_ref().and_then(KwinFeed::windows) {
            Some(windows) => {
                let monitors: Vec<Rect> = screens.iter().map(|s| s.1).collect();
                super::visibility::uncovered(&monitors, &windows).into_iter().zip(by_callbacks).map(|(a, b)| a && b).collect()
            }
            None => by_callbacks,
        }
    }

    fn uncovered_by_callbacks(&self, screens: &[(u32, Rect, bool)]) -> Vec<bool> {
        let mut state = self.state.borrow_mut();
        let now = Instant::now();
        let shows = screens
            .iter()
            .map(|&(id, _, shown)| {
                let Some(s) = state.surfs.iter_mut().find(|s| s.id == id) else { return true };
                if !shown {
                    return true;
                }
                match s.frame_asked {
                    None if s.frame_answered.is_some_and(|t| now.duration_since(t) < FRAME_ASK_EVERY) => {}
                    None => {
                        let surface = s.layer.wl_surface();
                        surface.frame(&self.qh, FrameCallbackData(surface.clone()));
                        surface.damage_buffer(0, 0, 1, 1);
                        surface.commit();
                        s.frame_asked = Some(now);
                    }
                    Some(at) if now.duration_since(at) >= FRAME_SILENCE => s.covered = true,
                    Some(_) => {}
                }
                !s.covered
            })
            .collect();
        drop(state);
        self.flush();
        shows
    }
}

/// An output's rectangle in the compositor's logical space, from xdg-output where it is sent.
fn logical_rect(info: &OutputInfo) -> Option<Rect> {
    let (x, y) = info.logical_position.unwrap_or(info.location);
    let (w, h) = match info.logical_size {
        Some(s) => s,
        None => {
            let (pw, ph) = physical_size(info)?;
            let s = info.scale_factor.max(1) as u32;
            ((pw / s) as i32, (ph / s) as i32)
        }
    };
    (w > 0 && h > 0).then_some(Rect { x, y, w: w as u32, h: h as u32 })
}

/// The current mode's size, turned as the output is turned.
fn physical_size(info: &OutputInfo) -> Option<(u32, u32)> {
    let mode = info.modes.iter().find(|m| m.current)?;
    let (w, h) = (mode.dimensions.0.max(0) as u32, mode.dimensions.1.max(0) as u32);
    use wl_output::Transform as T;
    Some(if matches!(info.transform, T::_90 | T::_270 | T::Flipped90 | T::Flipped270) { (h, w) } else { (w, h) })
}

fn refresh_hz(info: &OutputInfo) -> Option<i64> {
    let mode = info.modes.iter().find(|m| m.current)?;
    let hz = (mode.refresh_rate as f64 / 1000.0).round() as i64;
    (hz > 1).then_some(hz)
}

/// The scale in 120ths from the output's physical and logical widths, until the compositor sends
/// its preferred fractional scale.
fn scale_guess(info: &OutputInfo) -> u32 {
    match (physical_size(info), info.logical_size) {
        (Some((pw, _)), Some((lw, _))) if lw > 0 => ((pw as u64 * 120 + lw as u64 / 2) / lw as u64) as u32,
        _ => info.scale_factor.max(1) as u32 * 120,
    }
}

// MARK: one-off questions (the Customize window, the command line)

/// An output as the one-off questions see it.
pub struct OutputSummary {
    pub logical: Rect,
    pub physical: Option<(u32, u32)>,
    pub hz: Option<i64>,
}

/// Each output, ordered by position, or none outside Wayland.
pub fn output_summary() -> Option<Vec<OutputSummary>> {
    let w = Wayland::connect(false).ok()?;
    Some(w.outputs().iter().map(|(r, _, info)| OutputSummary { logical: *r, physical: physical_size(info), hz: refresh_hz(info) })
        .collect())
}

// MARK: the protocol handlers

/// User data for protocol objects that send no events (the viewporter, the viewport and the
/// fractional scale manager).
struct NoEvents;

impl<I: Proxy> Dispatch2<I, State> for NoEvents {
    fn event(&self, _: &mut State, _: &I, _: I::Event, _: &Connection, _: &QueueHandle<State>) {}
}

/// A fractional scale object's surface.
struct SurfTag(u32);

impl Dispatch2<wp_fractional_scale_v1::WpFractionalScaleV1, State> for SurfTag {
    fn event(&self, state: &mut State, _: &wp_fractional_scale_v1::WpFractionalScaleV1, event: wp_fractional_scale_v1::Event,
             _: &Connection, _: &QueueHandle<State>) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            let State { surfs, happenings, .. } = state;
            if let Some(s) = surfs.iter_mut().find(|s| s.id == self.0) {
                if s.scale120 != scale {
                    s.scale120 = scale;
                    s.check_size(happenings);
                }
            }
        }
    }
}

impl CompositorHandler for State {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &wl_surface::WlSurface, factor: i32) {
        let mut happenings = std::mem::take(&mut self.happenings);
        if let Some(s) = self.surf_of(surface) {
            if s.int_scale != factor {
                s.int_scale = factor;
                if s.viewport.is_none() {
                    s.check_size(&mut happenings);
                }
            }
        }
        self.happenings.append(&mut happenings);
    }

    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &wl_surface::WlSurface, _: u32) {
        let mut shown = None;
        if let Some(s) = self.surf_of(surface) {
            s.frame_asked = None;
            s.frame_answered = Some(Instant::now());
            if std::mem::take(&mut s.covered) {
                shown = Some(s.id);
            }
        }
        if let Some(id) = shown {
            self.happenings.push(Happening::Shown(id));
        }
    }

    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}

    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for State {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        self.happenings.push(Happening::DisplaysChanged);
    }

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        self.happenings.push(Happening::DisplaysChanged);
    }

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        self.happenings.push(Happening::DisplaysChanged);
    }
}

impl LayerShellHandler for State {
    /// The compositor took the surface down, as when its output goes.
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        if let Some(s) = self.surfs.iter_mut().find(|s| &s.layer == layer) {
            log_warn!("the compositor closed wallpaper surface {}", s.id);
            s.gone = true;
            self.happenings.push(Happening::Gone(s.id));
        }
    }

    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface, configure: LayerSurfaceConfigure,
                 _: u32) {
        let State { surfs, happenings, .. } = self;
        let Some(s) = surfs.iter_mut().find(|s| &s.layer == layer) else { return };
        let (w, h) = configure.new_size;
        // zero: the client picks, and the output's logical size is what it covers
        let size = if w == 0 || h == 0 { (s.monitor.w, s.monitor.h) } else { (w, h) };
        if s.logical != Some(size) {
            s.logical = Some(size);
            s.check_size(happenings);
            s.apply_scale();
        }
    }
}

impl ProvidesRegistryState for State {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }

    registry_handlers![OutputState];
}

delegate_registry!(State);
delegate_dispatch2!(State);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractional_scales_round_to_whole_pixels() {
        // 2560x1440 at 125%: 2048x1152 logical
        assert_eq!(scaled(2048, 1152, 150), (2560, 1440));
        assert_eq!(scaled(1920, 1080, 120), (1920, 1080));
        // 1.75 on an odd size rounds half up, as the protocol asks
        assert_eq!(scaled(1097, 617, 210), (1920, 1080));
        assert_eq!(scaled(0, 0, 120), (1, 1));
    }
}
