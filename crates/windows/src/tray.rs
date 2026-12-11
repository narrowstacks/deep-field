//! The notification-area icon and its menu, the Windows stand-in for the macOS menu bar item.
//! The menu's items, titles, check marks and actions are `deepfield_desktop::tray_menu`'s; this
//! draws them with tray-icon.
//!
//! The icon, its hidden window and the menu live on a thread of their own. An open menu runs a
//! modal loop (`TrackPopupMenu`) on the thread that owns it, and on the wallpaper's thread that
//! stopped every frame until the menu closed. `Tray` is the wallpaper loop's handle: what the
//! menu and tooltip should show goes to the tray's thread as `TrayCommand`s, and clicks come back
//! as `TrayAction`s, each with a thread message that wakes the loop. Neither side ever waits on
//! the other, but for the icon being made and, at quit, a moment for it to be removed.
//!
//! The loop makes the tray again, on a fresh thread, if its thread ends on a bug
//! (`Tray::supervise`). And since Quit is only a message to the loop, a loop stuck in a driver
//! call would never act on it: then the tray's thread ends the process itself.

use std::cell::RefCell;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{CreateEventW, GetCurrentThreadId, SetEvent, INFINITE};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetGUIThreadInfo, MsgWaitForMultipleObjects, PeekMessageW, PostMessageW, PostThreadMessageW,
    TranslateMessage, GUITHREADINFO, GUI_INMENUMODE, MSG, PM_REMOVE, QS_ALLINPUT, WM_CANCELMODE, WM_QUIT,
};

use deepfield_desktop::supervise::{panic_text, AfterPanic, Respawn};
use deepfield_desktop::tray_menu::{self as model, Item, PresetsMenu, Problems, Shown, TrayCommand};
pub use deepfield_desktop::tray_menu::{customize_request_path, Problem, TrayAction};

use crate::config::{SceneKind, WallpaperConfig};

/// How long quitting waits for the tray's thread to remove the icon.
const QUIT_WAIT: Duration = Duration::from_secs(2);

/// How often the tray's thread looks, after Quit, at whether the loop has taken it.
const QUIT_CHECK_MS: u32 = 250;

/// An auto-reset event that wakes the tray's thread for new commands.
struct Wake(HANDLE);

// a kernel handle, usable from any thread
unsafe impl Send for Wake {}
unsafe impl Sync for Wake {}

impl Wake {
    fn new() -> Result<Wake, String> {
        unsafe { CreateEventW(None, false, false, None) }.map(Wake).map_err(|e| e.to_string())
    }

    fn set(&self) {
        unsafe {
            let _ = SetEvent(self.0);
        }
    }
}

