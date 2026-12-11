//! The tray icon and its menu, as a StatusNotifierItem on the session bus (`ksni`): KDE, Xfce, most
//! panels, and GNOME with its AppIndicator extension (Ubuntu's default) show it. The menu's items
//! and what they do are `deepfield_desktop::tray_menu`'s, as on Windows. ksni serves the menu from
//! a thread of its own; a click sends its `TrayAction` to the loop and wakes it.
//!
//! The menu is described whole each time it changes, from `Model`, which the loop keeps current;
//! the panel asks again only when told it changed.

use std::cell::RefCell;
use std::sync::mpsc::{channel, Receiver, Sender};

use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{CheckmarkItem, MenuItem, StandardItem, SubMenu};

use deepfield_desktop::update_check;
use deepfield_desktop::tray_menu::{self as model, Item, PresetsMenu, Problem, Problems, TrayAction, PRESET_REQUESTS};

use crate::config::{SceneKind, WallpaperConfig};
use crate::presets::PresetStore;
use crate::schedule::WallpaperSchedule;

use super::Waker;

/// What the menu and icon show.
#[derive(Clone, PartialEq)]
struct Model {
    scene: SceneKind,
    pixel_size: i64,
    lock_screen: bool,
    paused: bool,
    on_desktop: bool,
    verbose: bool,
    ignore_occlusion: bool,
    schedule_on: bool,
    schedule_title: &'static str,
    skip: bool,
    presets: PresetsMenu,
    tooltip: String,
    /// Check for Updates Automatically
    auto_update: bool,
    /// A newer version a check found, offered as an item that opens its release page.
    update: Option<String>,
}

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

fn standard(label: &str, enabled: bool, action: impl Fn() -> TrayAction + Send + 'static) -> MenuItem<LinuxTray> {
    StandardItem { label: label.into(), enabled, activate: Box::new(move |t: &mut LinuxTray| t.send(action())), ..Default::default() }
        .into()
}

fn check(label: &str, checked: bool, action: impl Fn() -> TrayAction + Send + 'static) -> MenuItem<LinuxTray> {
    CheckmarkItem { label: label.into(), checked, activate: Box::new(move |t: &mut LinuxTray| t.send(action())), ..Default::default() }
        .into()
}

fn item(i: Item, enabled: bool) -> MenuItem<LinuxTray> {
    standard(i.title(), enabled, move || i.action())
}

fn check_item(i: Item, checked: bool) -> MenuItem<LinuxTray> {
    check(i.title(), checked, move || i.action())
}

