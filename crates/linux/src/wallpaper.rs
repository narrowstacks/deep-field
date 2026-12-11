//! The live wallpaper's loop on Linux, after Windows' `wallpaper::run`: the X events, the tray,
//! the command line's socket, the settings files, the schedule and the frames. What each screen
//! draws and when, transitions, pacing and the pause policy are `deepfield_desktop::frame_loop`'s;
//! the windows are `super::screens`'s.
//!
//! The loop waits in `poll` on the X connection and a wake socket (the tray, the command line),
//! with the next frame's time as the timeout.

use std::rc::Rc;
use std::time::{Duration, Instant};

use x11rb::protocol::Event;

use deepfield_desktop::frame_loop::{
    desktop_clock, frame_interval, gpu_name, idle_wait, make_renderer, next_frame, software_note,
    start_transition, FrameGaps, PausedLook, ScheduleRun, COVER_CHECK, IDLE_TICK,
};
use deepfield_desktop::supervise::{bug_note, last_run_note};
use deepfield_desktop::tray_menu::{Problem, TrayAction};
use deepfield_desktop::unclean_exit;

use crate::config::WallpaperConfig;
use crate::config_store::{ConfigStore, PatchError};
use crate::events::EventSchedule;
use crate::presets::PresetStore;
use crate::renderer::Renderer;
use crate::schedule::{self, ScheduleState, ScheduleStore, SystemCalendar};
use deepfield_core::motion::Motion;
use crate::transition::TransitionStyle;

use super::control::{Request, Server};
use super::screens::Screens;
use super::tray::Tray;
use super::update::Updates;
use super::x11::Display;
use super::{InstanceLock, WALLPAPER_LOCK};

