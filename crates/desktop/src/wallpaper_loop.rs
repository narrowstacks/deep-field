//! The live wallpaper loop's decisions, without the windows: what a tray click, a command line
//! request, the idle tick's look at the settings files, a new place from the location service,
//! Show on Desktop set elsewhere and the first renderer each change, and what the host must do
//! about it. `WallpaperLoop::step` takes one `Event` and returns the `Effect`s in the order the
//! host carries them out, the shape of `recovery::Recovery::step`, so the host's loop
//! (`crates/windows/src/wallpaper.rs`, `crates/linux/src/wallpaper.rs`) only turns its messages
//! into events and its effects into calls on the tray, the screens and the renderer.
//!
//! The windows, the frames and their pacing, reduce motion, the lock screen still and recovery
//! stay with the host and `frame_loop`; they read the settings this keeps (`store`, `paused`,
//! `on_desktop`) each pass.

use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};

use deepfield_core::config::{SceneKind, WallpaperConfig};
use deepfield_core::config_store::{ConfigStore, PatchError};
use deepfield_core::presets::PresetStore;
use deepfield_core::schedule::{self, LocalCalendar, ScheduleState, ScheduleStore};
use deepfield_core::transition::TransitionStyle;

use crate::control::{self, Request};
use crate::frame_loop::{schedule_switch, ScheduleRun};
use crate::tray_menu::{Problem, TrayAction};

/// What the host's loop hands `WallpaperLoop::step`.
#[derive(Debug)]
pub enum Event {
    /// An item clicked in the tray menu.
    Tray(TrayAction),
    /// A request from the command line or the Customize window; its answer is `Effect::Reply`.
    Request(Request),
    /// The idle tick, once a second: the settings, schedule and preset files edited by another
    /// program, and the schedule's look now.
    FilesTick,
    /// Live Earth's place followed this computer's location: the settings with the new place.
    Located(Box<WallpaperConfig>),
    /// Show on Desktop as the app state file has it now, which the welcome guide's Set as
    /// Wallpaper or the Customize window may have changed.
    DesktopSetElsewhere(bool),
    /// The first renderer started; `guide_due` is whether the welcome guide is still to show.
    RendererStarted { guide_due: bool },
}

/// What the host does for a step, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// The tray's check marks follow the settings and the pause, and the preset check the look.
    UpdateMenu,
    /// The presets were saved, renamed or deleted elsewhere: the Presets submenu is made again.
    RebuildPresets,
    /// The tray's schedule items follow the schedule.
    UpdateSchedule,
    /// A problem of this kind shows on the tray icon, or clears (None).
    Problem(Problem, Option<String>),
    /// Show on Desktop was switched here: saved to the app state, for the next launch and the
    /// Customize window.
    SaveOnDesktop(bool),
    /// Show on Desktop changed: the screens show the scene or the desktop picture, and the tray's
    /// check follows.
    ShowOnDesktop(bool),
    /// The screens fade from `from` into the look now showing, whose scene is `to` (a host
    /// without a renderer yet does nothing: the look shows once it starts).
    Transition { from: Box<WallpaperConfig>, to: SceneKind, seconds: f64, style: TransitionStyle },
    /// The Customize window opens, or comes forward.
    OpenCustomize,
    /// The Customize window opens on one of its dialogs (`tray_menu::customize_request_path`).
    RequestCustomize(&'static str),
    /// A tray item whose work is all the host's own: a file or folder to show, the log level,
    /// the occlusion setting, the diagnostics, the updater.
    Host(TrayAction),
    /// The answer to the request this step took.
    Reply(Value),
    /// The loop ends. `replied`: a reply was just sent, which is given `REPLY_GRACE` to reach
    /// the command before the process ends.
    Quit { replied: bool },
}

/// How long a quit waits after replying, so the reply reaches the command before the process ends.
pub const REPLY_GRACE: Duration = Duration::from_millis(150);

