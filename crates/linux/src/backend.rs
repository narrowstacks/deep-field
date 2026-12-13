//! Which way the wallpaper reaches the desktop, picked once at start: on KDE Plasma, frames for its
//! wallpaper plugin (`plasma`), so the desktop's icons and widgets stay over it; else a
//! wlr-layer-shell surface per output on a Wayland session whose compositor offers it (`wayland`);
//! else a desktop-type window per display over X11 (`x11`), which on Wayland means Xwayland
//! (GNOME). `DEEPFIELD_BACKEND=plasma`, `=wayland` or `=x11` overrides the choice.
//!
//! `Screens` and the loop see only this: the displays, a surface (or offscreen frame) per display
//! and what happens to them.

use super::plasma::Plasma;
use super::rect::Rect;
use super::wayland::Wayland;
use super::x11::Display;

/// Something that happened to the displays or the wallpaper's surfaces, for `Screens`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Happening {
    /// A display came, went or changed: the screens are made again once it settles.
    DisplaysChanged,
    /// The surface is gone, or no longer the size it was made at: it is made again.
    Gone(u32),
    /// Its contents were lost: a paused screen draws once more.
    Exposed(u32),
    /// A surface that counted as covered shows again.
    Shown(u32),
}

// one per process, so the variants' sizes don't matter
#[allow(clippy::large_enum_variant)]
pub enum Backend {
    X11(Display),
    Wayland(Wayland),
    Plasma(Plasma),
}

/// A display's surface, as `make_surface` makes it.
pub struct Made {
    pub id: u32,
    /// The handles wgpu makes a GPU surface from; none for an offscreen frame (`plasma`).
    pub target: Option<wgpu::SurfaceTargetUnsafe>,
    /// The size to draw at, in pixels.
    pub size: (u32, u32),
}

/// What `DEEPFIELD_BACKEND` asks for, if anything.
fn asked() -> Option<String> {
    std::env::var("DEEPFIELD_BACKEND").ok().map(|v| v.to_ascii_lowercase()).filter(|v| !v.is_empty())
}

/// Whether this is a Wayland session the one-off questions should ask the compositor about.
fn wayland_session() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some() && asked().as_deref() != Some("x11")
}

