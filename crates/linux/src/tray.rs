//! The tray icon and its menu, as a StatusNotifierItem on the session bus (`ksni`): KDE, Xfce, most
//! panels, and GNOME with its AppIndicator extension (Ubuntu's default) show it. The menu is
//! `deepfield_desktop::tray_menu::tree`, as on Windows, translated to ksni's. ksni serves it from
//! a thread of its own; a click sends its `TrayAction` to the loop and wakes it.
//!
//! The menu is described whole each time it changes, from `Model`, which the loop keeps current;
//! the panel asks again only when told it changed.

use std::cell::RefCell;
use std::sync::mpsc::{channel, Receiver, Sender};

use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{CheckmarkItem, MenuItem, StandardItem, SubMenu};

use deepfield_desktop::tray_menu::{self as model, Features, MenuState, Node, Problem, Problems, TrayAction, Updates};

use crate::config::WallpaperConfig;
use crate::presets::PresetStore;
use crate::schedule::WallpaperSchedule;

use super::Waker;

/// What the menu and icon show.
#[derive(Clone, PartialEq)]
struct Model {
    menu: MenuState,
    tooltip: String,
}

/// The Linux tray's items: its own update check, and no Copy Diagnostics yet.
const FEATURES: Features = Features { copy_diagnostics: false, updates: Updates::Checker };

struct LinuxTray {
    model: Model,
    actions: Sender<TrayAction>,
    wake: Waker,
    icons: Vec<ksni::Icon>,
}

impl LinuxTray {
    fn send(&self, a: TrayAction) {
        if self.actions.send(a).is_ok() {
            self.wake.wake();
        }
    }
}

/// `tray_menu`'s tree as ksni's menu.
fn native(nodes: Vec<Node>) -> Vec<MenuItem<LinuxTray>> {
    nodes
        .into_iter()
        .map(|n| match n {
            Node::Separator => MenuItem::Separator,
            Node::Submenu { title, children } => SubMenu { label: title.into(), submenu: native(children), ..Default::default() }.into(),
            Node::Entry(e) => {
                let activate: Box<dyn Fn(&mut LinuxTray) + Send> = match e.action {
                    Some(a) => Box::new(move |t: &mut LinuxTray| t.send(a.clone())),
                    None => Box::new(|_: &mut LinuxTray| {}),
                };
                match e.checked {
                    Some(checked) => CheckmarkItem { label: e.title, enabled: e.enabled, checked, activate, ..Default::default() }.into(),
                    None => StandardItem { label: e.title, enabled: e.enabled, activate, ..Default::default() }.into(),
                }
            }
        })
        .collect()
}

impl ksni::Tray for LinuxTray {
    const MENU_ON_ACTIVATE: bool = true;

    fn id(&self) -> String {
        "deepfield".into()
    }

    fn title(&self) -> String {
        "Deep Field".into()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.icons.clone()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip { title: self.model.tooltip.clone(), ..Default::default() }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        native(model::tree(&self.model.menu, FEATURES))
    }

    fn watcher_offline(&self, reason: ksni::OfflineReason) -> bool {
        log_warn!("the panel's tray host went away ({reason:?}); the icon comes back when it does");
        true
    }
}

/// The app icon at the sizes a panel picks from, as ARGB, from the PNGs inside the Windows icon.
fn icons() -> Vec<ksni::Icon> {
    const ICO: &[u8] = include_bytes!("../../windows/assets/DeepField.ico");
    let count = u16::from_le_bytes([ICO[4], ICO[5]]) as usize;
    (0..count)
        .filter_map(|i| {
            let entry = ICO.get(6 + 16 * i..22 + 16 * i)?;
            let size = u32::from_le_bytes(entry[8..12].try_into().ok()?) as usize;
            let at = u32::from_le_bytes(entry[12..16].try_into().ok()?) as usize;
            let (w, h) = (entry[0] as i32, entry[1] as i32);
            // the panel's sizes; the 256 px one (stored as 0) is more than any panel draws
            if !(16..=128).contains(&w) {
                return None;
            }
            let mut decoder = png::Decoder::new(std::io::Cursor::new(ICO.get(at..at + size)?));
            decoder.set_transformations(png::Transformations::EXPAND);
            let mut reader = decoder.read_info().ok()?;
            let mut buf = vec![0; reader.output_buffer_size()?];
            let frame = reader.next_frame(&mut buf).ok()?;
            if frame.color_type != png::ColorType::Rgba || frame.width as i32 != w || frame.height as i32 != h {
                return None;
            }
            let data = buf[..frame.buffer_size()].as_chunks::<4>().0.iter().flat_map(|p| [p[3], p[0], p[1], p[2]]).collect();
            Some(ksni::Icon { width: w, height: h, data })
        })
        .collect()
}