pub fn run() -> Result<(), String> {
    // Opening it again while it runs opens Customize, as reopening the Mac app does.
    let Some(_lock) = InstanceLock::claim(WALLPAPER_LOCK) else {
        super::open_customize();
        return Ok(());
    };
    let launched = Instant::now();
    let started = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (running, last_run) = unclean_exit::Running::begin(
        unclean_exit::path(),
        &format!("Deep Field {} started at {started} (Unix time), process {}", deepfield_desktop::version(), std::process::id()),
    );
    let crashed_last_time = last_run.as_ref().is_some_and(|l| l.crashed);
    if let Some(last) = &last_run {
        log_warn!("the last run ended without quitting: {}", last.text);
    }
    let (wake, woken) = super::waker().map_err(|e| format!("couldn't make the loop's wake socket: {e}"))?;
    // the socket goes up first, so a command sent while the renderer starts waits for its answer
    let control = Server::start(wake.clone());
    if crate::app_state::is_first_launch() {
        if let Err(e) = crate::app_state::AppState::first_launch().save() {
            log_error!("couldn't save the app state: {e}");
        }
    }
    let mut on_desktop = crate::app_state::AppState::load().wallpaper_enabled;
    let mut app_state = crate::app_state::Watcher::new();
    let display = Rc::new(Display::connect()?);
    super::visibility::watch_lock();
    quit_on_signals(wake.clone());
    let mut store = ConfigStore::load();
    let tray = Tray::start(&store.config, wake.clone());
    let mut updates = Updates::new(wake.clone());
    tray.set_problem(Problem::LastRun, last_run_note(crashed_last_time, launched.elapsed()));
    if let Some(e) = &store.unreadable {
        tray.set_problem(Problem::Config, Some(&store.unreadable_note(e)));
    }
    let mut presets = PresetStore::load();
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
    let events = EventSchedule::new(seed);
    let mut r: Option<Renderer> = None;
    let mut screens = Screens::new(display.clone());
    tray.update_desktop(on_desktop);
    tray.update(&store.config, false);
    tray.update_presets(&presets, &store.config);
    let mut lock_screen = crate::lock_screen::LockScreenStill::start(&store.config, super::lock_screen::GnomeLockScreen);
    let mut schedules = ScheduleStore::load();
    let mut sched_state = ScheduleState::load_from(&ScheduleState::path());
    tray.update_schedule(schedules.schedule());
    tray.set_problem(Problem::Schedule, schedules.problem().as_deref());
    let mut paused = false;
    // the system's reduce motion setting, read again each idle tick, and how the screens last drew for it
    let mut shown_motion = Motion::FULL;
    let mut system_reduce_motion = crate::host::reduce_motion();
    let mut next = Instant::now();
    let mut last_config_check = Instant::now();
    let mut demos = crate::demo::DemoWatcher::default();
    let mut fastest_display = display.refresh_rates().into_iter().max().unwrap_or(60);
    let mut last_cover_check = Instant::now() - COVER_CHECK;
    let mut desktop_was_hidden = false;
    let mut drawing = true;
    let mut woke_in_wait = false;
    let mut paused_look = PausedLook::new(&store.config);
    let (mut wakeups, mut frames, mut wakeup_log) = (0u32, 0u32, Instant::now());
    let mut frame_gaps = FrameGaps::default();

    'run: loop {
        let mut woke = woke_in_wait;
        // X events: displays changing, our windows lost or exposed
        while let Some(event) = display.poll_event() {
            woke = true;
            match event {
                Event::RandrScreenChangeNotify(_) | Event::RandrNotify(_) => screens.displays_changed(Instant::now()),
                Event::ConfigureNotify(e) if e.window == display.root => screens.displays_changed(Instant::now()),
                Event::DestroyNotify(e) => screens.window_gone(e.window),
                Event::Expose(e) if e.count == 0 => screens.exposed(e.window),
                _ => {}
            }
        }
        if QUIT.load(std::sync::atomic::Ordering::SeqCst) {
            log_info!("asked to stop by a signal");
            break 'run;
        }
        if screens.settled(Instant::now()) {
            fastest_display = display.refresh_rates().into_iter().max().unwrap_or(60);
            woke = true;
        }
        while let Some(action) = tray.poll() {
            match action {
                TrayAction::ToggleWallpaper => {
                    on_desktop = !on_desktop;
                    log_info!("Show on Desktop {}", if on_desktop { "on" } else { "off" });
                    crate::app_state::AppState::update(|s| s.set_on_desktop(on_desktop));
                    screens.set_on_desktop(on_desktop);
                    tray.update_desktop(on_desktop);
                }
                TrayAction::Customize => super::open_customize(),
                TrayAction::Scene(s) => change_config(&tray, &mut store, |c| c.set_scene(s)),
                TrayAction::ToggleLockScreen => change_config(&tray, &mut store, |c| c.lock_screen_still = !c.lock_screen_still),
                TrayAction::PixelSize(n) => change_config(&tray, &mut store, |c| c.pixel_size = n),
                TrayAction::Preset(id) => {
                    if let Some(p) = presets.by_id(&id) {
                        change_config(&tray, &mut store, |c| *c = p.applied(c));
                    }
                }
                TrayAction::Request(req) => super::request_customize(req),
                TrayAction::ToggleSchedule => {
                    if schedules.schedule().entries.is_empty() {
                        super::request_customize("show-schedule");
                    } else {
                        let mut s = schedules.schedule().clone();
                        s.enabled = !s.enabled;
                        if let Some(old) = schedules.set(s) {
                            sched_state.schedule_changed(&old, schedules.schedule());
                            run_schedule(&schedules, &mut sched_state, &mut store, &presets, &mut screens, r.as_ref(),
                                         ScheduleRun::Again, &tray, paused);
                        }
                    }
                    tray.update_schedule(schedules.schedule());
                }
                TrayAction::SkipSchedule => {
                    if let Some(s) = schedules.schedule().skipped(schedule::now(), &SystemCalendar) {
                        if let Some(old) = schedules.set(s) {
                            sched_state.schedule_changed(&old, schedules.schedule());
                            run_schedule(&schedules, &mut sched_state, &mut store, &presets, &mut screens, r.as_ref(),
                                         ScheduleRun::Again, &tray, paused);
                        }
                    }
                }
                TrayAction::TogglePause => paused = !paused,
                TrayAction::EditSettings => super::open(store.path()),
                TrayAction::ShowLogs => match crate::log::path() {
                    Some(p) => super::reveal(&p),
                    None => super::error_box("Deep Field has no log file this run."),
                },
                TrayAction::ToggleVerbose => {
                    let on = !crate::log::verbose();
                    crate::log::set_verbose(on);
                    crate::app_state::AppState::update(|s| s.verbose_logging = on);
                    tray.update_verbose(on);
                }
                TrayAction::ToggleIgnoreOcclusion => {
                    super::visibility::set_ignore_occlusion(!super::visibility::ignore_occlusion());
                    tray.update_ignore_occlusion();
                    last_cover_check = Instant::now() - COVER_CHECK;
                }
                TrayAction::CheckForUpdates => updates.check_now(),
                TrayAction::ToggleAutoUpdateCheck => {
                    let on = !Updates::automatic();
                    Updates::set_automatic(on);
                    tray.update_auto_update(on);
                }
                TrayAction::OpenUpdate => {
                    if let Some(v) = Updates::remembered() {
                        super::update::open_release(&v);
                    }
                }
                // not in the Linux menu
                TrayAction::CopyDiagnostics => {}
                TrayAction::Quit => break 'run,
            }
            tray.update(&store.config, paused);
            tray.update_presets(&presets, &store.config);
        }
        if let Some(available) = updates.poll() {
            tray.update_available(available);
        }
        if let Some(up) = control.pipe_change() {
            tray.set_problem(Problem::Pipe, (!up).then_some(deepfield_desktop::tray_menu::PIPE_NOTE));
        }
        while let Some((request, reply)) = control.try_next() {
            let answer = match request {
                Request::Status => serde_json::json!({ "paused": paused, "onDesktop": on_desktop }),
                Request::Config => serde_json::json!({ "config": store.config }),
                Request::Patch { patch, fade, style } => {
                    let before = store.config.clone();
                    let result = store.patch(&patch);
                    if !matches!(result, Err(PatchError::Rejected(_))) {
                        report_save(&tray, &store, result.as_ref().map(|_| ()).map_err(|e| e.reason().to_string()));
                    }
                    match result {
                        Ok(warnings) => {
                            if let Some(r) = r.as_ref().filter(|_| fade > 0.0) {
                                let style = TransitionStyle::from_raw(&style).unwrap_or(TransitionStyle::Dissolve);
                                start_transition(screens.panes(), r, &before, store.config.scene, fade, style);
                            }
                            serde_json::json!({ "config": store.config, "warnings": warnings })
                        }
                        Err(e) => serde_json::json!({ "error": e.reason() }),
                    }
                }
                Request::Pause { paused: p } => {
                    paused = p;
                    super::control::ok()
                }
                Request::Quit => {
                    reply.send(super::control::ok());
                    std::thread::sleep(Duration::from_millis(150));
                    break 'run;
                }
            };
            reply.send(answer);
            tray.update(&store.config, paused);
            tray.update_presets(&presets, &store.config);
        }
        if last_config_check.elapsed() >= IDLE_TICK {
            last_config_check = Instant::now();
            system_reduce_motion = crate::host::reduce_motion();
            match store.reload_if_changed() {
                Ok(true) => {
                    tray.set_problem(Problem::Config, store.kept_note().as_deref());
                    tray.update(&store.config, paused);
                    tray.update_presets(&presets, &store.config);
                }
                Ok(false) => {}
                Err(e) => tray.set_problem(Problem::Config, Some(&store.unreadable_note(&e))),
            }
            if let Some(old) = schedules.reload_if_changed() {
                sched_state.schedule_changed(&old, schedules.schedule());
                tray.update_schedule(schedules.schedule());
            }
            tray.set_problem(Problem::Schedule, schedules.problem().as_deref());
            run_schedule(&schedules, &mut sched_state, &mut store, &presets, &mut screens, r.as_ref(), ScheduleRun::Again,
                         &tray, paused);
            if presets.reload_if_changed() {
                tray.update_presets(&presets, &store.config);
            }
            lock_screen.config_changed(&store.config);
            updates.tick();
            if r.as_ref().is_some_and(|r| !lock_screen.tick(r, &store.config, screens.primary_size())) {
                screens.gpu_failed();
            }
            // the welcome guide's Set as Wallpaper, or Show on Desktop in Customize
            if let Some(s) = app_state.poll() {
                if s.wallpaper_enabled != on_desktop {
                    on_desktop = s.wallpaper_enabled;
                    screens.set_on_desktop(on_desktop);
                    tray.update_desktop(on_desktop);
                }
            }
        }

        let tick = screens.tick(Instant::now(), r.as_ref(), on_desktop, &store.config);
        if tick.make_renderer {
            match make_renderer(r.as_ref(), &store) {
                Ok(fresh) => {
                    let first = r.is_none();
                    let r = r.insert(fresh);
                    log_info!("drawing on {}", gpu_name(r));
                    tray.set_problem(Problem::Gpu, software_note(r));
                    screens.renderer_made(r, on_desktop, first);
                    if first {
                        crate::demo::record_wallpaper_clock(r.elapsed());
                        if crate::app_state::AppState::load().guide_due() {
                            super::request_customize("welcome");
                        }
                        run_schedule(&schedules, &mut sched_state, &mut store, &presets, &mut screens, Some(r),
                                     ScheduleRun::FirstLook, &tray, paused);
                    }
                }
                Err(e) => {
                    log_warn!("no GPU yet ({e}); trying again in {:?}", screens.renderer_delay());
                    tray.set_problem(Problem::Gpu, Some(&format!("{} (see the log)", deepfield_render::no_gpu::headline(&e))));
                }
            }
        }
        tray.set_problem(Problem::Wallpaper, screens.note(r.is_some()).as_deref());
        let stopped = deepfield_desktop::supervise::stopped();
        tray.set_problem(Problem::Bug, bug_note(tick.bug_stopped, &stopped).as_deref());
        tray.set_problem(Problem::LastRun, last_run_note(crashed_last_time, launched.elapsed()));
        // reduced motion as the config meets it: the renderer's clock and calm follow it, and Show
        // a Still holds the frame as a pause does, without being the user's pause
        let motion = Motion::effective(&store.config, system_reduce_motion);
        if let Some(r) = &r {
            r.set_motion(motion);
        }
        // a change draws once, so a still taken up mid-twinkle is drawn again calmed
        if motion != shown_motion {
            shown_motion = motion;
            screens.redraw();
        }
        let held = paused || motion.still;

        if woke && !drawing {
            next = Instant::now();
        }
        let now = Instant::now();
        if now >= next {
            let hidden = super::visibility::desktop_hidden();
            if last_cover_check.elapsed() >= COVER_CHECK {
                last_cover_check = Instant::now();
                screens.cover_check(Instant::now(), on_desktop);
                if hidden != desktop_was_hidden {
                    log_debug!("{} drawing (screen locked: {hidden})", if hidden { "stop" } else { "resume" });
                }
                desktop_was_hidden = hidden;
            }
            let shows = !hidden && screens.any_uncovered();
            if let Some(r) = &r {
                desktop_clock(|k| k.seen(r.elapsed(), shows, hidden));
            }
            if paused_look.changed(held, &store.config) {
                screens.redraw();
            }
            let draw_on = r.as_ref().filter(|_| !hidden && screens.wants_frame(held));
            drawing = draw_on.is_some();
            if let Some(r) = draw_on {
                next = next_frame(next, now, frame_interval(store.config.fps, fastest_display, r.software()));
                demos.poll(r.elapsed());
                let demo = demos.demo(r.elapsed());
                let pass = screens.draw_pass(r, &store, &events, r.elapsed(), &demo, held, None);
                frames += pass.frames;
                if pass.frames > 0 {
                    frame_gaps.presented(Instant::now());
                }
            } else {
                frame_gaps.stopped();
                next = now + idle_wait(hidden, held, screens.len());
            }
        }
        display.flush();
        let now = Instant::now();
        let mut wait = next.saturating_duration_since(now);
        if let Some(settle) = screens.settle_wait(now) {
            wait = wait.min(settle);
        }
        woke_in_wait = wait_for(&display, &woken, wait);
        wakeups += 1;
        if wakeup_log.elapsed() >= Duration::from_secs(1) {
            let gaps = frame_gaps.take().map(|g| format!(", gaps {g}")).unwrap_or_default();
            log_debug!("loop: {wakeups} wakeups, {frames} frames in the last second{gaps} (drawing: {drawing})");
            (wakeups, frames, wakeup_log) = (0, 0, Instant::now());
        }
    }
    drop(screens);
    drop(tray);
    drop(control);
    // the record of this run goes: it ended by quitting
    drop(running);
    log_info!("quit");
    Ok(())
}

