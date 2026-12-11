//! The X11 side of the wallpaper: the displays (RandR), a window per display that the window
//! manager keeps behind everything else, and the window list the occlusion check reads.
//!
//! A window of type `_NET_WM_WINDOW_TYPE_DESKTOP` is what file managers draw desktop icons in;
//! every EWMH window manager (Mutter, KWin, Xfwm, Openbox and the rest) keeps such windows below
//! all others, on every workspace, out of the task bar and the Alt+Tab list. Ours goes at the
//! bottom of that layer, under the icons' own window (GNOME's Desktop Icons extension, Nautilus,
//! Nemo, xfdesktop, pcmanfm), whose background is see-through where there are no icons.

use std::num::NonZeroU32;
use std::os::fd::AsRawFd;
use std::ptr::NonNull;

use x11rb::connection::Connection;
use x11rb::properties::{WmHints, WmSizeHints, WmSizeHintsSpecification};
use x11rb::protocol::randr::{self, ConnectionExt as _};
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::xcb_ffi::XCBConnection;

x11rb::atom_manager! {
    pub Atoms: AtomsCookie {
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DESKTOP,
        _NET_WM_WINDOW_TYPE_DOCK,
        _NET_WM_WINDOW_TYPE_NORMAL,
        _NET_WM_WINDOW_TYPE_DIALOG,
        _NET_WM_WINDOW_TYPE_UTILITY,
        _NET_WM_STATE,
        _NET_WM_STATE_STICKY,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_STATE_SKIP_PAGER,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_DESKTOP,
        _NET_CURRENT_DESKTOP,
        _NET_CLIENT_LIST,
        _NET_CLIENT_LIST_STACKING,
        _NET_ACTIVE_WINDOW,
        _NET_WM_USER_TIME,
        _NET_WM_USER_TIME_WINDOW,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_BYPASS_COMPOSITOR,
        _NET_WM_OPAQUE_REGION,
        _GTK_FRAME_EXTENTS,
        UTF8_STRING,
    }
}

/// A display's rectangle in root window pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    fn right(&self) -> i32 {
        self.x + self.w as i32
    }

    fn bottom(&self) -> i32 {
        self.y + self.h as i32
    }

    /// What's left of `self` with `cut` taken out: up to four rectangles.
    pub fn minus(&self, cut: &Rect) -> Vec<Rect> {
        let (l, t) = (cut.x.max(self.x), cut.y.max(self.y));
        let (r, b) = (cut.right().min(self.right()), cut.bottom().min(self.bottom()));
        if l >= r || t >= b {
            return vec![*self];
        }
        let mut out = Vec::new();
        let mut push = |x: i32, y: i32, right: i32, bottom: i32| {
            if right > x && bottom > y {
                out.push(Rect { x, y, w: (right - x) as u32, h: (bottom - y) as u32 });
            }
        };
        // the bands above and below the cut, full width, then left and right of it between them
        push(self.x, self.y, self.right(), t);
        push(self.x, b, self.right(), self.bottom());
        push(self.x, t, l, b);
        push(r, t, self.right(), b);
        out
    }
}

/// The connection to the X server, with the atoms the wallpaper uses.
pub struct Display {
    pub conn: XCBConnection,
    pub screen: usize,
    pub root: Window,
    pub atoms: Atoms,
    black: u32,
    randr: bool,
}