/// The loop's side of the tray.
pub struct Tray {
    handle: Option<Handle<LinuxTray>>,
    actions: Receiver<TrayAction>,
    model: RefCell<Model>,
    problems: RefCell<Problems>,
}

impl Tray {
    /// Puts the icon up. With no tray host on the session bus (GNOME without its AppIndicator
    /// extension) there is no icon, and the wallpaper runs without one: `deepfield` and the
    /// Customize window still reach it.
    pub fn start(c: &WallpaperConfig, wake: Waker) -> Tray {
        let (tx, rx) = channel();
        let mut menu = MenuState::new(c, crate::log::verbose(), super::visibility::ignore_occlusion());
        menu.auto_update = super::update::Updates::automatic();
        menu.update = super::update::Updates::remembered();
        let model = Model { menu, tooltip: "Deep Field".into() };
        let tray = LinuxTray { model: model.clone(), actions: tx, wake, icons: icons() };
        let handle = match tray.assume_sni_available(true).spawn() {
            Ok(h) => Some(h),
            Err(e) => {
                log_warn!("no tray icon: {e}. On GNOME, the AppIndicator extension shows it \
                           (gnome-shell-extension-appindicator).");
                None
            }
        };
        Tray { handle, actions: rx, model: RefCell::new(model), problems: RefCell::new(Problems::default()) }
    }

    pub fn poll(&self) -> Option<TrayAction> {
        self.actions.try_recv().ok()
    }

    /// Changes the model, and the menu if that changed it.
    fn change(&self, f: impl FnOnce(&mut Model)) {
        let mut m = self.model.borrow_mut();
        let before = m.clone();
        f(&mut m);
        if *m == before {
            return;
        }
        if let Some(h) = &self.handle {
            let now = m.clone();
            h.update(move |t| t.model = now);
        }
    }

    pub fn update(&self, c: &WallpaperConfig, paused: bool) {
        self.change(|m| {
            m.menu.apply(&model::TrayCommand::checks(c, paused));
        });
    }

    pub fn update_desktop(&self, on: bool) {
        self.change(|m| m.menu.on_desktop = on);
    }

    pub fn update_verbose(&self, on: bool) {
        self.change(|m| m.menu.verbose = on);
    }

    pub fn update_ignore_occlusion(&self) {
        self.change(|m| m.menu.ignore_occlusion = super::visibility::ignore_occlusion());
    }

    pub fn update_auto_update(&self, on: bool) {
        self.change(|m| m.menu.auto_update = on);
    }

    /// The newer version to offer, or None to take the item away.
    pub fn update_available(&self, version: Option<String>) {
        self.change(|m| m.menu.update = version);
    }

    pub fn update_schedule(&self, s: &WallpaperSchedule) {
        self.change(|m| {
            m.menu.apply(&model::TrayCommand::schedule(s));
        });
    }

    /// The Presets submenu and its check.
    pub fn update_presets(&self, store: &PresetStore, c: &WallpaperConfig) {
        self.change(|m| {
            m.menu.apply(&model::TrayCommand::presets(store, c));
        });
    }

    pub fn set_problem(&self, kind: Problem, problem: Option<&str>) {
        if let Some(tooltip) = self.problems.borrow_mut().set(kind, problem) {
            if problem.is_some() {
                log_warn!("{tooltip}");
            }
            self.change(|m| m.tooltip = tooltip);
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        if let Some(h) = self.handle.take() {
            h.shutdown().wait();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_icon_has_the_panel_sizes() {
        let sizes: Vec<i32> = super::icons().iter().map(|i| i.width).collect();
        assert!(sizes.contains(&32) && sizes.contains(&64), "{sizes:?}");
    }
}