/// Waits up to `wait` for an X event or a wake; whether one came.
fn wait_for(display: &Display, woken: &super::WakeReceiver, wait: Duration) -> bool {
    let mut fds = [
        libc::pollfd { fd: display.fd(), events: libc::POLLIN, revents: 0 },
        libc::pollfd { fd: woken.fd(), events: libc::POLLIN, revents: 0 },
    ];
    // rounded up, so a frame a fraction of a millisecond away isn't a busy loop of zero timeouts
    let millis = wait.as_micros().div_ceil(1000).min(i32::MAX as u128) as i32;
    let n = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, millis) };
    let woke = woken.drain();
    n > 0 && (woke || fds[0].revents != 0)
}

static QUIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// SIGTERM (logging out, `kill`) and SIGINT (Ctrl+C in a terminal) end the loop as Quit does, so
/// the unclean-exit record is removed and the tray icon taken down. The handler only sets a flag
/// and writes to the wake socket, both safe in a signal handler.
fn quit_on_signals(wake: super::Waker) {
    static WAKE_FD: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
    extern "C" fn on_signal(_: libc::c_int) {
        QUIT.store(true, std::sync::atomic::Ordering::SeqCst);
        let fd = WAKE_FD.load(std::sync::atomic::Ordering::SeqCst);
        if fd >= 0 {
            unsafe {
                libc::write(fd, [1u8].as_ptr().cast(), 1);
            }
        }
    }
    WAKE_FD.store(wake.raw_fd(), std::sync::atomic::Ordering::SeqCst);
    // the stream stays open for the life of the process
    std::mem::forget(wake);
    unsafe {
        libc::signal(libc::SIGTERM, on_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGINT, on_signal as *const () as libc::sighandler_t);
    }
}