impl Drop for Wake {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// The wallpaper loop's handle on the tray, which runs on its own thread. Its methods only queue
/// a command (when it changes something) and never wait, but for `supervise` making the tray
/// again.
pub struct Tray {
    thread: RefCell<TrayThread>,
    /// what the tray was last told, so the same again isn't sent, and a tray made again is told
    /// it all
    sent: RefCell<Shown>,
    problems: RefCell<Problems>,
    /// what making it again takes (`supervise`)
    config: WallpaperConfig,
    updates: bool,
    loop_thread: u32,
    respawn: RefCell<Respawn>,
}

/// One tray thread, and the loop's ends of its channels.
struct TrayThread {
    /// None once quitting, which tells the tray's thread to end
    commands: Option<Sender<TrayCommand>>,
    actions: Receiver<TrayAction>,
    wake: Arc<Wake>,
    thread: Option<std::thread::JoinHandle<()>>,
    thread_id: u32,
}

impl TrayThread {
    /// Starts a tray thread and makes the icon there, which then shows `replay`. Fails when the
    /// notification area isn't there to add the icon to (Explorer still starting).
    fn start(c: &WallpaperConfig, updates: bool, loop_thread: u32, replay: Vec<TrayCommand>) -> Result<TrayThread, String> {
        let wake = Arc::new(Wake::new()?);
        let (commands, commands_rx) = mpsc::channel();
        // applied as soon as the icon is made, before the thread first waits
        for c in replay {
            let _ = commands.send(c);
        }
        let (actions_tx, actions) = mpsc::channel();
        let (made_tx, made) = mpsc::sync_channel(1);
        let (c, thread_wake) = (c.clone(), wake.clone());
        let thread = std::thread::Builder::new()
            .name("deepfield-tray".into())
            .spawn(move || {
                // A bug here ends only this thread, the icon going with `TrayUi` as it unwinds;
                // the loop finds the thread gone and makes the tray again (`Tray::supervise`).
                // The panic hook has logged where it happened.
                let ran = catch_unwind(AssertUnwindSafe(|| {
                    run_tray(&c, updates, loop_thread, &thread_wake, commands_rx, actions_tx, made_tx)
                }));
                if let Err(payload) = ran {
                    log_error!("the tray icon stopped after a bug ({})", panic_text(payload.as_ref()));
                }
            })
            .map_err(|e| e.to_string())?;
        // making the icon is quick unless Explorer hangs, which the old same-thread tray waited on too
        let thread_id = match made.recv() {
            Ok(Ok(id)) => id,
            Ok(Err(e)) => {
                let _ = thread.join();
                return Err(e);
            }
            Err(_) => {
                let _ = thread.join();
                return Err("the tray's thread ended".into());
            }
        };
        Ok(TrayThread { commands: Some(commands), actions, wake, thread: Some(thread), thread_id })
    }

    fn ended(&self) -> bool {
        self.thread.as_ref().is_none_or(|t| t.is_finished())
    }
}

impl Tray {
    /// Starts the tray's thread and makes the icon there. `updates` adds Check for Updates, for
    /// a copy that can update itself; `loop_thread` is the thread woken for each click. Fails
    /// when the notification area isn't there to add the icon to (Explorer still starting).
    pub fn new(c: &WallpaperConfig, updates: bool, loop_thread: u32) -> Result<Tray, String> {
        let thread = TrayThread::start(c, updates, loop_thread, Vec::new())?;
        Ok(Tray {
            thread: RefCell::new(thread), sent: Default::default(), problems: Default::default(), config: c.clone(),
            updates, loop_thread, respawn: Default::default(),
        })
    }

    /// The next menu click, if any.
    pub fn poll(&self) -> Option<TrayAction> {
        self.thread.borrow().actions.try_recv().ok()
    }

    fn send(&self, c: TrayCommand) {
        if !self.sent.borrow_mut().record(&c) {
            return;
        }
        let thread = self.thread.borrow();
        if let Some(tx) = &thread.commands {
            // a thread that has ended doesn't get it; the tray made again is sent all of `sent`
            let _ = tx.send(c);
            thread.wake.set();
        }
    }

    /// Makes the tray again once its thread has ended (a bug, or a stray WM_QUIT), on a fresh
    /// thread after `supervise`'s backoff, showing everything the old one did. Called each pass
    /// of the loop; only a look at the thread while it runs.
    pub fn supervise(&self) {
        let now = Instant::now();
        let mut respawn = self.respawn.borrow_mut();
        if !respawn.pending() {
            if !self.thread.borrow().ended() {
                return;
            }
            Tray::failed(&mut respawn, now, "the tray icon's thread ended");
        }
        if !respawn.due(now) {
            return;
        }
        let replay: Vec<TrayCommand> = self.sent.borrow().all().cloned().collect();
        match TrayThread::start(&self.config, self.updates, self.loop_thread, replay) {
            Ok(t) => {
                // the old one has ended, so its drop doesn't wait
                *self.thread.borrow_mut() = t;
                log_info!("the tray icon is back");
            }
            Err(e) => Tray::failed(&mut respawn, now, &format!("the tray icon couldn't be made again ({e})")),
        }
    }

    fn failed(respawn: &mut Respawn, now: Instant, what: &str) {
        match respawn.failed(now) {
            AfterPanic::Restart(wait) => log_error!("{what}; making it again in {wait:?}"),
            AfterPanic::GiveUp => log_error!("{what}, too often to try again; the wallpaper goes on without it until \
                                             Deep Field starts again (`deepfield quit` quits it)"),
        }
    }

