//! The window: the stage (preview, caption and scene gallery) on the left and the inspector (a
//! section picker and that section's controls) on the right, as in CustomizeView.swift.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use deepfield::config::{SceneKind, WallpaperConfig};
use deepfield::cli::keys::{apply_patch, patch_between};
use deepfield::config_store::ConfigStore;
use deepfield::control_wire::{with_later_edits, Request, Sending, Sent};
use deepfield::recovery::Backoff;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::color_picker::ColorPickerState;
use gpui_kit::component::Sizable;
use gpui_kit::component::slider::SliderState;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use deepfield::text::text;
use deepfield::tr;

use crate::controls::readable;
use crate::preview::{PreviewFrame, PreviewSlot};
use crate::render::{self, Frame, Job, Output};
use crate::supervise;
use crate::platform;
use crate::theme;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    Scene,
    Sky,
    Image,
    System,
    Phone,
    Schedule,
}

impl Section {
    /// The Mac's order, with Ctrl+1 to Ctrl+6 for its Cmd+1 to Cmd+6.
    pub const ALL: [Section; 6] =
        [Section::Scene, Section::Sky, Section::Image, Section::System, Section::Phone, Section::Schedule];
    pub fn title(self) -> &'static str {
        text(match self {
            Section::Scene => "section-scene",
            Section::Sky => "section-sky",
            Section::Image => "section-image",
            Section::System => "section-system",
            Section::Phone => "section-phone",
            Section::Schedule => "section-schedule",
        })
    }

    /// Its name in a request to show it (`show-scene`, `deepfield customize --section scene`),
    /// the same in every language.
    pub fn raw(self) -> &'static str {
        match self {
            Section::Scene => "scene",
            Section::Sky => "sky",
            Section::Image => "image",
            Section::System => "system",
            Section::Phone => "phone",
            Section::Schedule => "schedule",
        }
    }
}

gpui_kit::actions!(deepfield, [ShowScene, ShowSky, ShowImage, ShowSystem, ShowPhone, ShowSchedule, PreviousScene, NextScene, CloseWindow]);

/// The window's keys, as on the Mac with Ctrl for Cmd: Ctrl+1 to Ctrl+6 pick a section, Ctrl+[
/// and Ctrl+] step through the scenes, Ctrl+W closes.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-1", ShowScene, None),
        KeyBinding::new("ctrl-2", ShowSky, None),
        KeyBinding::new("ctrl-3", ShowImage, None),
        KeyBinding::new("ctrl-4", ShowSystem, None),
        KeyBinding::new("ctrl-5", ShowPhone, None),
        KeyBinding::new("ctrl-6", ShowSchedule, None),
        KeyBinding::new("ctrl-[", PreviousScene, None),
        KeyBinding::new("ctrl-]", NextScene, None),
        KeyBinding::new("ctrl-w", CloseWindow, None),
    ]);
}

/// Sends the changes at most this often while a slider moves.
const SAVE_INTERVAL: Duration = Duration::from_millis(100);
/// The wait before a failed save is tried again, doubling up to the cap. A save that keeps
/// failing (a read-only folder, a full disk) shouldn't hammer the disk, but a fixed one should
/// be written soon: the window's edits stay pending until it is.
const SAVE_RETRY_FIRST: Duration = Duration::from_secs(1);
const SAVE_RETRY_MAX: Duration = Duration::from_secs(30);
/// Tries at saving as the window closes, this far apart: a wallpaper busy for a moment (its tray
/// menu open, a renderer being remade) shouldn't cost the last edit.
/// All of them within CLOSE_WAIT: the window is frozen meanwhile, and Windows calls one that
/// doesn't answer for 5 seconds Not Responding. A wallpaper answering "busy" (after PATCH_WAIT,
/// 1.5 s) gets two or three tries in that; one stopped whole uses it up in the first.
const CLOSE_ATTEMPTS: u32 = 3;
const CLOSE_RETRY_PAUSE: Duration = Duration::from_millis(300);
pub(crate) const CLOSE_WAIT: Duration = Duration::from_millis(4500);
/// How long a wallpaper this window started counts as running before its mutex shows: a cold
/// start (a virus scan of a new install) can take a few seconds.
const START_GRACE: Duration = Duration::from_secs(10);
/// Thumbnails re-render once a change settles, not on every step of a drag.
const THUMB_DELAY: Duration = Duration::from_millis(300);

pub struct Settings {
    pub store: ConfigStore,
    /// The settings as last saved, by this window or anyone: the window's own changes are the
    /// difference from these, and only they are sent, so a change made elsewhere meanwhile stays.
    saved: WallpaperConfig,
    /// the saved presets, shared with the tray menu through presets.json
    pub presets: deepfield::presets::PresetStore,
    /// the schedule, which the wallpaper runs
    pub schedule: deepfield::schedule::ScheduleStore,
    pub section: Section,
    dirty: bool,
    /// the change on its way to the wallpaper, and the settings as they were when it left
    saving: Option<(Sending, WallpaperConfig)>,
    /// why the last save failed, shown until one succeeds; the edits stay `dirty` meanwhile
    save_error: Option<String>,
    save_backoff: Backoff,
    last_save: Instant,
    last_reload_check: Instant,

    pub jobs: Sender<Job>,
    outputs: Receiver<Output>,
    /// the stage preview's newest frame, and where the stage leaves room for it (`preview.rs`)
    pub frame: Entity<PreviewFrame>,
    pub slot: PreviewSlot,
    pub preview_error: Option<String>,
    /// what the last preview request was for, so a change sends a new one
    preview_sent: Option<(WallpaperConfig, (u32, u32), bool, bool)>,
    pub actual_pixels: bool,
    paused: bool,
    pub(crate) retired: Vec<Arc<RenderImage>>,