/// The wallpaper's own change to the settings (the tray menu), saved as a patch like everyone
/// else's.
fn change_config(tray: &Tray, store: &mut ConfigStore, f: impl FnOnce(&mut WallpaperConfig)) {
    let mut new = store.config.clone();
    f(&mut new);
    let patch = deepfield_core::keys::patch_between(&store.config, &new);
    if !patch.is_empty() {
        let saved = store.patch(&patch).map(|_| ()).map_err(|e| e.reason().to_string());
        report_save(tray, store, saved);
    }
}

fn report_save(tray: &Tray, store: &ConfigStore, saved: Result<(), String>) {
    match saved {
        Ok(()) => tray.set_problem(Problem::Config, store.kept_note().as_deref()),
        Err(e) => tray.set_problem(Problem::Config, Some(&format!("couldn't save the settings: {e}"))),
    }
}

/// Runs the schedule now on the system's calendar (`frame_loop::run_schedule`; nothing before the
/// first renderer, whose run cuts straight to the entry due), and shows the result on the tray: the
/// look it switched to, or a settings save that failed.
#[allow(clippy::too_many_arguments)]
fn run_schedule(schedules: &ScheduleStore, state: &mut ScheduleState, store: &mut ConfigStore, presets: &PresetStore,
                screens: &mut Screens, r: Option<&Renderer>, run: ScheduleRun, tray: &Tray, paused: bool) {
    let saved = deepfield_desktop::frame_loop::run_schedule(schedules, state, store, presets, screens.panes(), r, run,
                                                            &SystemCalendar);
    if let Some(saved) = saved {
        report_save(tray, store, saved);
    }
    tray.update(&store.config, paused);
    tray.update_presets(presets, &store.config);
}

/// `deepfield quit`: asks a running copy to stop. False when none is running.
pub fn quit_running() -> bool {
    matches!(super::control::send(&Request::Quit), Some(Ok(_)))
}