    /// Shows `problem` of its kind on the icon's tooltip until it clears (the tray crate has no
    /// balloon notifications); None clears it. Some callers pass theirs every second or every
    /// frame, so the tooltip is set only when it changes.
    pub fn set_problem(&self, kind: Problem, problem: Option<&str>) {
        if let Some(tooltip) = self.problems.borrow_mut().set(kind, problem) {
            self.send(TrayCommand::Tooltip(tooltip));
        }
    }

    /// Check marks follow the config (a click toggles a check item on its own).
    pub fn update(&self, c: &WallpaperConfig, paused: bool) {
        self.send(TrayCommand::checks(c, paused));
    }

    /// Verbose Logging's check.
    pub fn update_verbose(&self, on: bool) {
        self.send(TrayCommand::Verbose(on));
    }

    /// Draw Under Covering Windows' check: on with the setting or the environment variable.
    pub fn update_ignore_occlusion(&self) {
        self.send(TrayCommand::IgnoreOcclusion(crate::visibility::ignore_occlusion()));
    }

    /// Show on Desktop's check, and Pause, which has nothing to pause with the scene off the
    /// desktop (the Mac hides it; a tray menu item can only be greyed out).
    pub fn update_desktop(&self, on: bool) {
        self.send(TrayCommand::Desktop(on));
    }

    /// Rebuilds the Presets submenu as the Mac's menu bar has it.
    pub fn set_presets(&self, store: &crate::presets::PresetStore, c: &WallpaperConfig) {
        self.send(TrayCommand::presets(store, c));
    }

    /// The schedule items as the Mac's menu has them.
    pub fn update_schedule(&self, s: &crate::schedule::WallpaperSchedule) {
        self.send(TrayCommand::schedule(s));
    }