/// The loop's own state: the settings it shows and saves, the presets, the schedule and the last
/// slot it switched to, whether the scene is on the desktop and whether it is paused. `calendar`
/// and `now` are the system's in the app, and fixed ones in tests.
pub struct WallpaperLoop<C: LocalCalendar> {
    pub store: ConfigStore,
    pub presets: PresetStore,
    pub schedules: ScheduleStore,
    pub schedule_state: ScheduleState,
    /// Where `schedule_state` is saved, for the Customize window's status line and the next launch.
    pub schedule_state_path: PathBuf,
    pub on_desktop: bool,
    pub paused: bool,
    /// Whether the first renderer has started. Before it nothing is drawn, so the schedule isn't
    /// run and a patch doesn't fade.
    pub renderer: bool,
    pub calendar: C,
    pub now: fn() -> f64,
}

impl<C: LocalCalendar> WallpaperLoop<C> {
    /// The settings, presets and schedule from their files, with Show on Desktop as the app
    /// state has it.
    pub fn load(on_desktop: bool, calendar: C) -> WallpaperLoop<C> {
        let schedule_state_path = ScheduleState::path();
        WallpaperLoop {
            store: ConfigStore::load(),
            presets: PresetStore::load(),
            schedules: ScheduleStore::load(),
            schedule_state: ScheduleState::load_from(&schedule_state_path),
            schedule_state_path,
            on_desktop,
            paused: false,
            renderer: false,
            calendar,
            now: schedule::now,
        }
    }

    /// What the host does about `event`.
    pub fn step(&mut self, event: Event) -> Vec<Effect> {
        let mut fx = Vec::new();
        match event {
            Event::Tray(action) => self.tray(action, &mut fx),
            Event::Request(request) => self.request(request, &mut fx),
            Event::FilesTick => self.files_tick(&mut fx),
            Event::Located(placed) => self.change_config(|c| *c = *placed, &mut fx),
            Event::DesktopSetElsewhere(on) => {
                if on != self.on_desktop {
                    self.on_desktop = on;
                    fx.push(Effect::ShowOnDesktop(on));
                }
            }
            Event::RendererStarted { guide_due } => {
                self.renderer = true;
                // the guide again, until it is finished or the desktop turned on another way (the
                // tray's Show on Desktop may have been used while the renderer started)
                if guide_due {
                    fx.push(Effect::RequestCustomize("welcome"));
                }
                // the first switch cuts straight over, since nothing is on screen yet
                self.run_schedule(ScheduleRun::FirstLook, &mut fx);
            }
        }
        fx
    }

    fn tray(&mut self, action: TrayAction, fx: &mut Vec<Effect>) {
        match action {
            TrayAction::ToggleWallpaper => {
                self.on_desktop = !self.on_desktop;
                log_info!("Show on Desktop {}", if self.on_desktop { "on" } else { "off" });
                fx.push(Effect::SaveOnDesktop(self.on_desktop));
                fx.push(Effect::ShowOnDesktop(self.on_desktop));
            }
            TrayAction::Customize => fx.push(Effect::OpenCustomize),
            TrayAction::Scene(s) => self.change_config(|c| c.set_scene(s), fx),
            TrayAction::ToggleLockScreen => self.change_config(|c| c.lock_screen_still = !c.lock_screen_still, fx),
            TrayAction::PixelSize(n) => self.change_config(|c| c.pixel_size = n, fx),
            TrayAction::Preset(id) => {
                if let Some(applied) = self.presets.by_id(&id).map(|p| p.applied(&self.store.config)) {
                    self.change_config(|c| *c = applied, fx);
                }
            }
            TrayAction::Request(r) => fx.push(Effect::RequestCustomize(r)),
            TrayAction::ToggleSchedule => {
                if self.schedules.schedule().entries.is_empty() {
                    fx.push(Effect::RequestCustomize("show-schedule"));
                } else {
                    let mut s = self.schedules.schedule().clone();
                    s.enabled = !s.enabled;
                    self.set_schedule(s, fx);
                }
                fx.push(Effect::UpdateSchedule);
            }
            TrayAction::SkipSchedule => {
                if let Some(s) = self.schedules.schedule().skipped((self.now)(), &self.calendar) {
                    self.set_schedule(s, fx);
                }
            }
            TrayAction::TogglePause => self.paused = !self.paused,
            TrayAction::Quit => {
                fx.push(Effect::Quit { replied: false });
                return;
            }
            TrayAction::EditSettings
            | TrayAction::ShowLogs
            | TrayAction::ToggleVerbose
            | TrayAction::ToggleIgnoreOcclusion
            | TrayAction::CopyDiagnostics
            | TrayAction::CheckForUpdates
            | TrayAction::ToggleAutoUpdateCheck
            | TrayAction::OpenUpdate => fx.push(Effect::Host(action)),
        }
        fx.push(Effect::UpdateMenu);
    }