    thumbs: HashMap<SceneKind, Arc<RenderImage>>,
    /// what each scene's last still request showed (`customization::still_keys`), at what size,
    /// and its generation
    thumb_sent: HashMap<SceneKind, (serde_json::Value, (u32, u32), u64)>,
    thumb_generation: u64,
    pub thumbs_due: Option<Instant>,
    /// the Phone section's options, preview and exports
    pub phone: crate::phone_tab::PhoneState,
    /// a preset read from a file, shown in a dialog before it is applied or added
    pub preset_preview: Option<crate::presets_menu::PresetPreview>,
    pub preset_preview_generation: u64,
    /// what the wallpaper last did with the lock screen still
    pub lock_state: deepfield::lock_screen::LockState,
    /// how the wallpaper's last request for this PC's location went
    pub location_state: platform::LocationState,
    /// whether the wallpaper process runs, checked with the files below rather than per render
    pub wallpaper_running: bool,
    /// Show on Desktop (`AppState::wallpaper_enabled`), which the tray menu can change too
    pub on_desktop: bool,
    /// when this window last started the wallpaper, which counts as running for `START_GRACE`
    /// while it starts, so the "isn't running" line doesn't come back meanwhile
    started_wallpaper: Option<Instant>,
    /// the wallpaper's record of the schedule's last switch, read again when the file changes
    pub schedule_state: deepfield::schedule::ScheduleState,
    schedule_state_stamp: Option<std::time::SystemTime>,
    /// the minute the Schedule section's status (which says "Tomorrow") or Live Earth's sky note
    /// was last shown for
    shown_minute: i64,
    /// the welcome guide, when the window is showing it instead of Customize
    pub guide: Option<crate::welcome::Guide>,

    pub screen: (u32, u32),

    pub sliders: HashMap<&'static str, Entity<SliderState>>,
    pub colors: HashMap<&'static str, Entity<ColorPickerState>>,
    /// Live Earth's frozen moment's picker, made when first shown
    pub moment: Option<Entity<gpui_kit::component::date_picker::DatePickerState>>,
    pub subscriptions: Vec<Subscription>,

    pub planets_collapsed: bool,
    pub camera_collapsed: bool,
    pub login_item: bool,
    /// each display's refresh rate, for the frame rates offered
    pub display_rates: Vec<i64>,
    /// the system's reduce motion setting, checked with the files below rather than per render
    pub system_reduce_motion: bool,
    pub confirm_reset_until: Option<Instant>,
    status: Option<(String, Instant)>,
    focus: FocusHandle,
}