    /// Moves the preset check mark to the current look.
    pub fn update_presets(&self, store: &crate::presets::PresetStore, c: &WallpaperConfig) {
        self.send(TrayCommand::CurrentPreset(model::current_preset(store, c)));
    }
}

impl Drop for TrayThread {
    /// Ends the tray's thread, which removes the icon, and waits a moment for that. A menu left
    /// open would hold the thread in its modal loop, so it's closed first.
    fn drop(&mut self) {
        self.commands = None;
        self.wake.set();
        let Some(thread) = self.thread.take() else { return };
        let start = Instant::now();
        // looked at again while waiting, for a menu opened just as the quit came
        while !thread.is_finished() && start.elapsed() < QUIT_WAIT {
            close_menu(self.thread_id);
            std::thread::sleep(Duration::from_millis(10));
        }
        if thread.is_finished() {
            let _ = thread.join();
        } else {
            log_warn!("the tray icon wasn't removed in time");
        }
    }
}

/// Closes the menu open on `thread`, if one is.
fn close_menu(thread: u32) {
    unsafe {
        let mut info = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        if GetGUIThreadInfo(thread, &mut info).is_ok() && info.flags.0 & GUI_INMENUMODE.0 != 0 {
            let _ = PostMessageW(info.hwndMenuOwner, WM_CANCELMODE, WPARAM(0), LPARAM(0));
        }
    }
}

/// The tray's thread: makes the icon and menu, says how that went through `made`, then runs
/// their messages, turns clicks into actions for the loop and applies the loop's commands, until
/// the handle is dropped. Commands that come while the menu is open wait until it closes, so an
/// open menu doesn't change under the pointer.
fn run_tray(c: &WallpaperConfig, updates: bool, loop_thread: u32, wake: &Wake, commands: Receiver<TrayCommand>,
            actions: Sender<TrayAction>, made: SyncSender<Result<u32, String>>) {
    // the icon's own clicks and mouse moves aren't used; without a handler each would wait in
    // tray-icon's channel for good (a handler is set once per process)
    TrayIconEvent::set_event_handler(Some(|_| {}));
    let mut ui = match TrayUi::new(c, updates) {
        Ok(ui) => ui,
        Err(e) => {
            let _ = made.send(Err(e));
            return;
        }
    };
    // after the icon, whose hidden window owns the menu and has to be let into dark mode
    let _theme = crate::tray_theme::Follower::start();
    let _ = made.send(Ok(unsafe { GetCurrentThreadId() }));
    // When Quit was clicked. The loop normally ends this thread soon after (`Tray`'s drop); one
    // stuck in a driver call never reads the Quit, and then this thread ends the process
    // (`tray_menu::quit_is_stuck`, `wallpaper::quit_stuck_loop`).
    let mut quit_at: Option<Instant> = None;
    loop {
        // the icon's and the menu's messages, TaskbarCreated (Explorer back) among them; a
        // click's WM_COMMAND becomes a MenuEvent
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    return;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let mut clicked = false;
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            clicked = true;
            if let Some(action) = ui.action(&event.id) {
                if matches!(action, TrayAction::Quit) {
                    quit_at.get_or_insert_with(Instant::now);
                }
                if actions.send(action).is_err() {
                    return;
                }
                // any message wakes the loop's wait
                unsafe {
                    let _ = PostThreadMessageW(loop_thread, crate::control::WM_DEEPFIELD_CONTROL, WPARAM(0), LPARAM(0));
                }
            }
        }
        let mut queued = Vec::new();
        loop {
            match commands.try_recv() {
                Ok(c) => queued.push(c),
                Err(TryRecvError::Empty) => break,
                // quitting: the icon goes as `ui` drops
                Err(TryRecvError::Disconnected) => return,
            }
        }
        for c in model::coalesce(queued) {
            ui.apply(&c);
        }
        // a click toggles a check item on its own; the marks go back to what the loop said
        // until it says otherwise
        if clicked {
            ui.restore_marks();
        }
        // Reached only while the loop hasn't dropped its handle (that ends this thread above).
        // The icon goes first, so it doesn't linger in the notification area after the process.
        if let Some(waited) = quit_at.map(|t| t.elapsed()) {
            if model::quit_is_stuck(waited, crate::wallpaper::loop_quitting()) {
                drop(ui);
                crate::wallpaper::quit_stuck_loop(waited);
            }
        }
        // after a Quit, a look now and then at whether the loop took it
        let wait = if quit_at.is_some() { QUIT_CHECK_MS } else { INFINITE };
        unsafe {
            let _ = MsgWaitForMultipleObjects(Some(&[wake.0]), false, wait, QS_ALLINPUT);
        }
    }
}

/// The icon and menu themselves, on the tray's thread.
struct TrayUi {
    icon: TrayIcon,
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
    ignore_occlusion: CheckMenuItem,
    copy_diagnostics: MenuId,
    updates: Option<MenuId>,
    quit: MenuId,
    /// what it was last told to show
    shown: Shown,
}

/// The app icon embedded as resource 1 (`assets/icon.rs`), at the system's small-icon size for
/// the display's scale.
fn icon() -> Result<Icon, String> {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSMICON};
    let n = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16) as u32;
    Icon::from_resource(1, Some((n, n))).map_err(|e| e.to_string())
}

impl TrayUi {
    fn new(c: &WallpaperConfig, updates: bool) -> Result<TrayUi, String> {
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
        let ignore_occlusion =
            CheckMenuItem::new(Item::IgnoreOcclusion.title(), true, crate::visibility::ignore_occlusion(), None);
        let copy_diagnostics = MenuItem::new(Item::CopyDiagnostics.title(), true, None);
        let _ = troubleshooting.append_items(&[&show_logs, &verbose, &ignore_occlusion, &copy_diagnostics]);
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
        let mut ui = TrayUi {
            icon, scenes, sizes, presets_menu, presets: Vec::new(), requests: Vec::new(), menu, schedule, skip,
            skip_shown: false, wallpaper, lock_screen, guide: guide.id().clone(),
            customize: customize.id().clone(), edit: edit.id().clone(), show_logs: show_logs.id().clone(), verbose,
            ignore_occlusion, copy_diagnostics: copy_diagnostics.id().clone(),
            updates: updates.then(|| check_updates.id().clone()), quit: quit.id().clone(), pause,
            shown: Shown::default(),
        };
        ui.apply(&TrayCommand::presets(&crate::presets::PresetStore::load(), c));
        Ok(ui)
    }

