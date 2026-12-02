//! The notification-area icon and its menu, the Windows stand-in for the macOS menu bar item.
//! The menu's items, titles, check marks and actions are `deepfield_desktop::tray_menu`'s; this
//! draws them with tray-icon.

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use deepfield_desktop::tray_menu::{self as model, Item};
pub use deepfield_desktop::tray_menu::{customize_request_path, TrayAction};

use crate::config::{SceneKind, WallpaperConfig};

pub struct Tray {
    _icon: TrayIcon,
    scenes: Vec<(SceneKind, CheckMenuItem)>,
    sizes: Vec<(i64, CheckMenuItem)>,
    pause: MenuItem,
    presets_menu: Submenu,
    presets: Vec<(String, CheckMenuItem)>,
    requests: Vec<(&'static str, MenuItem)>,
    menu: Menu,
    schedule: CheckMenuItem,
    skip: MenuItem,
    skip_shown: bool,
    wallpaper: CheckMenuItem,
    lock_screen: CheckMenuItem,
    guide: MenuId,
    customize: MenuId,
    edit: MenuId,
    show_logs: MenuId,
    verbose: CheckMenuItem,
    copy_diagnostics: MenuId,
    updates: Option<MenuId>,
    quit: MenuId,
    /// what the tooltip shows about config.json, about schedule.json and about the GPU
    problems: std::cell::RefCell<(Option<String>, Option<String>, Option<String>)>,
}

/// The app icon embedded as resource 1 (`assets/icon.rs`), at the system's small-icon size for
/// the display's scale.
fn icon() -> Result<Icon, String> {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSMICON};
    let n = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16) as u32;
    Icon::from_resource(1, Some((n, n))).map_err(|e| e.to_string())
}