    /// The tray's own edit of the schedule, saved, and run at once when it changed anything.
    fn set_schedule(&mut self, s: schedule::WallpaperSchedule, fx: &mut Vec<Effect>) {
        if let Some(old) = self.schedules.set(s) {
            self.schedule_state.schedule_changed(&old, self.schedules.schedule());
            self.run_schedule(ScheduleRun::Again, fx);
        }
    }

    fn request(&mut self, request: Request, fx: &mut Vec<Effect>) {
        let answer = match request {
            Request::Status => json!({ "paused": self.paused, "onDesktop": self.on_desktop }),
            Request::Config => json!({ "config": self.store.config }),
            Request::Patch { patch, fade, style } => {
                let before = self.store.config.clone();
                let result = self.store.patch(&patch);
                // a patch that doesn't apply is the sender's to report; a failed save is the tray's too
                if !matches!(result, Err(PatchError::Rejected(_))) {
                    self.report_save(result.as_ref().map(|_| ()).map_err(|e| e.reason().to_string()), fx);
                }
                match result {
                    Ok(warnings) => {
                        // without a renderer yet, the change shows once it starts
                        if self.renderer && fade > 0.0 {
                            let style = TransitionStyle::from_raw(&style).unwrap_or(TransitionStyle::Dissolve);
                            fx.push(Effect::Transition {
                                from: Box::new(before), to: self.store.config.scene, seconds: fade, style,
                            });
                        }
                        json!({ "config": self.store.config, "warnings": warnings })
                    }
                    // the sender says it couldn't save, with this as the reason
                    Err(e) => json!({ "error": e.reason() }),
                }
            }
            Request::Pause { paused } => {
                self.paused = paused;
                control::ok()
            }
            Request::Quit => {
                fx.push(Effect::Reply(control::ok()));
                fx.push(Effect::Quit { replied: true });
                return;
            }
        };
        fx.push(Effect::Reply(answer));
        fx.push(Effect::UpdateMenu);
    }

    fn files_tick(&mut self, fx: &mut Vec<Effect>) {
        match self.store.reload_if_changed() {
            Ok(true) => {
                fx.push(Effect::Problem(Problem::Config, self.store.kept_note()));
                fx.push(Effect::UpdateMenu);
            }
            Ok(false) => {}
            Err(e) => fx.push(Effect::Problem(Problem::Config, Some(self.store.unreadable_note(&e)))),
        }
        // the schedule edited in the Customize window
        if let Some(old) = self.schedules.reload_if_changed() {
            self.schedule_state.schedule_changed(&old, self.schedules.schedule());
            fx.push(Effect::UpdateSchedule);
        }
        // a schedule.json that doesn't read, or the tray's own edit that couldn't be saved
        fx.push(Effect::Problem(Problem::Schedule, self.schedules.problem()));
        // Each second, rather than only at the next switch's time: that also catches waking from
        // sleep, a new clock time or time zone, and an edit. A slot switches only once.
        self.run_schedule(ScheduleRun::Again, fx);
        // presets saved, renamed or deleted in the Customize window
        if self.presets.reload_if_changed() {
            fx.push(Effect::RebuildPresets);
        }
    }