    /// What a click on the item `id` does.
    fn action(&self, id: &MenuId) -> Option<TrayAction> {
        if let Some((s, _)) = self.scenes.iter().find(|(_, i)| i.id() == id) {
            return Some(TrayAction::Scene(*s));
        }
        if let Some((p, _)) = self.presets.iter().find(|(_, i)| i.id() == id) {
            return Some(TrayAction::Preset(p.clone()));
        }
        if let Some((r, _)) = self.requests.iter().find(|(_, i)| i.id() == id) {
            return Some(TrayAction::Request(r));
        }
        if let Some((n, _)) = self.sizes.iter().find(|(_, i)| i.id() == id) {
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
            (Some(self.ignore_occlusion.id()), Item::IgnoreOcclusion),
            (Some(&self.copy_diagnostics), Item::CopyDiagnostics),
            (self.updates.as_ref(), Item::CheckForUpdates),
            (Some(&self.quit), Item::Quit),
        ];
        fixed.into_iter().find(|(i, _)| *i == Some(id)).map(|(_, item)| item.action())
    }

    fn apply(&mut self, c: &TrayCommand) {
        self.shown.record(c);
        self.show(c);
    }

    /// The marks as last told, after a click changed one.
    fn restore_marks(&mut self) {
        let marks: Vec<TrayCommand> = self.shown.marks().cloned().collect();
        for c in &marks {
            self.show(c);
        }
    }

    fn show(&mut self, c: &TrayCommand) {
        match c {
            TrayCommand::Checks { scene, pixel_size, lock_screen, paused } => {
                for (s, item) in &self.scenes {
                    item.set_checked(s == scene);
                }
                for (n, item) in &self.sizes {
                    item.set_checked(n == pixel_size);
                }
                self.lock_screen.set_checked(*lock_screen);
                self.pause.set_text(model::pause_title(*paused));
            }
            TrayCommand::Desktop(on) => {
                self.wallpaper.set_checked(*on);
                self.pause.set_enabled(*on);
            }
            TrayCommand::Verbose(on) => self.verbose.set_checked(*on),
            TrayCommand::IgnoreOcclusion(on) => self.ignore_occlusion.set_checked(*on),
            TrayCommand::Schedule { enabled, title, skip } => {
                self.schedule.set_checked(*enabled);
                self.schedule.set_text(*title);
                if *skip != self.skip_shown {
                    if *skip {
                        // just below the toggle: Show on Desktop, Pause, Customize, separator,
                        // Scene, Presets, the toggle
                        let _ = self.menu.insert(&self.skip, 7);
                    } else {
                        let _ = self.menu.remove(&self.skip);
                    }
                    self.skip_shown = *skip;
                }
            }
            TrayCommand::Presets(p) => self.set_presets(p),
            TrayCommand::CurrentPreset(current) => {
                for (id, item) in &self.presets {
                    item.set_checked(current.as_ref() == Some(id));
                }
            }
            TrayCommand::Tooltip(t) => {
                let _ = self.icon.set_tooltip(Some(t));
            }
        }
    }