impl Backend {
    /// `wake` wakes the loop when something it follows on its own thread changes (KWin's windows).
    pub fn connect(wake: &super::Waker) -> Result<Backend, String> {
        match asked().as_deref() {
            Some("x11") => return Display::connect().map(Backend::X11),
            Some("plasma") => return Plasma::connect(wake).map(Backend::Plasma),
            Some("wayland") => {
                return Wayland::connect(true)
                    .map(|w| Backend::Wayland(w.following_kwin(wake)))
                    .map_err(|e| deepfield_core::tr!("host-linux-no-layer-shell", error = &e));
            }
            Some(other) => log_warn!("DEEPFIELD_BACKEND={other} is not plasma, wayland or x11; picking from the session"),
            None => {}
        }
        if super::plasma::session() {
            match Plasma::connect(wake) {
                Ok(p) => return Ok(Backend::Plasma(p)),
                Err(e) => log_warn!("can't draw through the Plasma wallpaper plugin ({e}); trying layer-shell"),
            }
        }
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            match Wayland::connect(true) {
                Ok(w) => return Ok(Backend::Wayland(w.following_kwin(wake))),
                Err(e) => log_info!("can't draw through Wayland ({e}); trying Xwayland"),
            }
        }
        Display::connect().map(Backend::X11)
    }

    /// Whether the surfaces are X11 windows (their ids are window ids worth logging).
    pub fn is_x11(&self) -> bool {
        matches!(self, Backend::X11(_))
    }

    /// Whether frames go to a surface on screen, rather than offscreen to the plugin.
    pub fn is_presenting(&self) -> bool {
        !matches!(self, Backend::Plasma(_))
    }

    /// The connection to wait on, or -1 (which `poll` skips) where the loop is woken instead.
    pub fn fd(&self) -> i32 {
        match self {
            Backend::X11(d) => d.fd(),
            Backend::Wayland(w) => w.fd(),
            Backend::Plasma(_) => -1,
        }
    }

    pub fn flush(&self) {
        match self {
            Backend::X11(d) => d.flush(),
            Backend::Wayland(w) => w.flush(),
            Backend::Plasma(_) => {}
        }
    }

    /// Show on Desktop turned on or off. With the plugin, selects it on the desktops or each one's
    /// own again; the others need nothing beyond making or taking down the surfaces.
    pub fn set_on_desktop(&self, on: bool) {
        if let Backend::Plasma(p) = self {
            p.set_on_desktop(on);
        }
    }

    /// A frame drawn offscreen for screen `id`, for the plugin.
    pub fn publish(&self, id: u32, w: u32, h: u32, rgba: &[u8]) {
        if let Backend::Plasma(p) = self {
            p.publish(id, w, h, rgba);
        }
    }

    /// What happened since the last call, without waiting. An error when the connection to the
    /// compositor is lost.
    pub fn poll_events(&self) -> Result<Vec<Happening>, String> {
        match self {
            Backend::X11(d) => {
                use x11rb::protocol::Event;
                let mut out = Vec::new();
                while let Some(event) = d.poll_event() {
                    out.push(match event {
                        Event::RandrScreenChangeNotify(_) | Event::RandrNotify(_) => Happening::DisplaysChanged,
                        Event::ConfigureNotify(e) if e.window == d.root => Happening::DisplaysChanged,
                        Event::DestroyNotify(e) => Happening::Gone(e.window),
                        Event::Expose(e) if e.count == 0 => Happening::Exposed(e.window),
                        _ => continue,
                    });
                }
                Ok(out)
            }
            Backend::Wayland(w) => w.poll_events(),
            Backend::Plasma(p) => Ok(p.poll_events()),
        }
    }

    /// Each display's rectangle, the primary first on X11 (Wayland has no primary display, so
    /// there they are in order of position).
    pub fn monitors(&self) -> Vec<Rect> {
        match self {
            Backend::X11(d) => d.monitors(),
            Backend::Wayland(w) => w.monitors(),
            Backend::Plasma(p) => p.monitors(),
        }
    }

    /// The primary (on Wayland, the first) display's size in pixels.
    pub fn primary_size(&self) -> Option<(u32, u32)> {
        match self {
            Backend::X11(d) => d.monitors().first().map(|m| (m.w, m.h)),
            Backend::Wayland(w) => w.primary_size(),
            Backend::Plasma(p) => p.primary_size(),
        }
    }

    pub fn refresh_rates(&self) -> Vec<i64> {
        match self {
            Backend::X11(d) => d.refresh_rates(),
            Backend::Wayland(w) => w.refresh_rates(),
            Backend::Plasma(_) => super::wayland::output_summary()
                .map(|o| o.into_iter().filter_map(|o| o.hz).collect())
                .unwrap_or_else(super::x11::display_rates),
        }
    }

    /// A surface covering the display at `m`, behind every window, or with the plugin an
    /// offscreen frame for it.
    pub fn make_surface(&self, m: Rect) -> Result<Made, String> {
        match self {
            Backend::X11(d) => {
                let win = d.make_wallpaper_window(m)?;
                match d.surface_target(win) {
                    Some(target) => Ok(Made { id: win, target: Some(target), size: (m.w, m.h) }),
                    None => {
                        d.destroy_window(win);
                        Err("no handle for the window".into())
                    }
                }
            }
            Backend::Wayland(w) => w.make_surface(m).map(|(id, target, size)| Made { id, target: Some(target), size }),
            Backend::Plasma(p) => p.make_surface(m).map(|(id, size)| Made { id, target: None, size }),
        }
    }

    pub fn destroy_surface(&self, id: u32) {
        match self {
            Backend::X11(d) => d.destroy_window(id),
            Backend::Wayland(w) => w.destroy_surface(id),
            Backend::Plasma(p) => p.destroy_surface(id),
        }
    }

    /// Keeps the surfaces under the other desktop windows (the icons'), on X11. True when it had
    /// to ask the window manager. The compositor stacks layer surfaces itself.
    pub fn keep_below(&self, ours: &[u32]) -> bool {
        match self {
            Backend::X11(d) => d.keep_below(ours),
            Backend::Wayland(_) | Backend::Plasma(_) => false,
        }
    }

    /// Where a surface is now, for whether it still sits on its display. On Wayland the compositor
    /// keeps a layer surface on its output, and a plugin's frame is its display's, so either is
    /// where it was made (`made_on`).
    pub fn surface_rect(&self, id: u32, made_on: Rect) -> Option<Rect> {
        match self {
            Backend::X11(d) => d.window_rect(id),
            Backend::Wayland(_) | Backend::Plasma(_) => Some(made_on),
        }
    }

    /// For each screen `(surface, display, shown once)`, whether any of it shows: the windows over
    /// it on X11, the compositor's frame callbacks and, on KWin, its windows on Wayland, and with the
    /// plugin whether it still asks for frames and KWin's windows.
    pub fn uncovered(&self, screens: &[(u32, Rect, bool)]) -> Vec<bool> {
        match self {
            Backend::X11(d) => {
                let ours: Vec<u32> = screens.iter().map(|s| s.0).collect();
                let monitors: Vec<Rect> = screens.iter().map(|s| s.1).collect();
                super::visibility::uncovered(&monitors, &d.covering_windows(&ours))
            }
            Backend::Wayland(w) => w.uncovered(screens),
            Backend::Plasma(p) => p.uncovered(screens),
        }
    }
}

// MARK: one-off questions from other processes (the Customize window, the command line)

/// Each display's refresh rate, for the frame rates the Customize window offers.
pub fn display_rates() -> Vec<i64> {
    if wayland_session() {
        if let Some(outputs) = super::wayland::output_summary() {
            return outputs.into_iter().filter_map(|o| o.hz).collect();
        }
    }
    super::x11::display_rates()
}

/// Each display's width over its height, for whether a sky event would show on any of them.
pub fn monitor_aspects() -> Vec<f64> {
    if wayland_session() {
        if let Some(outputs) = super::wayland::output_summary() {
            return outputs.into_iter().map(|o| o.logical.w as f64 / o.logical.h.max(1) as f64).collect();
        }
    }
    super::x11::monitor_aspects()
}

/// The first display's size in pixels.
pub fn primary_size() -> Option<(u32, u32)> {
    if wayland_session() {
        if let Some(outputs) = super::wayland::output_summary() {
            return outputs.first().map(|o| o.physical.unwrap_or((o.logical.w, o.logical.h)));
        }
    }
    super::x11::primary_size()
}