/// The core's notes about config.json and schedule.json, which start lowercase for the tray
/// tooltip.
pub(crate) fn capitalized(note: &str) -> String {
    let mut c = note.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

impl Settings {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Settings {
        let (out_tx, out_rx) = mpsc::channel();
        let jobs = render::spawn(out_tx);
        // A steady tick: picks up rendered frames, saves pending changes, notices outside edits.
        // It ends only with the window's view. An update can also fail while the view is borrowed
        // (a modal loop run from inside a callback dispatches this task), and the next tick runs
        // as usual.
        cx.spawn_in(window, async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(15)).await;
            if this.upgrade().is_none() {
                break;
            }
            let _ = this.update_in(cx, |this, window, cx| this.tick(window, cx));
        })
        .detach();
        cx.on_release(|this: &mut Settings, _| {
            // the process ends with the window, so this box is the last word
            if let Err(message) = this.flush_for_close(false) {
                platform::error_box(&message);
            }
        })
        .detach();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let store = ConfigStore::load();
        let status = store.unreadable.as_deref().map(|e| (capitalized(&store.unreadable_note(e)), Instant::now()));
        Settings {
            focus,
            saved: store.config.clone(),
            store,
            presets: deepfield::presets::PresetStore::load(),
            schedule: deepfield::schedule::ScheduleStore::load(),
            section: Section::Scene,
            dirty: false,
            saving: None,
            save_error: None,
            save_backoff: Backoff::new(SAVE_RETRY_FIRST, SAVE_RETRY_MAX, u32::MAX),
            last_save: Instant::now(),
            last_reload_check: Instant::now(),
            jobs,
            outputs: out_rx,
            frame: cx.new(|_| PreviewFrame::default()),
            slot: PreviewSlot::default(),
            preview_error: None,
            preview_sent: None,
            actual_pixels: false,
            paused: false,
            retired: Vec::new(),
            thumbs: HashMap::new(),
            thumb_sent: HashMap::new(),
            thumb_generation: 0,
            thumbs_due: Some(Instant::now()),
            guide: None,
            lock_state: deepfield::lock_screen::LockState::load(),
            location_state: platform::LocationState::load(),
            wallpaper_running: platform::wallpaper_running(),
            on_desktop: deepfield::app_state::AppState::load().wallpaper_enabled,
            started_wallpaper: None,
            schedule_state: deepfield::schedule::ScheduleState::load_from(&deepfield::schedule::ScheduleState::path()),
            schedule_state_stamp: std::fs::metadata(deepfield::schedule::ScheduleState::path()).and_then(|m| m.modified()).ok(),
            shown_minute: 0,
            phone: Default::default(),
            preset_preview: None,
            preset_preview_generation: 0,
            screen: platform::screen_size(),
            sliders: HashMap::new(),
            colors: HashMap::new(),
            moment: None,
            subscriptions: Vec::new(),
            planets_collapsed: false,
            camera_collapsed: false,
            login_item: platform::login_item().is_some(),
            display_rates: platform::display_rates(),
            system_reduce_motion: platform::reduce_motion(),
            confirm_reset_until: None,
            status,
        }
    }

    pub fn config(&self) -> &WallpaperConfig {
        &self.store.config
    }

    /// Every change goes through here: the config changes, the file follows (throttled), the
    /// preview and thumbnails catch up.
    pub fn edit(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut WallpaperConfig)) {
        let before = self.store.config.clone();
        f(&mut self.store.config);
        if self.store.config == before {
            return;
        }
        self.dirty = true;
        if self.last_save.elapsed() >= SAVE_INTERVAL {
            self.flush_due();
        }
        self.thumbs_due = Some(Instant::now() + THUMB_DELAY);
        cx.notify();
    }

    /// Writes pending changes, unless an earlier save failed and its retry isn't due yet.
    fn flush_due(&mut self) {
        if self.save_backoff.due(Instant::now()) {
            self.flush();
        }
    }

    /// Starts saving pending changes (a drag's step, the guide opening): only the settings this
    /// window changed, applied on top of the settings as they are now. While the wallpaper runs
    /// it does that and saves, as the only writer of config.json, and the change goes from a
    /// thread of its own with a deadline, so a busy or stuck wallpaper never holds the window up;
    /// `poll_save` takes the answer, one change at a time. Otherwise this window reads the file
    /// again and writes it. Either way the window then shows the result, with any change made
    /// elsewhere meanwhile. A failed save keeps the changes pending, says why until one works,
    /// and is tried again after a growing wait.
    pub fn flush(&mut self) {
        if !self.dirty || self.saving.is_some() {
            return;
        }
        self.last_save = Instant::now();
        let patch = patch_between(&self.saved, &self.store.config);
        if patch.is_empty() {
            self.saved = self.store.config.clone();
            self.save_succeeded(false, self.store.kept_copy.is_some());
            return;
        }
        let req = Request::Patch { patch, fade: 0.0, style: String::new() };
        self.saving = Some((platform::send_to_wallpaper(req), self.store.config.clone()));
        // answered at once when there's no wallpaper to send it to
        let _ = self.poll_save();
    }

    /// Takes the answer to the change on its way, once there is one: true when it did.
    fn poll_save(&mut self) -> bool {
        let answered = self.saving.as_ref().and_then(|(sending, _)| sending.try_answer());
        if let (Some(answer), Some((_, sent))) = (answered, self.saving.take()) {
            self.save_answered(answer, &sent);
            return true;
        }
        false
    }

    /// Saves pending changes and waits for the result, until `cap` at the latest: the change
    /// already on its way, then whatever is still pending. A change still unanswered at `cap`
    /// counts as failed and stays pending.
    pub fn save_now(&mut self, cap: Instant) {
        self.wait_for_save(cap);
        self.flush();
        self.wait_for_save(cap);
    }

    fn wait_for_save(&mut self, cap: Instant) {
        if let Some((sending, sent)) = self.saving.take() {
            self.save_answered(sending.wait_until(cap), &sent);
        }
    }

    /// The answer to a change sent when the settings were `sent`.
    fn save_answered(&mut self, answer: Sent, sent: &WallpaperConfig) {
        let kept = self.store.kept_copy.is_some();
        let result = match answer {
            // the wallpaper's settings now, with any edits made since the change left on top
            Some(Ok(reply)) => match serde_json::from_value::<WallpaperConfig>(reply["config"].clone()) {
                Ok(saved) => {
                    let (config, pending) = with_later_edits(sent, &self.store.config, &saved).unwrap_or_else(|e| {
                        // the wallpaper's version shows instead, as with a change read from disk
                        deepfield::log::write_str(deepfield::log::Level::Warn, "settings/app.rs",
                            &format!("this window's later changes don't apply to the settings the wallpaper saved: {e}"));
                        (saved.clone(), false)
                    });
                    self.saved = saved;
                    self.store.config = config;
                    Ok(pending)
                }
                Err(e) => Err(tr!("customize-answer-unreadable", error = &e.to_string())),
            },
            // busy (it answers within PATCH_WAIT), too late or failed: the edits stay pending and
            // are sent again after the backoff
            Some(Err(e)) => Err(e),
            // not running: this window writes the file itself, with the edits made since too
            None => {
                let patch = patch_between(&self.saved, &self.store.config);
                match self.store.patch(&patch) {
                    Ok(_) => {
                        self.saved = self.store.config.clone();
                        Ok(false)
                    }
                    Err(e) => Err(e.reason().to_string()),
                }
            }
        };
        match result {
            Ok(pending) => self.save_succeeded(pending, kept),
            Err(e) => {
                self.save_backoff.failed(Instant::now());
                self.save_error = Some(e);
            }
        }
    }

    fn save_succeeded(&mut self, pending: bool, kept: bool) {
        self.dirty = pending;
        self.save_error = None;
        self.save_backoff.reset();
        if !kept {
            if let Some(note) = self.store.kept_note() {
                self.flash(capitalized(&note));
            }
        }
    }

    /// Writes pending changes as the window closes, trying a few times. The message for the user
    /// when they still can't be saved, since closing would lose them without a word; `stays_open`
    /// when the window then stays open to keep trying.
    fn flush_for_close(&mut self, stays_open: bool) -> Result<(), String> {
        let cap = Instant::now() + CLOSE_WAIT;
        for attempt in 0..CLOSE_ATTEMPTS {
            if attempt > 0 {
                if Instant::now() + CLOSE_RETRY_PAUSE >= cap {
                    break;
                }
                std::thread::sleep(CLOSE_RETRY_PAUSE);
            }
            self.save_now(cap);
            if !self.dirty {
                return Ok(());
            }
        }
        let why = self.save_error.clone().unwrap_or_default();
        Err(supervise::close_failure_text(&self.store.path().display().to_string(), &why, stays_open))
    }

    /// What the stage's caption says and whether it is a problem: a save that isn't working
    /// stays until it does, ahead of the brief notes.
    pub fn caption_note(&self) -> Option<(String, bool)> {
        if let Some(e) = &self.save_error {
            return Some((supervise::save_failure_text(e, self.save_backoff.delay()), true));
        }
        // a failed edit, or a schedule.json that doesn't read
        if let Some(p) = self.schedule.problem() {
            return Some((capitalized(&p), true));
        }
        self.status.as_ref().map(|(m, _)| (m.clone(), false))
    }

    pub fn select_scene(&mut self, kind: SceneKind, cx: &mut Context<Self>) {
        self.edit(cx, |c| c.set_scene(kind));
    }

    fn step_scene(&mut self, step: isize, cx: &mut Context<Self>) {
        let scenes = Self::scenes();
        let Some(i) = scenes.iter().position(|k| *k == self.store.config.scene) else { return };
        let n = scenes.len() as isize;
        self.select_scene(scenes[((i as isize + step + n) % n) as usize], cx);
    }

    fn show(&mut self, section: Section, cx: &mut Context<Self>) {
        self.section = section;
        cx.notify();
    }

    /// Show on Desktop, as the tray menu's: kept in app-state.json, which a running wallpaper
    /// follows. Turned on with no wallpaper running, it starts one, once this window's pending
    /// changes are saved so it starts with the look shown here.
    pub fn set_on_desktop(&mut self, on: bool) -> Result<(), String> {
        self.on_desktop = deepfield::app_state::AppState::update(|s| s.set_on_desktop(on)).wallpaper_enabled;
        // `update` only logs a failed save; read back, so the caption says so
        if deepfield::app_state::AppState::load().wallpaper_enabled != on {
            self.flash(tr!("customize-on-desktop-unsaved", path = &deepfield::app_state::path().display().to_string()));
        }
        if !on || platform::wallpaper_running() {
            return Ok(());
        }
        // the window is frozen meanwhile, so no longer than closing waits
        self.save_now(Instant::now() + CLOSE_WAIT);
        platform::start_wallpaper()?;
        self.wallpaper_running = true;
        self.started_wallpaper = Some(Instant::now());
        Ok(())
    }

    /// `set_on_desktop` from a control: a wallpaper that doesn't start says why in a box, shown
    /// at the end of this effect cycle as the window's other boxes are.
    pub fn switch_on_desktop(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Err(e) = self.set_on_desktop(on) {
            cx.defer(move |_| platform::error_box(&e));
        }
        cx.notify();
    }

    pub fn flash(&mut self, text: impl Into<String>) {
        self.status = Some((text.into(), Instant::now()));
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut changed = false;

        let retired = self.frame.update(cx, |f, _| f.take_retired());
        for image in self.retired.drain(..).chain(retired) {
            let _ = window.drop_image(image);
        }
        while let Ok(out) = self.outputs.try_recv() {
            match out {
                // only the frame's entity is told, so the rest of the window isn't rendered again
                Output::Preview(frame) => self.frame.update(cx, |f, cx| f.show(to_image(frame), cx)),
                Output::Thumbnail { kind, frame, generation } => {
                    // only the newest request for each scene counts
                    if self.thumb_sent.get(&kind).is_some_and(|s| s.2 == generation) {
                        if let Some(old) = self.thumbs.insert(kind, to_image(frame)) {
                            self.retired.push(old);
                        }
                        changed = true;
                    }
                }
                Output::Phone { frame, generation } => {
                    if generation == self.phone.generation {
                        if let Some(old) = self.phone.preview.replace(to_image(frame)) {
                            self.retired.push(old);
                        }
                        changed = true;
                    }
                }
                Output::PresetStill { frame, generation } => {
                    if let Some(p) = self.preset_preview.as_mut().filter(|p| p.generation == generation) {
                        if let Some(old) = p.image.replace(to_image(frame)) {
                            self.retired.push(old);
                        }
                        // the dialog is drawn by the window's root, not this view
                        window.refresh();
                    }
                }
                Output::Progress(p) => {
                    self.phone.progress = Some(p);
                    changed = true;
                }
                Output::Exported(result) => {
                    self.phone_exported(result);
                    changed = true;
                }
                Output::Failed(e) => {
                    // a frame from before would hide why the preview stopped
                    self.frame.update(cx, |f, cx| f.clear(cx));
                    self.preview_error = Some(e.clone());
                    self.render_stopped(e);
                    changed = true;
                }
                Output::Restarted => {
                    // the new renderer has nothing queued: ask for the previews and the
                    // gallery again
                    self.preview_error = None;
                    self.preview_sent = None;
                    self.phone.sent = None;
                    self.thumbs_due = Some(Instant::now());
                    changed = true;
                }
            }
        }

        if self.poll_save() {
            changed = true;
        }
        if self.dirty && self.last_save.elapsed() >= SAVE_INTERVAL {
            self.flush_due();
        }

        // the tray menu, the command line or a text editor may change the file underneath; while
        // a save is failing too, since the file being fixed or replaced is how an unreadable one
        // unblocks
        if self.last_reload_check.elapsed() >= Duration::from_millis(500) {
            self.last_reload_check = Instant::now();
            let pending = self.dirty.then(|| patch_between(&self.saved, &self.store.config));
            // Not while a change is on its way: the wallpaper may have saved it before its answer
            // arrives, and the file would read as a change made outside this window.
            let reloaded = if self.saving.is_some() { Ok(false) } else { self.store.reload_if_changed() };
            match reloaded {
                Ok(true) => {
                    // the wallpaper saving this window's own changes reads back as what was sent
                    let outside = self.store.config != self.saved;
                    self.saved = self.store.config.clone();
                    // edits not saved yet stay, now on top of the file's version
                    match pending.map(|p| apply_patch(&p, &self.store.config)) {
                        Some(Ok((c, _))) => {
                            self.store.config = c;
                            self.save_error = None;
                            self.save_backoff.reset();
                        }
                        // the file's version shows instead
                        Some(Err(e)) => deepfield::log::write_str(deepfield::log::Level::Warn, "settings/app.rs",
                            &format!("this window's unsaved changes don't apply to the settings changed outside it: {e}")),
                        None => {}
                    }
                    if outside {
                        self.thumbs_due = Some(Instant::now());
                        self.flash(text("customize-changed-outside"));
                        changed = true;
                    }
                }
                Ok(false) => {}
                Err(e) => {
                    self.flash(capitalized(&self.store.unreadable_note(&e)));
                    changed = true;
                }
            }
            // the schedule turned on or skipped from the tray menu, or a schedule.json that stops
            // or starts reading (the caption says so)
            let problem = self.schedule.problem();
            if self.schedule.reload_if_changed().is_some() || self.schedule.problem() != problem {
                changed = true;
            }
            // the wallpaper's record of the schedule's switches
            let path = deepfield::schedule::ScheduleState::path();
            let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
            if stamp != self.schedule_state_stamp {
                self.schedule_state_stamp = stamp;
                self.schedule_state = deepfield::schedule::ScheduleState::load_from(&path);
                changed = true;
            }
            // the system's reduce motion, turned on or off while the window is open
            let reduce_motion = platform::reduce_motion();
            if reduce_motion != self.system_reduce_motion {
                self.system_reduce_motion = reduce_motion;
                changed = true;
            }
            let starting = self.started_wallpaper.is_some_and(|t| t.elapsed() < START_GRACE);
            let running = platform::wallpaper_running() || starting;
            if running != self.wallpaper_running {
                self.wallpaper_running = running;
                changed = true;
            }
            // Show on Desktop from the tray menu or the command line
            let on_desktop = deepfield::app_state::AppState::load().wallpaper_enabled;
            if on_desktop != self.on_desktop {
                self.on_desktop = on_desktop;
                changed = true;
            }
            // presets applied from the tray menu
            if self.presets.reload_if_changed() {
                changed = true;
            }
            // the lock screen still's progress, from the wallpaper
            let lock = deepfield::lock_screen::LockState::load();
            if lock != self.lock_state {
                self.lock_state = lock;
                changed = true;
            }
            // Live Earth's place following this PC's location, from the wallpaper
            let location = platform::LocationState::load();
            if location != self.location_state {
                self.location_state = location;
                changed = true;
            }
            // the tray's Save, Import and Export, which need this window's dialogs
            let request = platform::customize_request_path();
            if let Ok(r) = std::fs::read_to_string(&request) {
                let _ = std::fs::remove_file(&request);
                match r.trim() {
                    "save-preset" => self.prompt_save_preset(window, cx),
                    "import-preset" => self.prompt_import_presets(window, cx),
                    "export-preset" => self.prompt_export_preset(None, window, cx),
                    "welcome" => self.open_guide(false, window, cx),
                    // a .deepfield file opened from the file manager
                    other if other.starts_with(OPEN_PRESET) => {
                        let path = std::path::PathBuf::from(&other[OPEN_PRESET.len()..]);
                        self.open_preset_file(path, window, cx);
                    }
                    // the tray's Schedule item, and `deepfield customize --section NAME`
                    other => {
                        if let Some(s) = other.strip_prefix("show-").and_then(|name| {
                            Section::ALL.into_iter().find(|s| s.raw().eq_ignore_ascii_case(name))
                        }) {
                            self.section = s;
                        }
                    }
                }
                changed = true;
            }
        }

        // pause the preview while the window is minimized
        let minimized = platform::is_minimized();
        // the landscape preview isn't on the stage while the phone's is
        let phone = self.section == Section::Phone && self.guide.is_none();
        let pause = minimized || phone;
        if pause != self.paused {
            self.paused = pause;
            let _ = self.jobs.send(Job::Pause(pause));
        }
        if phone {
            let fitted = self.phone_fitted(self.stage_size(window));
            let s = window.scale_factor();
            self.request_phone_preview(((fitted.0 * s).round() as u32, (fitted.1 * s).round() as u32));
        }

        // a new preview request whenever the look or the preview's size changes
        let shown = self.preview_device_size(window);
        // the guide always shows the whole screen
        let actual = self.actual_pixels && self.guide.is_none();
        let reduce_motion = self.system_reduce_motion;
        let want = (self.store.config.clone(), shown, actual, reduce_motion);
        if self.preview_sent.as_ref() != Some(&want) {
            let _ = self.jobs.send(Job::Preview { config: self.store.config.clone(), screen: self.screen, shown, actual,
                                                  reduce_motion });
            self.preview_sent = Some(want);
        }

        if self.thumbs_due.is_some_and(|t| Instant::now() >= t) {
            self.thumbs_due = None;
            changed |= self.request_thumbnails(window);
        }

        // the schedule's status names times relative to today, and Live Earth's says where the
        // sun is now
        let live_earth = self.section == Section::Scene
            && (self.store.config.scene.shows_live_earth() || self.store.config.scene == SceneKind::LiveMoon);
        if self.section == Section::Schedule || live_earth {
            let minute = (deepfield::schedule::now() / 60.0).floor() as i64;
            if minute != self.shown_minute {
                self.shown_minute = minute;
                changed = true;
            }
        }

        if self.status.as_ref().is_some_and(|(_, t)| t.elapsed() > Duration::from_secs(4)) {
            self.status = None;
            changed = true;
        }
        if self.confirm_reset_until.is_some_and(|t| Instant::now() > t) {
            self.confirm_reset_until = None;
            changed = true;
        }
        // The moment's date picker notifies only when its date changes, so while it has the focus
        // (its calendar's paging, its time field's keys) the cached window renders every tick.
        if self.moment.as_ref().is_some_and(|m| m.read(cx).focus_handle(cx).contains_focused(window, cx)) {
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    // MARK: layout (Theme.swift)

    /// The room the stage has inside its padding, never more: at the window's narrowest the
    /// preview, its caption (with the 1:1 picker at its right end) and the gallery shrink to it
    /// rather than slide under the inspector.
    pub fn stage_size(&self, window: &Window) -> (f32, f32) {
        let v = window.viewport_size();
        let w = f32::from(v.width) - theme::INSPECTOR_W - 1.0 - 2.0 * theme::STAGE_PAD_X;
        let h = f32::from(v.height) - 2.0 * theme::STAGE_PAD_Y;
        (w.max(1.0), h.max(1.0))
    }

    /// `size` scaled to fit inside `bx`, keeping its aspect ratio.
    pub fn fit(size: (f32, f32), bx: (f32, f32)) -> (f32, f32) {
        let aspect = size.0 / size.1.max(1.0);
        if aspect >= bx.0 / bx.1 {
            (bx.0, bx.0 / aspect)
        } else {
            (bx.1 * aspect, bx.1)
        }
    }

    fn screen_f(&self) -> (f32, f32) {
        (self.screen.0 as f32, self.screen.1 as f32)
    }

    /// The box a gallery thumbnail fits in, and the column count. A wide screen gives a short
    /// preview, so the gallery takes the leftover height as four larger columns.
    pub fn gallery_box(&self) -> ((f32, f32), usize) {
        if self.guide.is_some() {
            return crate::welcome::GALLERY_BOX;
        }
        if Self::fit(self.screen_f(), theme::PREVIEW_BOX).1 < 340.0 {
            ((162.0, 102.0), 4)
        } else {
            ((128.0, 80.0), 5)
        }
    }

    pub fn thumb_size(&self) -> (f32, f32) {
        let s = Self::fit(self.screen_f(), self.gallery_box().0);
        (s.0.round().max(16.0), s.1.round().max(16.0))
    }

    /// The preview grows with the window: the stage's full width, and as tall as leaves the
    /// caption and one row of the gallery in view.
    pub fn preview_box(&self, window: &Window) -> (f32, f32) {
        if self.guide.is_some() {
            return crate::welcome::PREVIEW_BOX;
        }
        let stage = self.stage_size(window);
        let row = self.gallery_box().0 .1 + 40.0;
        let h = (stage.1 - theme::CAPTION_H - 12.0 - row).max(theme::PREVIEW_BOX.1 * 0.6).min(stage.1);
        (stage.0, h)
    }

    pub fn preview_fitted(&self, window: &Window) -> (f32, f32) {
        let f = Self::fit(self.screen_f(), self.preview_box(window));
        (f.0.floor(), f.1.floor())
    }

    fn preview_device_size(&self, window: &Window) -> (u32, u32) {
        let f = self.preview_fitted(window);
        let s = window.scale_factor();
        ((f.0 * s).round() as u32, (f.1 * s).round() as u32)
    }

    pub fn gallery_columns(&self, window: &Window) -> usize {
        // as many as fit the stage (five at its usual 680 points), at least one
        let ((bw, _), _) = self.gallery_box();
        let width = self.stage_size(window).0;
        (((width + 10.0) / (bw + 10.0)) as usize).max(1)
    }

    pub fn scenes() -> Vec<SceneKind> {
        SceneKind::listed()
    }

    /// The settings the stills start from, without the phone's framing and the computer's own
    /// settings, which they don't show.
    pub(crate) fn still_base(&self) -> WallpaperConfig {
        let mut c = self.store.config.clone();
        c.phone_framing = None;
        c.fps = 24;
        c.lock_screen_still = false;
        c.lock_screen_smooth = false;
        c
    }

    /// The settings a still of `kind` renders with, as SceneThumbnails.swift sets them: one
    /// shaded pixel per point, so shown 1:1 it has the wallpaper's dither look.
    fn thumb_config(base: &WallpaperConfig, kind: SceneKind) -> WallpaperConfig {
        let mut c = base.clone();
        c.set_scene(kind);
        c.pixel_size = 1;
        c
    }

    /// Asks for the stills whose settings changed. True when saved stills were put up meanwhile.
    fn request_thumbnails(&mut self, window: &Window) -> bool {
        let (w, h) = self.thumb_size();
        let s = window.scale_factor();
        let shown = ((w * s).round() as u32, (h * s).round() as u32);
        let cells = (w as u32, h as u32);
        self.thumb_generation += 1;
        // the selected scene first, so the one being edited catches up soonest
        let mut order = Self::scenes();
        if let Some(i) = order.iter().position(|k| *k == self.store.config.scene) {
            let k = order.remove(i);
            order.insert(0, k);
        }
        // Only the stills whose settings changed render again. A scene that draws the real sky
        // shows the time too, so its still renders again once the minute has moved on.
        let base = self.still_base();
        let minute = (deepfield::schedule::now() / 60.0).floor();
        let keys = deepfield::customization::still_keys(&base, &order);
        let dir = deepfield::thumbnail_cache::dir(&deepfield::config_store::cache_dir());
        let mut loaded = false;
        for (kind, mut key) in order.into_iter().zip(keys) {
            if let (true, serde_json::Value::Object(m)) = (kind.draws_real_sky(), &mut key) {
                m.insert("minute".into(), minute.into());
            }
            let sent = self.thumb_sent.get(&kind);
            if sent.is_some_and(|s| s.0 == key && s.1 == shown) {
                continue;
            }
            let hash = deepfield::thumbnail_cache::key(deepfield::cli::version(), &key, cells);
            // Nothing shown yet at this size: the still saved by an earlier window shows at once,
            // and is the final one when nothing it depends on has changed since. A slow GPU
            // otherwise leaves the gallery empty for seconds while every scene bakes.
            if sent.is_none_or(|s| s.1 != shown) {
                if let Some((saved, rgba)) = deepfield::thumbnail_cache::load(&dir, kind, cells) {
                    let frame = crate::render::nearest(&rgba, cells.0, cells.1, shown);
                    if let Some(old) = self.thumbs.insert(kind, to_image(frame)) {
                        self.retired.push(old);
                    }
                    loaded = true;
                    if saved == hash {
                        self.thumb_sent.insert(kind, (key, shown, self.thumb_generation));
                        continue;
                    }
                }
            }
            self.thumb_sent.insert(kind, (key, shown, self.thumb_generation));
            let config = Self::thumb_config(&base, kind);
            let save = (dir.clone(), hash);
            let _ = self.jobs.send(Job::Thumbnail { kind, config, cells, shown, generation: self.thumb_generation, save });
        }
        loaded
    }

    // MARK: rendering

    fn render_stage(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.section == Section::Phone {
            let stage = self.stage_size(window);
            let phone = self.render_phone_stage(stage, cx);
            return div()
                .flex_1()
                .h_full()
                .min_w(px(0.0))
                .bg(theme::stage_bg())
                .px(px(theme::STAGE_PAD_X))
                .py(px(theme::STAGE_PAD_Y))
                .child(phone)
                .into_any_element();
        }
        let bx = self.preview_box(window);
        let fitted = self.preview_fitted(window);
        let preview = div()
            .id("preview")
            .role(Role::Image)
            .aria_label(tr!("customize-preview-label", scene = self.store.config.scene.title()))
            .w(px(fitted.0))
            .h(px(fitted.1))
            .bg(gpui_kit::black())
            .border_1()
            .border_color(theme::white(0.14))
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .child(self.slot.element(fitted.0 - 2.0, fitted.1 - 2.0, 0.0))
            .when_some(self.preview_error.clone(), |d, e| {
                d.child(div().p_4().text_color(theme::secondary()).child(readable(tr!("customize-preview-failed", error = &e.to_string()))))
            });

        let caption_text = match self.caption_note() {
            Some((m, true)) => div().text_color(theme::warning()).child(readable(m)),
            Some((m, false)) => div().text_color(theme::text()).child(readable(m)),
            None => div().text_color(theme::secondary()).child(readable(format!("{} \u{d7} {}", self.screen.0, self.screen.1))),
        };
        let scale_picker = crate::controls::segmented(
            "preview-scale",
            text("customize-preview-scale"),
            vec![(text("customize-preview-fit").into(), !self.actual_pixels), (text("customize-preview-actual").into(), self.actual_pixels)],
            true,
            cx.listener(|this: &mut Settings, i: &usize, _, cx| {
                this.actual_pixels = *i == 1;
                cx.notify();
            }),
        );
        let caption = div()
            .w(px(bx.0))
            .h(px(theme::CAPTION_H))
            .flex()
            .items_center()
            .justify_between()
            .text_size(px(11.0))
            .child(caption_text.overflow_hidden().whitespace_nowrap().text_ellipsis())
            .child(div().w(px(96.0)).child(scale_picker));

        let columns = self.gallery_columns(window);
        let gallery = self.render_gallery(columns, cx);

        div()
            .flex_1()
            .h_full()
            .min_w(px(0.0))
            // a preview wider than a narrow window's stage is cut off at its edge
            .overflow_hidden()
            .bg(theme::stage_bg())
            .px(px(theme::STAGE_PAD_X))
            .py(px(theme::STAGE_PAD_Y))
            .flex()
            .flex_col()
            .child(div().w(px(bx.0)).flex().justify_center().child(preview))
            .child(caption)
            .child(
                div()
                    .id("gallery")
                    .flex_1()
                    .min_h(px(0.0))
                    .mt(px(12.0))
                    .overflow_y_scroll()
                    .child(gallery),
            )
            .into_any_element()
    }

    pub fn render_gallery(&mut self, columns: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let (w, h) = self.thumb_size();
        let selected = self.store.config.scene;
        let scenes: Vec<_> = Self::scenes().into_iter().map(|kind| (kind, self.thumbs.get(&kind).cloned())).collect();
        let count = scenes.len();
        let picked = scenes.iter().position(|(kind, _)| *kind == selected);
        let select = Rc::new(cx.listener(|this: &mut Settings, kind: &SceneKind, _, cx| this.select_scene(*kind, cx)));
        crate::controls::WithWindow::new(move |window, cx| {
            let kinds: Vec<SceneKind> = scenes.iter().map(|(kind, _)| *kind).collect();
            let pick = select.clone();
            let mut keys = crate::controls::KeyGroup::new("scene-list", count, picked, window, cx,
                                                          Rc::new(move |i, window, cx| pick(&kinds[i], window, cx)));
            // the arrow keys move through the grid as it's drawn, and stop at its edges, as in a list
            keys.columns = columns;
            keys.wrap = false;
            // a list of options to a screen reader, each named for its scene (SceneGallery.swift)
            // and described by the blurb its tooltip shows
            let cells = scenes.into_iter().enumerate().map(|(i, (kind, image))| {
                let is_sel = kind == selected;
                let select = select.clone();
                let handle = keys.handle(i);
                let cell = div()
                    .id(SharedString::from(format!("scene-{}", kind.raw())))
                    .role(Role::ListBoxOption)
                    .aria_label(kind.title())
                    .aria_description(kind.blurb())
                    .aria_selected(is_sel)
                    .aria_position_in_set(i + 1)
                    .aria_size_of_set(count)
                    .w(px(w))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .cursor_pointer()
                    .child(crate::controls::focus_ring(
                        div()
                            .w(px(w))
                            .h(px(h))
                            .bg(gpui_kit::black())
                            .overflow_hidden()
                            .when_some(image, |d, i| d.child(img(i).w(px(w)).h(px(h))))
                            .when(is_sel, |d| d.border_2().border_color(theme::accent()))
                            .when(!is_sel, |d| {
                                d.border_1().border_color(theme::white(0.14)).group_hover("thumb", |s| s.border_color(theme::white(0.4)))
                            }),
                        // a second ring inside the thumbnail's border, 2 px in, which the
                        // gallery's scroll view can't clip and which reads apart from the
                        // picked scene's border
                        &handle,
                        0.0,
                        if is_sel { 2.0 } else { 1.0 },
                        -6.0,
                        window,
                    ))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_color(if is_sel { theme::text() } else { theme::secondary() })
                            .when(is_sel, |d| d.font_weight(FontWeight::MEDIUM))
                            .child(kind.title()),
                    )
                    .group("thumb")
                    .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(kind.blurb()).build(window, cx))
                    .on_click(move |_, window, cx| select(&kind, window, cx));
                keys.focusable(cell, i)
            });
            let cells: Vec<_> = cells.collect();
            let mut rows = Vec::new();
            let mut it = cells.into_iter().peekable();
            while it.peek().is_some() {
                let row: Vec<_> = it.by_ref().take(columns).collect();
                rows.push(div().flex().gap(px(10.0)).children(row));
            }
            div()
                .id("scene-list")
                .role(Role::ListBox)
                .aria_label(text("customize-scenes"))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .py(px(2.0))
                .children(rows)
                .into_any_element()
        })
    }

    fn render_inspector(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.section;
        let picker = crate::controls::segmented_tabs(
            "section",
            text("customize-section"),
            Section::ALL.iter().map(|s| (SharedString::from(s.title()), *s == current)).collect(),
            cx.listener(|this: &mut Settings, i: &usize, _, cx| {
                this.section = Section::ALL[*i];
                cx.notify();
            }),
        );
        let body = match self.section {
            Section::Scene => crate::tabs::scene_tab(self, window, cx),
            Section::Sky => crate::tabs::sky_tab(self, window, cx),
            Section::Image => crate::tabs::image_tab(self, window, cx),
            Section::System => crate::tabs::system_tab(self, window, cx),
            Section::Phone => self.phone_tab(window, cx),
            Section::Schedule => crate::schedule_tab::schedule_tab(self, window, cx),
        };
        div()
            .w(px(theme::INSPECTOR_W))
            .flex_none()
            .h_full()
            .bg(theme::inspector_bg())
            .border_l_1()
            .border_color(theme::white(0.08))
            .flex()
            .flex_col()
            .child(div().px(px(20.0)).pt(px(12.0)).child(picker))
            .child(div().px(px(14.0)).pt(px(4.0)).pb(px(4.0)).flex().justify_end().child(self.render_presets_menu(cx)))
            .when_some(self.render_desktop_note(cx), |d, note| d.child(note))
            .child(
                div()
                    .id(SharedString::from(format!("inspector-{:?}", self.section)))
                    .role(Role::TabPanel)
                    .aria_label(self.section.title())
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(div().px(px(20.0)).pt(px(6.0)).pb(px(24.0)).flex().flex_col().gap(px(18.0)).children(body)),
            )
    }
}