impl Tray {
    /// `updates` adds Check for Updates, for a copy that can update itself. Fails when the
    /// notification area isn't there to add the icon to (Explorer still starting).
    pub fn new(c: &WallpaperConfig, updates: bool) -> Result<Tray, String> {
        let menu = Menu::new();
        let scene_menu = Submenu::new("Scene", true);
        let scenes: Vec<_> = model::scenes()
            .into_iter()
            .map(|s| (s, CheckMenuItem::new(s.title(), true, model::scene_checked(s, c), None)))
            .collect();
        for (_, item) in &scenes {
            let _ = scene_menu.append(item);
        }
        let size_menu = Submenu::new("Pixel Size", true);
        let sizes: Vec<_> = model::pixel_sizes()
            .map(|(n, title)| (n, CheckMenuItem::new(title, true, model::pixel_size_checked(n, c), None)))
            .collect();
        for (_, item) in &sizes {
            let _ = size_menu.append(item);
        }
        let presets_menu = Submenu::new("Presets", true);
        let schedule = CheckMenuItem::new(Item::Schedule.title(), true, false, None);
        let skip = MenuItem::new(Item::Skip.title(), true, None);
        let wallpaper = CheckMenuItem::new(Item::ShowOnDesktop.title(), true, true, None);
        let customize = MenuItem::new(Item::Customize.title(), true, None);
        let pause = MenuItem::new(Item::Pause.title(), true, None);
        let lock_screen = CheckMenuItem::new(Item::LockScreen.title(), true, c.lock_screen_still, None);
        let guide = MenuItem::new(Item::Guide.title(), true, None);
        let edit = MenuItem::new(Item::EditSettings.title(), true, None);
        let troubleshooting = Submenu::new("Troubleshooting", true);
        let show_logs = MenuItem::new(Item::ShowLogs.title(), true, None);
        let verbose = CheckMenuItem::new(Item::Verbose.title(), true, crate::log::verbose(), None);
        let copy_diagnostics = MenuItem::new(Item::CopyDiagnostics.title(), true, None);
        let _ = troubleshooting.append_items(&[&show_logs, &verbose, &copy_diagnostics]);
        let check_updates = MenuItem::new(Item::CheckForUpdates.title(), true, None);
        let quit = MenuItem::new(Item::Quit.title(), true, None);
        // the Mac's order, with the scene and pixel size submenus it doesn't have after Customize
        let _ = menu.append_items(&[&wallpaper, &pause, &customize, &PredefinedMenuItem::separator(), &scene_menu,
                                    &presets_menu, &schedule, &size_menu,
                                    &PredefinedMenuItem::separator(), &lock_screen,
                                    &PredefinedMenuItem::separator(), &guide, &edit, &troubleshooting]);
        if updates {
            let _ = menu.append(&check_updates);
        }
        let _ = menu.append_items(&[&PredefinedMenuItem::separator(), &quit]);
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu.clone()))
            .with_tooltip("Deep Field")
            .with_icon(icon()?)
            .build()
            .map_err(|e| e.to_string())?;
        let mut tray = Tray {
            _icon: icon, scenes, sizes, presets_menu, presets: Vec::new(), requests: Vec::new(), menu, schedule, skip,
            skip_shown: false, wallpaper, lock_screen, guide: guide.id().clone(),
            customize: customize.id().clone(), edit: edit.id().clone(), show_logs: show_logs.id().clone(), verbose,
            copy_diagnostics: copy_diagnostics.id().clone(),
            updates: updates.then(|| check_updates.id().clone()), quit: quit.id().clone(), pause,
            problems: Default::default(),
        };
        tray.set_presets(&crate::presets::PresetStore::load(), c);
        Ok(tray)
    }

    pub fn poll(&self) -> Option<TrayAction> {
        let ev = MenuEvent::receiver().try_recv().ok()?;
        let id = ev.id;
        if let Some((s, _)) = self.scenes.iter().find(|(_, i)| *i.id() == id) {
            return Some(TrayAction::Scene(*s));
        }
        if let Some((p, _)) = self.presets.iter().find(|(_, i)| *i.id() == id) {
            return Some(TrayAction::Preset(p.clone()));
        }
        if let Some((r, _)) = self.requests.iter().find(|(_, i)| *i.id() == id) {
            return Some(TrayAction::Request(r));
        }
        if let Some((n, _)) = self.sizes.iter().find(|(_, i)| *i.id() == id) {
            return Some(TrayAction::PixelSize(*n));
        }
        let fixed = [
            (Some(self.wallpaper.id()), Item::ShowOnDesktop),
            (Some(&self.customize), Item::Customize),
            (Some(self.lock_screen.id()), Item::LockScreen),
            (Some(&self.guide), Item::Guide),
            (Some(self.schedule.id()), Item::Schedule),
            (Some(self.skip.id()), Item::Skip),
            (Some(self.pause.id()), Item::Pause),
            (Some(&self.edit), Item::EditSettings),
            (Some(&self.show_logs), Item::ShowLogs),
            (Some(self.verbose.id()), Item::Verbose),
            (Some(&self.copy_diagnostics), Item::CopyDiagnostics),
            (self.updates.as_ref(), Item::CheckForUpdates),
            (Some(&self.quit), Item::Quit),
        ];
        fixed.into_iter().find(|(i, _)| *i == Some(&id)).map(|(_, item)| item.action())
    }

    /// config.json not reading or writing, shown on the icon's tooltip until the next good save
    /// or read (the tray crate has no balloon notifications); None clears it.
    pub fn show_problem(&self, problem: Option<&str>) {
        self.problems.borrow_mut().0 = problem.map(str::to_string);
        self.show_problems();
    }

    /// `show_problem` for schedule.json, beside the settings' own: called every second, so the
    /// tooltip is set only when it changes.
    pub fn show_schedule_problem(&self, problem: Option<String>) {
        if self.problems.borrow().1 != problem {
            self.problems.borrow_mut().1 = problem;
            self.show_problems();
        }
    }

    /// `show_problem` for drawing in software (no GPU the renderer can use), which stays until
    /// a renderer made later finds one.
    pub fn show_gpu_problem(&self, problem: Option<&str>) {
        let problem = problem.map(str::to_string);
        if self.problems.borrow().2 != problem {
            self.problems.borrow_mut().2 = problem;
            self.show_problems();
        }
    }

    fn show_problems(&self) {
        let problems = self.problems.borrow();
        let (c, s, g) = &*problems;
        // the GPU note first: Windows cuts the tooltip at 127 characters, and a config message can be long
        let all: Vec<&str> = [g, c, s].into_iter().flatten().map(String::as_str).collect();
        let text = if all.is_empty() { "Deep Field".to_string() } else { format!("Deep Field: {}", all.join("; ")) };
        // Windows cuts tooltips at 127 characters
        let _ = self._icon.set_tooltip(Some(text.chars().take(127).collect::<String>()));
    }

    /// Check marks follow the config (a click toggles a check item on its own).
    pub fn update(&self, c: &WallpaperConfig, paused: bool) {
        for (s, item) in &self.scenes {
            item.set_checked(model::scene_checked(*s, c));
        }
        for (n, item) in &self.sizes {
            item.set_checked(model::pixel_size_checked(*n, c));
        }
        self.lock_screen.set_checked(c.lock_screen_still);
        self.pause.set_text(model::pause_title(paused));
    }

    /// Verbose Logging's check (a click toggles a check item on its own).
    pub fn update_verbose(&self, on: bool) {
        self.verbose.set_checked(on);
    }

    /// Show on Desktop's check, and Pause, which has nothing to pause with the scene off the
    /// desktop (the Mac hides it; a tray menu item can only be greyed out).
    pub fn update_desktop(&self, on: bool) {
        self.wallpaper.set_checked(on);
        self.pause.set_enabled(on);
    }

    /// Rebuilds the Presets submenu as the Mac's menu bar has it: each preset, checked when it's
    /// the current look, then saving, importing and exporting.
    pub fn set_presets(&mut self, store: &crate::presets::PresetStore, c: &WallpaperConfig) {
        while self.presets_menu.remove_at(0).is_some() {}
        let current = model::current_preset(store, c);
        self.presets = store
            .presets()
            .iter()
            .map(|p| (p.id.clone(), CheckMenuItem::new(&p.name, true, current.as_ref() == Some(&p.id), None)))
            .collect();
        if self.presets.is_empty() {
            let _ = self.presets_menu.append(&MenuItem::new(model::NO_PRESETS, false, None));
        }
        for (_, item) in &self.presets {
            let _ = self.presets_menu.append(item);
        }
        // entries or a whole file this version can't read, which saving leaves alone
        if let Some(p) = store.problem() {
            let _ = self.presets_menu.append(&MenuItem::new(p, false, None));
        }
        let _ = self.presets_menu.append(&PredefinedMenuItem::separator());
        self.requests = model::PRESET_REQUESTS
            .into_iter()
            .map(|(r, title)| (r, MenuItem::new(title, true, None)))
            .collect();
        for (_, item) in &self.requests {
            let _ = self.presets_menu.append(item);
        }
    }

    /// The schedule items as the Mac's menu has them: with nothing scheduled yet the toggle
    /// opens Customize to set it up, and Next shows only while a rotation of two or more runs.
    pub fn update_schedule(&mut self, s: &crate::schedule::WallpaperSchedule) {
        self.schedule.set_checked(s.enabled);
        self.schedule.set_text(model::schedule_title(s));
        let show = model::shows_skip(s);
        if show != self.skip_shown {
            if show {
                // just below the toggle: Show on Desktop, Pause, Customize, separator, Scene,
                // Presets, the toggle
                let _ = self.menu.insert(&self.skip, 7);
            } else {
                let _ = self.menu.remove(&self.skip);
            }
            self.skip_shown = show;
        }
    }

    /// Moves the preset check mark to the current look.
    pub fn update_presets(&self, store: &crate::presets::PresetStore, c: &WallpaperConfig) {
        let current = model::current_preset(store, c);
        for (id, item) in &self.presets {
            item.set_checked(current.as_ref() == Some(id));
        }
    }
}