fn submenu(label: &str, items: Vec<MenuItem<LinuxTray>>) -> MenuItem<LinuxTray> {
    SubMenu { label: label.into(), submenu: items, ..Default::default() }.into()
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

    /// The Windows menu's order (the Mac's, with the Scene and Pixel Size submenus).
    fn menu(&self) -> Vec<MenuItem<Self>> {
        let m = &self.model;
        let scenes = model::scenes()
            .into_iter()
            .map(|s| check(s.title(), s == m.scene, move || TrayAction::Scene(s)))
            .collect();
        let sizes = model::pixel_sizes().map(|(n, title)| check(&title, n == m.pixel_size, move || TrayAction::PixelSize(n))).collect();
        let mut presets: Vec<MenuItem<Self>> = if m.presets.presets.is_empty() {
            vec![StandardItem { label: model::NO_PRESETS.into(), enabled: false, ..Default::default() }.into()]
        } else {
            m.presets.presets.iter().map(|(id, name)| {
                let id = id.clone();
                check(name, m.presets.current.as_ref() == Some(&id), move || TrayAction::Preset(id.clone()))
            }).collect()
        };
        if let Some(problem) = &m.presets.problem {
            presets.push(StandardItem { label: problem.clone(), enabled: false, ..Default::default() }.into());
        }
        presets.push(MenuItem::Separator);
        presets.extend(PRESET_REQUESTS.iter().map(|&(request, title)| standard(title, true, move || TrayAction::Request(request))));

        let mut menu = vec![
            check_item(Item::ShowOnDesktop, m.on_desktop),
            standard(model::pause_title(m.paused), m.on_desktop, || TrayAction::TogglePause),
            item(Item::Customize, true),
            MenuItem::Separator,
            submenu("Scene", scenes),
            submenu("Presets", presets),
            check(m.schedule_title, m.schedule_on, || TrayAction::ToggleSchedule),
        ];
        if m.skip {
            menu.push(item(Item::Skip, true));
        }
        menu.extend([
            submenu("Pixel Size", sizes),
            MenuItem::Separator,
            check_item(Item::LockScreen, m.lock_screen),
            MenuItem::Separator,
            item(Item::Guide, true),
            item(Item::EditSettings, true),
            submenu("Troubleshooting", vec![
                item(Item::ShowLogs, true),
                check_item(Item::Verbose, m.verbose),
                check_item(Item::IgnoreOcclusion, m.ignore_occlusion),
            ]),
        ]);
        // the Windows tray's Check for Updates, with the daily check's switch the Mac keeps in
        // Sparkle's settings, and the newer version once one is out
        if let Some(v) = &m.update {
            menu.push(standard(&update_check::available_title(v), true, || TrayAction::OpenUpdate));
        }
        menu.extend([
            item(Item::CheckForUpdates, true),
            check(update_check::AUTO_TITLE, m.auto_update, || TrayAction::ToggleAutoUpdateCheck),
            MenuItem::Separator,
            item(Item::Quit, true),
        ]);
        menu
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
            let mut decoder = png::Decoder::new(ICO.get(at..at + size)?);
            decoder.set_transformations(png::Transformations::EXPAND);
            let mut reader = decoder.read_info().ok()?;
            let mut buf = vec![0; reader.output_buffer_size()];
            let frame = reader.next_frame(&mut buf).ok()?;
            if frame.color_type != png::ColorType::Rgba || frame.width as i32 != w || frame.height as i32 != h {
                return None;
            }
            let data = buf[..frame.buffer_size()].chunks_exact(4).flat_map(|p| [p[3], p[0], p[1], p[2]]).collect();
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
        let model = Model {
            scene: c.scene,
            pixel_size: c.pixel_size,
            lock_screen: c.lock_screen_still,
            paused: false,
            on_desktop: true,
            verbose: crate::log::verbose(),
            ignore_occlusion: super::visibility::ignore_occlusion(),
            schedule_on: false,
            schedule_title: Item::Schedule.title(),
            skip: false,
            presets: PresetsMenu::default(),
            tooltip: "Deep Field".into(),
            auto_update: super::update::Updates::automatic(),
            update: super::update::Updates::remembered(),
        };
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
            m.scene = c.scene;
            m.pixel_size = c.pixel_size;
            m.lock_screen = c.lock_screen_still;
            m.paused = paused;
        });
    }

    pub fn update_desktop(&self, on: bool) {
        self.change(|m| m.on_desktop = on);
    }

    pub fn update_verbose(&self, on: bool) {
        self.change(|m| m.verbose = on);
    }

    pub fn update_ignore_occlusion(&self) {
        self.change(|m| m.ignore_occlusion = super::visibility::ignore_occlusion());
    }

    pub fn update_auto_update(&self, on: bool) {
        self.change(|m| m.auto_update = on);
    }

    /// The newer version to offer, or None to take the item away.
    pub fn update_available(&self, version: Option<String>) {
        self.change(|m| m.update = version);
    }

    pub fn update_schedule(&self, s: &WallpaperSchedule) {
        self.change(|m| {
            m.schedule_on = s.enabled;
            m.schedule_title = model::schedule_title(s);
            m.skip = model::shows_skip(s);
        });
    }

    /// The Presets submenu and its check.
    pub fn update_presets(&self, store: &PresetStore, c: &WallpaperConfig) {
        if let model::TrayCommand::Presets(p) = model::TrayCommand::presets(store, c) {
            self.change(|m| m.presets = p);
        }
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