    /// Rebuilds the Presets submenu as the Mac's menu bar has it: each preset, checked when it's
    /// the current look, then saving, importing and exporting.
    fn set_presets(&mut self, p: &PresetsMenu) {
        while self.presets_menu.remove_at(0).is_some() {}
        self.presets = p
            .presets
            .iter()
            .map(|(id, name)| (id.clone(), CheckMenuItem::new(name, true, p.current.as_ref() == Some(id), None)))
            .collect();
        if self.presets.is_empty() {
            let _ = self.presets_menu.append(&MenuItem::new(model::NO_PRESETS, false, None));
        }
        for (_, item) in &self.presets {
            let _ = self.presets_menu.append(item);
        }
        // entries or a whole file this version can't read, which saving leaves alone
        if let Some(problem) = &p.problem {
            let _ = self.presets_menu.append(&MenuItem::new(problem, false, None));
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
}

/// Opens the Customize window with one of its preset dialogs, its Schedule section or the
/// welcome guide showing.
pub fn request_customize(request: &str) {
    model::write_customize_request(request);
    open_customize();
}

/// Opens the Customize window, deepfield-settings.exe. A packaged build puts it beside this
/// program; while developing it's in the settings crate's own target folder
/// (crates\customize\target\<profile>; the wallpaper's is target\<profile> at the repo root). A second launch only
/// brings the open window forward.
pub fn open_customize() {
    if let Err(e) = start_customize() {
        log_warn!("{e}");
        crate::error_box_aside(&e);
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

/// Runs `f` with COM set up on this thread as the shell's functions want it (single-threaded).
fn with_com<T>(f: impl FnOnce() -> T) -> T {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let result = f();
        if com.is_ok() {
            CoUninitialize();
        }
        result
    }
}

/// Runs `f` on a thread of its own with COM set up for the shell, and waits for it. The caller's
/// thread may already be in the multithreaded apartment (the WinRT and imaging calls), which a
/// shell call there can't change. COM objects and errors must not leave `f`.
pub(crate) fn on_shell_thread<T: Send>(f: impl FnOnce() -> T + Send) -> Option<T> {
    std::thread::scope(|s| s.spawn(|| with_com(f)).join().ok())
}

/// `f` on a shell thread of its own, not waited for: what the tray menu opens mustn't hold up the
/// wallpaper's loop while Explorer or an editor starts.
fn in_background(f: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().name("deepfield-shell".into()).spawn(move || with_com(f)) {
        log_warn!("couldn't start the shell call: {e}");
    }
}

/// `open`, on this thread, which has COM set up.
fn open_here(path: &std::ffi::OsStr) {
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    // what ShellExecuteW returns (an error when 32 or under) for a file type with no app
    const SE_ERR_NOASSOC: isize = 31;
    let file = HSTRING::from(path);
    let run = |verb: PCWSTR| unsafe {
        ShellExecuteW(HWND::default(), verb, &file, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL).0 as isize
    };
    let code = match run(PCWSTR::null()) {
        SE_ERR_NOASSOC => run(w!("openas")),
        code => code,
    };
    if code <= 32 {
        log_warn!("couldn't open {}: ShellExecute error {code}", std::path::Path::new(path).display());
    }
}

/// Opens a file with its default app (a rendered image from the command line), or a folder in
/// Explorer, and waits until it has started. ShellExecuteW rather than `cmd /C start`: no console
/// window flashes up, and cmd doesn't split a path holding `&`. A file type with no app asks which
/// one to use.
pub fn open(path: &std::ffi::OsStr) {
    if on_shell_thread(|| open_here(path)).is_none() {
        log_warn!("couldn't open {}", std::path::Path::new(path).display());
    }
}

/// `open` without waiting, for the tray menu (Edit Settings File).
pub fn open_in_background(path: std::ffi::OsString) {
    in_background(move || open_here(&path));
}

/// Opens `file`'s folder in Explorer with the file selected, or just the folder if that fails,
/// without waiting (the tray's Show Logs).
pub fn show_in_folder(file: std::path::PathBuf) {
    use windows::core::HSTRING;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{SHOpenFolderAndSelectItems, SHParseDisplayName};
    in_background(move || {
        let shown = unsafe {
            let mut item: *mut ITEMIDLIST = std::ptr::null_mut();
            SHParseDisplayName(&HSTRING::from(file.as_os_str()), None, &mut item, 0, None).and_then(|()| {
                // the file's whole ID list and no others: its folder opens with it selected
                let r = SHOpenFolderAndSelectItems(item, None, 0);
                CoTaskMemFree(Some(item as *const _));
                r
            })
        };
        if let Err(e) = shown {
            log_warn!("couldn't show {} in Explorer: {e}", file.display());
            if let Some(dir) = file.parent() {
                open_here(dir.as_os_str());
            }
        }
    });
}