/// Opens the Customize window with one of its preset dialogs, its Schedule section or the
/// welcome guide showing.
pub fn request_customize(request: &str) {
    model::write_customize_request(request);
    open_customize();
}

/// Opens the Customize window, deepfield-settings.exe. A packaged build puts it beside this
/// program; while developing it's in the settings crate's own target folder
/// (windows\settings\target\<profile>; the wallpaper's is target\<profile> at the repo root). A second launch only
/// brings the open window forward.
pub fn open_customize() {
    if let Err(e) = start_customize() {
        crate::error_box(&e);
    }
}

/// `open_customize` for the command line, which reports a failure instead of showing it.
pub fn start_customize() -> Result<(), String> {
    let exe = crate::login::sibling_exe("deepfield-settings.exe").ok_or(
        "The Customize window (deepfield-settings.exe) wasn't found next to Deep Field. Build it with \
         windows\\scripts\\dev.ps1, or edit the settings file from the tray menu.",
    )?;
    warn_if_stale_dev_build(&exe);
    crate::login::spawn_detached(&exe, &[]).map_err(|e| format!("Could not open {}: {e}", exe.display()))
}

/// The two workspaces build separately, so a dev wallpaper can find a Customize window built
/// weeks ago, with no sign of it. From the dev folder (not beside this program, as installed),
/// a settings exe older than this one gets a log line; it still starts.
fn warn_if_stale_dev_build(settings_exe: &std::path::Path) {
    let Ok(me) = std::env::current_exe() else { return };
    if settings_exe.parent() == me.parent() {
        return;
    }
    let modified = |p: &std::path::Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    if let (Some(theirs), Some(ours)) = (modified(settings_exe), modified(&me)) {
        if theirs < ours {
            log_warn!(
                "{} is older than {}; run windows\\scripts\\dev.ps1 to rebuild both",
                settings_exe.display(),
                me.display()
            );
        }
    }
}