    /// Runs the schedule now (`frame_loop::schedule_switch`; nothing before the first renderer,
    /// whose run cuts straight to the entry due): a switch fades into the entry due and is saved,
    /// and the slot is saved for the Customize window's status line and the next launch.
    fn run_schedule(&mut self, run: ScheduleRun, fx: &mut Vec<Effect>) {
        let before = self.schedule_state.clone();
        let switch = schedule_switch(self.schedules.schedule(), &mut self.schedule_state, &self.store.config,
                                     self.presets.presets(), run, self.renderer, (self.now)(), &self.calendar);
        let mut saved = None;
        if let Some(sw) = switch {
            log_info!("schedule: switching to {}", sw.config.scene.raw());
            fx.push(Effect::Transition {
                from: Box::new(self.store.config.clone()), to: sw.config.scene, seconds: sw.seconds, style: sw.style,
            });
            let patch = deepfield_core::keys::patch_between(&self.store.config, &sw.config);
            saved = Some(self.store.patch(&patch).map(|_| ()).map_err(|e| e.reason().to_string()));
        }
        if self.schedule_state != before {
            if let Err(e) = self.schedule_state.save_to(&self.schedule_state_path) {
                log_warn!("couldn't save the schedule state: {e}");
            }
        }
        if let Some(saved) = saved {
            self.report_save(saved, fx);
        }
        fx.push(Effect::UpdateMenu);
    }

    /// The wallpaper's own change to the settings (the tray menu, the location), saved as a patch
    /// like everyone else's: a hand edit to config.json since the last look is read first, and
    /// kept unless the change sets the same setting.
    fn change_config(&mut self, f: impl FnOnce(&mut WallpaperConfig), fx: &mut Vec<Effect>) {
        let mut new = self.store.config.clone();
        f(&mut new);
        let patch = deepfield_core::keys::patch_between(&self.store.config, &new);
        if !patch.is_empty() {
            let saved = self.store.patch(&patch).map(|_| ()).map_err(|e| e.reason().to_string());
            self.report_save(saved, fx);
        }
    }