impl Display {
    /// Connects to `$DISPLAY`. An error in a session without an X server (Wayland with no
    /// Xwayland, or none at all).
    pub fn connect() -> Result<Display, String> {
        let (conn, screen) = XCBConnection::connect(None).map_err(|e| {
            let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
            if wayland {
                format!("couldn't reach an X server ({e}); this session is Wayland, and the wallpaper needs X11 for now")
            } else {
                format!("couldn't reach the X server: {e}")
            }
        })?;
        let (root, black) = {
            let s = &conn.setup().roots[screen];
            (s.root, s.black_pixel)
        };
        let atoms = Atoms::new(&conn).map_err(err)?.reply().map_err(err)?;
        // RandR 1.5 for the monitor list; without it the whole screen is one display
        let randr = conn.randr_query_version(1, 5).ok().and_then(|c| c.reply().ok())
            .is_some_and(|v| v.major_version > 1 || v.minor_version >= 5);
        if randr {
            let mask = randr::NotifyMask::SCREEN_CHANGE | randr::NotifyMask::CRTC_CHANGE | randr::NotifyMask::OUTPUT_CHANGE;
            let _ = conn.randr_select_input(root, mask);
        } else {
            log_warn!("the X server has no RandR 1.5; drawing one wallpaper across the whole screen");
        }
        // the root's size changing, and the window list changing (for the stacking check)
        let _ = conn.change_window_attributes(
            root,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY | EventMask::PROPERTY_CHANGE),
        );
        conn.flush().map_err(err)?;
        if std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t == "wayland") {
            log_warn!("this is a Wayland session: the wallpaper runs through Xwayland, where the compositor may not keep it \
                       behind other windows");
        }
        Ok(Display { conn, screen, root, atoms, black, randr })
    }

    pub fn fd(&self) -> i32 {
        self.conn.as_raw_fd()
    }

    /// Each display's rectangle, the primary first. Never empty while the X server has a screen.
    pub fn monitors(&self) -> Vec<Rect> {
        if self.randr {
            if let Some(reply) = self.conn.randr_get_monitors(self.root, true).ok().and_then(|c| c.reply().ok()) {
                let mut list: Vec<(bool, Rect)> = reply
                    .monitors
                    .iter()
                    .filter(|m| m.width > 0 && m.height > 0)
                    .map(|m| (m.primary, Rect { x: m.x as i32, y: m.y as i32, w: m.width as u32, h: m.height as u32 }))
                    .collect();
                list.sort_by_key(|(primary, _)| !primary);
                if !list.is_empty() {
                    return list.into_iter().map(|(_, r)| r).collect();
                }
            }
        }
        let s = &self.conn.setup().roots[self.screen];
        vec![Rect { x: 0, y: 0, w: s.width_in_pixels as u32, h: s.height_in_pixels as u32 }]
    }

    /// Each active display's refresh rate in Hz, from its mode's timings.
    pub fn refresh_rates(&self) -> Vec<i64> {
        let Some(res) = self.conn.randr_get_screen_resources_current(self.root).ok().and_then(|c| c.reply().ok()) else {
            return Vec::new();
        };
        res.crtcs
            .iter()
            .filter_map(|&crtc| self.conn.randr_get_crtc_info(crtc, res.config_timestamp).ok()?.reply().ok())
            .filter(|info| info.mode != 0)
            .filter_map(|info| {
                let mode = res.modes.iter().find(|m| m.id == info.mode)?;
                let dots = mode.htotal as f64 * mode.vtotal as f64;
                (dots > 0.0).then(|| (mode.dot_clock as f64 / dots).round() as i64)
            })
            .filter(|&hz| hz > 1)
            .collect()
    }

    /// A window covering `m`, of the desktop type, on every workspace, below everything, never
    /// focused. Mapped at once; the caller makes its surface.
    pub fn make_wallpaper_window(&self, m: Rect) -> Result<Window, String> {
        let c = &self.conn;
        let a = &self.atoms;
        let win = c.generate_id().map_err(err)?;
        c.create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            win,
            self.root,
            m.x as i16,
            m.y as i16,
            m.w as u16,
            m.h as u16,
            0,
            WindowClass::INPUT_OUTPUT,
            x11rb::COPY_FROM_PARENT,
            &CreateWindowAux::new()
                .background_pixel(self.black)
                .event_mask(EventMask::STRUCTURE_NOTIFY | EventMask::EXPOSURE),
        )
        .map_err(err)?;
        let set32 = |prop: Atom, ty: AtomEnum, values: &[u32]| {
            c.change_property32(PropMode::REPLACE, win, prop, ty, values).map(|_| ())
        };
        set32(a._NET_WM_WINDOW_TYPE, AtomEnum::ATOM, &[a._NET_WM_WINDOW_TYPE_DESKTOP]).map_err(err)?;
        // Not _NET_WM_STATE_BELOW: Mutter puts a window with it in its "bottom" layer, which is
        // above the desktop layer the icons' window is in, so no restack could get it under them.
        set32(a._NET_WM_STATE, AtomEnum::ATOM,
              &[a._NET_WM_STATE_STICKY, a._NET_WM_STATE_SKIP_TASKBAR, a._NET_WM_STATE_SKIP_PAGER])
            .map_err(err)?;
        // every workspace
        set32(a._NET_WM_DESKTOP, AtomEnum::CARDINAL, &[0xFFFF_FFFF]).map_err(err)?;
        set32(a._NET_WM_PID, AtomEnum::CARDINAL, &[std::process::id()]).map_err(err)?;
        // opaque everywhere, so a compositor can skip what's under it
        set32(a._NET_WM_OPAQUE_REGION, AtomEnum::CARDINAL, &[0, 0, m.w, m.h]).map_err(err)?;
        c.change_property8(PropMode::REPLACE, win, a._NET_WM_NAME, a.UTF8_STRING, b"Deep Field").map_err(err)?;
        c.change_property8(PropMode::REPLACE, win, AtomEnum::WM_NAME, AtomEnum::STRING, b"Deep Field").map_err(err)?;
        c.change_property8(PropMode::REPLACE, win, AtomEnum::WM_CLASS, AtomEnum::STRING,
                           b"deepfield-wallpaper\0DeepField\0").map_err(err)?;
        // never takes the keyboard focus from the desktop or anything else
        let mut hints = WmHints::new();
        hints.input = Some(false);
        hints.set(c, win).map_err(err)?;
        // where it goes, which a window manager would otherwise pick itself
        let mut size = WmSizeHints::new();
        size.position = Some((WmSizeHintsSpecification::UserSpecified, m.x, m.y));
        size.size = Some((WmSizeHintsSpecification::UserSpecified, m.w as i32, m.h as i32));
        size.set_normal_hints(c, win).map_err(err)?;
        // Clicks pass through to whatever is below: the icons' window, which also has the desktop's
        // right-click menu and drag and drop, if the window manager keeps ours above it (Mutter
        // does). An empty input region; the window still draws everywhere.
        if let Err(e) = c.shape_rectangles(shape::SO::SET, shape::SK::INPUT, ClipOrdering::UNSORTED, win, 0, 0, &[]) {
            log_warn!("the wallpaper window takes clicks (no Shape extension: {e})");
        }
        c.map_window(win).map_err(err)?;
        // the bottom of the desktop layer, under the icons' window
        c.configure_window(win, &ConfigureWindowAux::new().stack_mode(StackMode::BELOW)).map_err(err)?;
        c.flush().map_err(err)?;
        Ok(win)
    }

    pub fn destroy_window(&self, win: Window) {
        let _ = self.conn.destroy_window(win);
        let _ = self.conn.flush();
    }

    /// The handles wgpu makes a Vulkan surface from.
    pub fn surface_target(&self, win: Window) -> Option<wgpu::SurfaceTargetUnsafe> {
        use raw_window_handle::{RawDisplayHandle, RawWindowHandle, XcbDisplayHandle, XcbWindowHandle};
        let conn = NonNull::new(self.conn.get_raw_xcb_connection())?;
        Some(wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: Some(RawDisplayHandle::Xcb(XcbDisplayHandle::new(Some(conn), self.screen as i32))),
            raw_window_handle: RawWindowHandle::Xcb(XcbWindowHandle::new(NonZeroU32::new(win)?)),
        })
    }

    /// Where a window is now, in root pixels.
    pub fn window_rect(&self, win: Window) -> Option<Rect> {
        let geo = self.conn.get_geometry(win).ok()?.reply().ok()?;
        let at = self.conn.translate_coordinates(win, self.root, 0, 0).ok()?.reply().ok()?;
        Some(Rect { x: at.dst_x as i32, y: at.dst_y as i32, w: geo.width as u32, h: geo.height as u32 })
    }

    pub fn poll_event(&self) -> Option<Event> {
        self.conn.poll_for_event().ok().flatten()
    }

    pub fn flush(&self) {
        let _ = self.conn.flush();
    }

    fn atoms_of(&self, win: Window, prop: Atom) -> Vec<Atom> {
        self.cardinals(win, prop, AtomEnum::ATOM.into())
    }

    fn cardinals(&self, win: Window, prop: Atom, ty: Atom) -> Vec<u32> {
        self.conn
            .get_property(false, win, prop, ty, 0, 4096)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().map(|v| v.collect()))
            .unwrap_or_default()
    }

    /// The window manager's windows, bottom to top.
    fn stacking(&self) -> Vec<Window> {
        self.cardinals(self.root, self.atoms._NET_CLIENT_LIST_STACKING, AtomEnum::WINDOW.into())
    }

    /// Puts `ours` back under the other desktop windows (the icons') when one of those is below
    /// them, as when the icons' window was made first or its program restarts. True when it had
    /// to ask.
    ///
    /// Mutter ignores a stacking request from a window whose last user interaction
    /// (`_NET_WM_USER_TIME`) is older than the focused window's, so a window nobody clicks (ours)
    /// could never move. Ours is given the focused window's time first, which makes the request
    /// as recent as the focused one.
    pub fn keep_below(&self, ours: &[Window]) -> bool {
        let a = &self.atoms;
        let stack = self.stacking();
        let lowest_ours = stack.iter().position(|w| ours.contains(w));
        let lowest_other = stack.iter().position(|&w| {
            !ours.contains(&w) && self.atoms_of(w, a._NET_WM_WINDOW_TYPE).contains(&a._NET_WM_WINDOW_TYPE_DESKTOP)
        });
        let (Some(o), Some(d)) = (lowest_ours, lowest_other) else { return false };
        if d > o {
            return false;
        }
        let sibling = stack[d];
        let time = self.focused_user_time();
        for &w in ours {
            let _ = self.conn.change_property32(PropMode::REPLACE, w, a._NET_WM_USER_TIME, AtomEnum::CARDINAL, &[time]);
            let _ = self.conn.configure_window(w, &ConfigureWindowAux::new().sibling(sibling).stack_mode(StackMode::BELOW));
        }
        self.flush();
        true
    }

    /// The focused window's last user interaction (`_NET_WM_USER_TIME`, on the window or the
    /// separate window `_NET_WM_USER_TIME_WINDOW` names), 0 when there's none.
    fn focused_user_time(&self) -> u32 {
        let a = &self.atoms;
        let Some(&active) = self.cardinals(self.root, a._NET_ACTIVE_WINDOW, AtomEnum::WINDOW.into()).first() else { return 0 };
        let holder = self.cardinals(active, a._NET_WM_USER_TIME_WINDOW, AtomEnum::WINDOW.into()).first().copied().unwrap_or(active);
        self.cardinals(holder, a._NET_WM_USER_TIME, AtomEnum::CARDINAL.into()).first().copied().unwrap_or(0)
    }

    /// The rectangles of the windows that hide the desktop on the current workspace: shown
    /// (mapped, not minimized), not ours, not the desktop's own or a panel. Their client areas, in
    /// root pixels, without the see-through shadow margins GTK draws around its own.
    pub fn covering_windows(&self, ours: &[Window]) -> Vec<Rect> {
        let a = &self.atoms;
        let current = self.cardinals(self.root, a._NET_CURRENT_DESKTOP, AtomEnum::CARDINAL.into()).first().copied();
        let mut out = Vec::new();
        for w in self.stacking() {
            if ours.contains(&w) {
                continue;
            }
            let types = self.atoms_of(w, a._NET_WM_WINDOW_TYPE);
            let ordinary = types.is_empty()
                || types.iter().any(|t| [a._NET_WM_WINDOW_TYPE_NORMAL, a._NET_WM_WINDOW_TYPE_DIALOG,
                                         a._NET_WM_WINDOW_TYPE_UTILITY].contains(t));
            if !ordinary || self.atoms_of(w, a._NET_WM_STATE).contains(&a._NET_WM_STATE_HIDDEN) {
                continue;
            }
            let desktop = self.cardinals(w, a._NET_WM_DESKTOP, AtomEnum::CARDINAL.into()).first().copied();
            if let (Some(d), Some(cur)) = (desktop, current) {
                if d != cur && d != 0xFFFF_FFFF {
                    continue;
                }
            }
            let viewable = self.conn.get_window_attributes(w).ok().and_then(|c| c.reply().ok())
                .is_some_and(|attr| attr.map_state == MapState::VIEWABLE);
            if !viewable {
                continue;
            }
            let Some(mut r) = self.window_rect(w) else { continue };
            // left, right, top, bottom
            if let [l, rr, t, b] = self.cardinals(w, a._GTK_FRAME_EXTENTS, AtomEnum::CARDINAL.into())[..] {
                r = Rect { x: r.x + l as i32, y: r.y + t as i32, w: r.w.saturating_sub(l + rr), h: r.h.saturating_sub(t + b) };
            }
            out.push(r);
        }
        out
    }

    /// The top-level window titled one of `titles` (`_NET_WM_NAME`), from the window manager's list.
    pub fn find_titled(&self, titles: &[&str]) -> Option<Window> {
        self.cardinals(self.root, self.atoms._NET_CLIENT_LIST, AtomEnum::WINDOW.into()).into_iter().find(|&w| {
            let name = self.conn.get_property(false, w, self.atoms._NET_WM_NAME, self.atoms.UTF8_STRING, 0, 256)
                .ok()
                .and_then(|c| c.reply().ok())
                .map(|r| String::from_utf8_lossy(&r.value).into_owned());
            name.is_some_and(|n| titles.contains(&n.as_str()))
        })
    }

    /// Asks the window manager to show `win` and give it the focus (as a pager does).
    pub fn activate(&self, win: Window) {
        let event = ClientMessageEvent::new(32, win, self.atoms._NET_ACTIVE_WINDOW, [2, 0, 0, 0, 0]);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        let _ = self.conn.send_event(false, self.root, mask, event);
        self.flush();
    }

    /// Whether `win` is minimized.
    pub fn is_hidden(&self, win: Window) -> bool {
        self.atoms_of(win, self.atoms._NET_WM_STATE).contains(&self.atoms._NET_WM_STATE_HIDDEN)
    }
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