/// Closes the Customize window, as quitting the Mac app closes its own. It quits when its window
/// closes; one stuck behind a dialog is ended after a few seconds, which loses nothing since it
/// saves every change as it's made. The uninstaller relies on this: a running copy would keep
/// its program and the DXC DLLs its preview loaded from being removed.
pub fn close_customize() {
    use windows::core::{HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, LPARAM, WAIT_TIMEOUT, WPARAM};
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId, PostMessageW, WM_CLOSE};

    // the window's title is one of these two (see settings/src/platform.rs)
    for title in ["Customize Deep Field", "Welcome to Deep Field"] {
        let Ok(hwnd) = (unsafe { FindWindowW(PCWSTR::null(), &HSTRING::from(title)) }) else { continue };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE;
        let Ok(process) = (unsafe { OpenProcess(access, false, pid) }) else { continue };
        // only ours, not some other program's window with the same title
        let mut name = [0u16; 1024];
        let mut len = name.len() as u32;
        let ours = unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &mut len) }
            .is_ok()
            && String::from_utf16_lossy(&name[..len as usize]).to_ascii_lowercase().ends_with("\\deepfield-settings.exe");
        if ours {
            let _ = unsafe { PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)) };
            if unsafe { WaitForSingleObject(process, 3000) } == WAIT_TIMEOUT {
                let _ = unsafe { TerminateProcess(process, 0) };
                let _ = unsafe { WaitForSingleObject(process, 2000) };
            }
        }
        let _ = unsafe { CloseHandle(process) };
        return;
    }
}

/// Opens a file with its default app (the settings JSON in a text editor).
pub fn open(path: &std::ffi::OsStr) {
    let _ = std::process::Command::new("cmd").arg("/C").arg("start").arg("").arg(path).spawn();
}