    /// A failed save of config.json shows on the tray icon until the next one works; after one
    /// that kept an unreadable file aside, where it went stays there for the session.
    fn report_save(&self, saved: Result<(), String>, fx: &mut Vec<Effect>) {
        let note = match saved {
            Ok(()) => self.store.kept_note(),
            Err(e) => Some(format!("couldn't save the settings: {e}")),
        };
        fx.push(Effect::Problem(Problem::Config, note));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use deepfield_core::schedule::{FixedOffset, ScheduleEntry, ScheduleTarget, WallpaperSchedule};

    /// A loop over files in a folder of its own, on a calendar at UTC. It reads the system clock,
    /// as `ScheduleStore::set` does when it anchors a rotation it turns on: a fixed time here
    /// put the first switch an hour-dependent number of slots back, so the tests failed every
    /// other hour.
    fn fresh(name: &str) -> (WallpaperLoop<FixedOffset>, PathBuf) {
        let dir = std::env::temp_dir().join(format!("deepfield-loop-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let lp = WallpaperLoop {
            store: ConfigStore::at(dir.join("config.json")),
            presets: PresetStore::at(dir.join("presets.json")),
            schedules: ScheduleStore::at(dir.join("schedule.json")),
            schedule_state: ScheduleState::default(),
            schedule_state_path: dir.join("schedule-state.json"),
            on_desktop: true,
            paused: false,
            renderer: false,
            calendar: FixedOffset(0.0),
            now: deepfield_core::schedule::now,
        };
        (lp, dir)
    }

    fn scene_entry(kind: SceneKind) -> ScheduleEntry {
        ScheduleEntry::new(ScheduleTarget::Scene { kind })
    }

    /// A rotation from time 0 through Gas Giant then Comet, an hour each, fading over 4 seconds.
    fn rotation(enabled: bool) -> WallpaperSchedule {
        WallpaperSchedule {
            enabled, entries: vec![scene_entry(SceneKind::GasGiant), scene_entry(SceneKind::Comet)], anchor: 0.0,
            fade_seconds: 4.0, ..Default::default()
        }
    }

    fn config_problem(fx: &[Effect]) -> Option<&Option<String>> {
        fx.iter().find_map(|e| match e {
            Effect::Problem(Problem::Config, note) => Some(note),
            _ => None,
        })
    }

    fn transitions(fx: &[Effect]) -> Vec<(SceneKind, f64)> {
        fx.iter().filter_map(|e| match e {
            Effect::Transition { to, seconds, .. } => Some((*to, *seconds)),
            _ => None,
        }).collect()
    }

    #[test]
    fn show_on_desktop_from_the_tray_is_saved_and_shown() {
        let (mut lp, _dir) = fresh("toggle-desktop");
        let fx = lp.step(Event::Tray(TrayAction::ToggleWallpaper));
        assert!(!lp.on_desktop);
        assert_eq!(fx, [Effect::SaveOnDesktop(false), Effect::ShowOnDesktop(false), Effect::UpdateMenu]);
    }

    #[test]
    fn show_on_desktop_set_elsewhere_is_shown_only_when_it_changed() {
        let (mut lp, _dir) = fresh("desktop-elsewhere");
        assert!(lp.step(Event::DesktopSetElsewhere(true)).is_empty());
        // already saved where it was set, so only shown
        assert_eq!(lp.step(Event::DesktopSetElsewhere(false)), [Effect::ShowOnDesktop(false)]);
        assert!(!lp.on_desktop);
    }

    #[test]
    fn a_scene_from_the_tray_is_saved_and_clears_the_settings_problem() {
        let (mut lp, dir) = fresh("tray-scene");
        let fx = lp.step(Event::Tray(TrayAction::Scene(SceneKind::Comet)));
        assert_eq!(lp.store.config.scene, SceneKind::Comet);
        assert_eq!(fx, [Effect::Problem(Problem::Config, None), Effect::UpdateMenu]);
        assert_eq!(ConfigStore::at(dir.join("config.json")).config.scene, SceneKind::Comet);
        // the same scene again changes nothing, so nothing is saved or reported
        assert_eq!(lp.step(Event::Tray(TrayAction::Scene(SceneKind::Comet))), [Effect::UpdateMenu]);
    }

    #[test]
    fn tray_toggles_and_pixel_size_change_the_settings() {
        let (mut lp, _dir) = fresh("tray-settings");
        let still = lp.store.config.lock_screen_still;
        lp.step(Event::Tray(TrayAction::ToggleLockScreen));
        assert_eq!(lp.store.config.lock_screen_still, !still);
        lp.step(Event::Tray(TrayAction::PixelSize(4)));
        assert_eq!(lp.store.config.pixel_size, 4);
        assert_eq!(lp.step(Event::Tray(TrayAction::TogglePause)), [Effect::UpdateMenu]);
        assert!(lp.paused);
    }

    #[test]
    fn a_preset_from_the_tray_applies_and_a_gone_one_does_nothing() {
        let (mut lp, _dir) = fresh("tray-preset");
        let mut look = WallpaperConfig::default();
        look.set_scene(SceneKind::GasGiant);
        let preset = lp.presets.save_current("Giant", &look, None).unwrap();
        let fx = lp.step(Event::Tray(TrayAction::Preset(preset.id.clone())));
        assert_eq!(lp.store.config.scene, SceneKind::GasGiant);
        assert_eq!(config_problem(&fx), Some(&None));
        assert_eq!(lp.step(Event::Tray(TrayAction::Preset("gone".into()))), [Effect::UpdateMenu]);
    }

    #[test]
    fn the_schedule_toggle_opens_customize_until_there_is_a_schedule() {
        let (mut lp, _dir) = fresh("schedule-empty");
        let fx = lp.step(Event::Tray(TrayAction::ToggleSchedule));
        assert_eq!(fx, [Effect::RequestCustomize("show-schedule"), Effect::UpdateSchedule, Effect::UpdateMenu]);
        assert!(!lp.schedules.schedule().enabled);
    }

    #[test]
    fn turning_the_schedule_on_switches_with_a_fade_once_drawing() {
        let (mut lp, dir) = fresh("schedule-on");
        lp.schedules.set(rotation(false));
        lp.renderer = true;
        lp.store.config.set_scene(SceneKind::Comet);
        let fx = lp.step(Event::Tray(TrayAction::ToggleSchedule));
        assert!(lp.schedules.schedule().enabled);
        assert_eq!(transitions(&fx), [(SceneKind::GasGiant, 4.0)]);
        assert_eq!(lp.store.config.scene, SceneKind::GasGiant);
        assert!(fx.ends_with(&[Effect::UpdateMenu, Effect::UpdateSchedule, Effect::UpdateMenu]));
        // the slot it switched for is saved, for the next launch
        assert!(ScheduleState::load_from(&dir.join("schedule-state.json")).last_slot.is_some());
        // turned off again, nothing switches
        let fx = lp.step(Event::Tray(TrayAction::ToggleSchedule));
        assert!(!lp.schedules.schedule().enabled);
        assert!(transitions(&fx).is_empty());
    }

    #[test]
    fn skipping_moves_the_rotation_on_to_the_next_entry() {
        let (mut lp, _dir) = fresh("schedule-skip");
        lp.schedules.set(rotation(true));
        lp.renderer = true;
        lp.step(Event::FilesTick);
        assert_eq!(lp.store.config.scene, SceneKind::GasGiant);
        let fx = lp.step(Event::Tray(TrayAction::SkipSchedule));
        assert_eq!(transitions(&fx), [(SceneKind::Comet, 4.0)]);
        assert_eq!(lp.store.config.scene, SceneKind::Comet);
    }

    #[test]
    fn nothing_is_scheduled_before_the_first_renderer_which_cuts_straight_in() {
        let (mut lp, _dir) = fresh("schedule-first");
        lp.schedules.set(rotation(true));
        lp.store.config.set_scene(SceneKind::Comet);
        let fx = lp.step(Event::FilesTick);
        assert!(transitions(&fx).is_empty());
        assert_eq!(lp.store.config.scene, SceneKind::Comet);
        let fx = lp.step(Event::RendererStarted { guide_due: true });
        assert_eq!(fx[0], Effect::RequestCustomize("welcome"));
        assert_eq!(transitions(&fx), [(SceneKind::GasGiant, 0.0)]);
        // a slot switches once
        assert!(transitions(&lp.step(Event::FilesTick)).is_empty());
    }

    #[test]
    fn the_guide_shows_with_the_first_renderer_only_while_due() {
        let (mut lp, _dir) = fresh("guide");
        let fx = lp.step(Event::RendererStarted { guide_due: false });
        assert_eq!(fx, [Effect::UpdateMenu]);
        assert!(lp.renderer);
    }

    #[test]
    fn host_items_go_to_the_host_and_quit_ends_the_loop() {
        let (mut lp, _dir) = fresh("host-items");
        for action in [TrayAction::EditSettings, TrayAction::ShowLogs, TrayAction::ToggleVerbose,
                       TrayAction::ToggleIgnoreOcclusion, TrayAction::CopyDiagnostics, TrayAction::CheckForUpdates,
                       TrayAction::ToggleAutoUpdateCheck, TrayAction::OpenUpdate] {
            assert_eq!(lp.step(Event::Tray(action.clone())), [Effect::Host(action), Effect::UpdateMenu]);
        }
        assert_eq!(lp.step(Event::Tray(TrayAction::Customize)), [Effect::OpenCustomize, Effect::UpdateMenu]);
        assert_eq!(lp.step(Event::Tray(TrayAction::Request("import"))),
                   [Effect::RequestCustomize("import"), Effect::UpdateMenu]);
        assert_eq!(lp.step(Event::Tray(TrayAction::Quit)), [Effect::Quit { replied: false }]);
    }

    #[test]
    fn status_config_and_pause_requests_are_answered() {
        let (mut lp, _dir) = fresh("requests");
        let fx = lp.step(Event::Request(Request::Status));
        assert_eq!(fx, [Effect::Reply(json!({ "paused": false, "onDesktop": true })), Effect::UpdateMenu]);
        let fx = lp.step(Event::Request(Request::Pause { paused: true }));
        assert_eq!(fx, [Effect::Reply(control::ok()), Effect::UpdateMenu]);
        assert!(lp.paused);
        let fx = lp.step(Event::Request(Request::Config));
        assert_eq!(fx[0], Effect::Reply(json!({ "config": lp.store.config })));
    }

    #[test]
    fn a_quit_request_is_answered_before_the_loop_ends() {
        let (mut lp, _dir) = fresh("quit-request");
        assert_eq!(lp.step(Event::Request(Request::Quit)), [Effect::Reply(control::ok()), Effect::Quit { replied: true }]);
    }

    #[test]
    fn a_patch_fades_only_with_a_renderer_and_a_fade() {
        let (mut lp, _dir) = fresh("patch");
        let patch = |scene: SceneKind| {
            let mut new = WallpaperConfig::default();
            new.set_scene(scene);
            deepfield_core::keys::patch_between(&WallpaperConfig::default(), &new)
        };
        let fx = lp.step(Event::Request(Request::Patch { patch: patch(SceneKind::Comet), fade: 2.0, style: "dissolve".into() }));
        assert!(transitions(&fx).is_empty());
        assert_eq!(lp.store.config.scene, SceneKind::Comet);
        assert_eq!(config_problem(&fx), Some(&None));
        assert!(matches!(&fx[1], Effect::Reply(v) if v.get("config").is_some() && v.get("warnings").is_some()));

        lp.renderer = true;
        let fx = lp.step(Event::Request(Request::Patch { patch: patch(SceneKind::GasGiant), fade: 2.0, style: "nonsense".into() }));
        match &fx[1] {
            Effect::Transition { from, to, seconds, style } => {
                assert_eq!((from.scene, *to, *seconds, *style), (SceneKind::Comet, SceneKind::GasGiant, 2.0, TransitionStyle::Dissolve));
            }
            other => panic!("{other:?}"),
        }
        let fx = lp.step(Event::Request(Request::Patch { patch: patch(SceneKind::Comet), fade: 0.0, style: String::new() }));
        assert!(transitions(&fx).is_empty());
    }

    #[test]
    fn a_rejected_patch_is_the_senders_to_report_not_the_trays() {
        let (mut lp, _dir) = fresh("patch-rejected");
        let mut bad = deepfield_core::keys::Patch::new();
        bad.insert("scene".into(), json!(12));
        let fx = lp.step(Event::Request(Request::Patch { patch: bad, fade: 0.0, style: String::new() }));
        assert_eq!(config_problem(&fx), None);
        assert!(matches!(&fx[0], Effect::Reply(v) if v.get("error").is_some()));
    }

    #[test]
    fn a_settings_file_edited_by_hand_is_picked_up_and_an_unreadable_one_reported() {
        let (mut lp, dir) = fresh("files-tick");
        let mut other = ConfigStore::at(dir.join("config.json"));
        other.config.set_scene(SceneKind::Comet);
        other.save().unwrap();
        let fx = lp.step(Event::FilesTick);
        assert_eq!(lp.store.config.scene, SceneKind::Comet);
        assert_eq!(&fx[..2], [Effect::Problem(Problem::Config, None), Effect::UpdateMenu]);
        assert!(fx.contains(&Effect::Problem(Problem::Schedule, None)));

        std::fs::write(dir.join("config.json"), "{ not json").unwrap();
        let fx = lp.step(Event::FilesTick);
        assert!(matches!(config_problem(&fx), Some(Some(_))), "{fx:?}");
        assert_eq!(lp.store.config.scene, SceneKind::Comet);
    }

    #[test]
    fn a_schedule_edited_elsewhere_updates_the_tray_and_presets_rebuild_the_submenu() {
        let (mut lp, dir) = fresh("files-schedule");
        ScheduleStore::at(dir.join("schedule.json")).set(rotation(false));
        let fx = lp.step(Event::FilesTick);
        assert!(fx.contains(&Effect::UpdateSchedule));
        assert!(!fx.contains(&Effect::RebuildPresets));
        PresetStore::at(dir.join("presets.json")).save_current("Saved", &WallpaperConfig::default(), None).unwrap();
        assert!(lp.step(Event::FilesTick).contains(&Effect::RebuildPresets));
    }

    #[test]
    fn a_new_place_is_saved_as_the_wallpapers_own_change() {
        let (mut lp, _dir) = fresh("located");
        let mut placed = lp.store.config.clone();
        placed.set_scene(SceneKind::Comet);
        assert_eq!(lp.step(Event::Located(Box::new(placed))), [Effect::Problem(Problem::Config, None)]);
        assert_eq!(lp.store.config.scene, SceneKind::Comet);
        let same = lp.store.config.clone();
        assert!(lp.step(Event::Located(Box::new(same))).is_empty());
    }
}