impl Settings {
    /// The line above every section while the scene isn't on the desktop, with the button that
    /// puts it there: closing the welcome guide with the X, or Not Now, leaves the desktop off,
    /// and the tray icon that could turn it on is often hidden in the overflow.
    fn render_desktop_note(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (text, label) = desktop_note(self.on_desktop, self.wallpaper_running)?;
        let button = Button::new("desktop-note-on")
            .label(label)
            .small()
            .primary()
            .on_click(cx.listener(|this: &mut Settings, _: &ClickEvent, _, cx| this.switch_on_desktop(true, cx)));
        Some(
            div()
                .id("desktop-note")
                .role(Role::Status)
                .mx(px(20.0))
                .mb(px(6.0))
                .px(px(12.0))
                .py(px(8.0))
                .rounded(px(6.0))
                .bg(theme::group_bg())
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(div().flex_1().text_size(px(12.0)).child(readable(text)))
                .child(button)
                .into_any_element(),
        )
    }
}

/// What the line above the sections says while nothing of Deep Field's is on the desktop, and
/// its button's label: Show on Desktop off, or on with no wallpaper running to show it.
pub fn desktop_note(on_desktop: bool, running: bool) -> Option<(&'static str, &'static str)> {
    match (on_desktop, running) {
        (false, _) => Some((text("customize-not-on-desktop"), text("customize-set-as-wallpaper"))),
        (true, false) => Some((text("customize-not-running"), text("customize-start"))),
        (true, true) => None,
    }
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // the preview's place, if this render shows it, is recorded as it's laid out
        self.slot.clear();
        let root = div()
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &CloseWindow, window, cx| {
                match this.flush_for_close(true) {
                    Ok(()) => window.remove_window(),
                    // A window that can't save stays open, with the reason in its caption. The
                    // box shows at the end of this effect cycle, still inside GPUI's update, so
                    // the ticks that run under it fail and are skipped; the tick carries on once
                    // it is closed.
                    Err(message) => cx.defer(move |_| platform::error_box(&message)),
                }
            }))
            .size_full()
            .flex()
            .flex_row()
            .font_family(platform::fonts().ui)
            .text_size(px(13.0))
            .text_color(theme::text())
            .bg(theme::stage_bg());
        if self.guide.is_some() {
            let guide = self.render_guide(window, cx);
            return root.child(guide);
        }
        let stage = self.render_stage(window, cx);
        let inspector = self.render_inspector(window, cx);
        root.on_action(cx.listener(|this, _: &ShowScene, _, cx| this.show(Section::Scene, cx)))
            .on_action(cx.listener(|this, _: &ShowSky, _, cx| this.show(Section::Sky, cx)))
            .on_action(cx.listener(|this, _: &ShowImage, _, cx| this.show(Section::Image, cx)))
            .on_action(cx.listener(|this, _: &ShowSystem, _, cx| this.show(Section::System, cx)))
            .on_action(cx.listener(|this, _: &ShowPhone, _, cx| this.show(Section::Phone, cx)))
            .on_action(cx.listener(|this, _: &ShowSchedule, _, cx| this.show(Section::Schedule, cx)))
            .on_action(cx.listener(|this, _: &PreviousScene, _, cx| this.step_scene(-1, cx)))
            .on_action(cx.listener(|this, _: &NextScene, _, cx| this.step_scene(1, cx)))
            .child(stage)
            .child(inspector)
    }
}

/// A request to show the preset in a file (`open-preset PATH`), which a second start of this
/// window leaves for the first, as the tray's requests do.
pub const OPEN_PRESET: &str = "open-preset ";

/// A rendered frame as a GPUI image (which keeps BGRA).
fn to_image(frame: Frame) -> Arc<RenderImage> {
    let mut rgba = frame.rgba;
    for px in rgba.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    let buffer = image::RgbaImage::from_raw(frame.width, frame.height, rgba).expect("frame size");
    Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]))
}

#[cfg(test)]
mod tests {
    use super::desktop_note;

    #[test]
    fn the_desktop_note_shows_until_the_scene_is_on_the_desktop() {
        // the guide closed with the X or Not Now, whether or not the wallpaper runs
        assert_eq!(desktop_note(false, true).map(|n| n.1), Some("Set as Wallpaper"));
        assert_eq!(desktop_note(false, false).map(|n| n.1), Some("Set as Wallpaper"));
        // on, but the wallpaper quit or never started
        assert_eq!(desktop_note(true, false).map(|n| n.1), Some("Start"));
        assert_eq!(desktop_note(true, true), None);
    }
}