// MARK: one-off questions from other processes (the Customize window, the command line)

/// Each display's refresh rate, for the frame rates the Customize window offers.
pub fn display_rates() -> Vec<i64> {
    Display::connect().map(|d| d.refresh_rates()).unwrap_or_default()
}

/// Each display's width over its height, for whether a sky event would show on any of them.
pub fn monitor_aspects() -> Vec<f64> {
    Display::connect()
        .map(|d| d.monitors().iter().map(|m| m.w as f64 / m.h.max(1) as f64).collect())
        .unwrap_or_default()
}

/// The primary display's size in pixels.
pub fn primary_size() -> Option<(u32, u32)> {
    let d = Display::connect().ok()?;
    d.monitors().first().map(|m| (m.w, m.h))
}

/// Brings forward the window titled one of `titles`, as when the Customize window is opened again.
/// False when there's no such window.
pub fn activate_titled(titles: &[&str]) -> bool {
    let Ok(d) = Display::connect() else { return false };
    match d.find_titled(titles) {
        Some(w) => {
            d.activate(w);
            true
        }
        None => false,
    }
}

/// Whether the window titled one of `titles` is minimized.
pub fn titled_hidden(titles: &[&str]) -> bool {
    let Ok(d) = Display::connect() else { return false };
    d.find_titled(titles).is_some_and(|w| d.is_hidden(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: i32, y: i32, w: u32, h: u32) -> Rect {
        Rect { x, y, w, h }
    }

    fn area(rs: &[Rect]) -> u64 {
        rs.iter().map(|r| r.w as u64 * r.h as u64).sum()
    }

    #[test]
    fn taking_a_rectangle_out_leaves_the_rest_without_overlap() {
        let screen = r(0, 0, 100, 100);
        assert_eq!(screen.minus(&r(200, 0, 10, 10)), vec![screen]);
        assert!(screen.minus(&r(-10, -10, 200, 200)).is_empty());
        let left = screen.minus(&r(25, 25, 50, 50));
        assert_eq!(area(&left), 100 * 100 - 50 * 50);
        // a window half off the screen takes only its part
        assert_eq!(area(&screen.minus(&r(50, -20, 100, 200))), 50 * 100);
    }
}
