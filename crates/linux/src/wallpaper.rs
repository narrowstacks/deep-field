//! The live wallpaper's loop on Linux, after Windows' `wallpaper::run`: the display server's
//! events (X11 or Wayland, `super::backend`), the tray,
//! the command line's socket, the settings files, the schedule and the frames. What a tray click,
//! a request or a settings file changing does is `deepfield_desktop::wallpaper_loop`'s, and this
//! carries out its effects; what each screen draws and when, transitions, pacing and the pause
//! policy are `deepfield_desktop::frame_loop`'s; the surfaces are `super::screens`'s.
//!
//! The loop waits in `poll` on the display server's connection and a wake socket (the tray, the
//! command line), with the next frame's time as the timeout.

use std::rc::Rc;
use std::time::{Duration, Instant};

use deepfield_desktop::frame_loop::{
    desktop_clock, frame_interval, gpu_name, idle_wait, make_renderer, next_frame, software_note,
    start_transition, FrameGaps, PausedLook, COVER_CHECK, IDLE_TICK,
};
use deepfield_desktop::supervise::{bug_note, last_run_note};
use deepfield_desktop::tray_menu::{Problem, TrayAction};
use deepfield_desktop::unclean_exit;
use deepfield_desktop::wallpaper_loop::{Effect, Event as Step, WallpaperLoop, REPLY_GRACE};

use crate::events::EventSchedule;
use crate::renderer::Renderer;
use crate::schedule::SystemCalendar;
use deepfield_core::motion::Motion;

use super::control::{Reply, Request, Server};
use super::screens::Screens;
use super::tray::Tray;
use super::update::Updates;
use super::backend::Backend;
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
    let on_desktop = crate::app_state::AppState::load().wallpaper_enabled;
    let mut app_state = crate::app_state::Watcher::new();
    let backend = Rc::new(Backend::connect(&wake)?);
    super::visibility::watch_lock();
    super::power::watch();
    quit_on_signals(wake.clone());
    let mut lp = WallpaperLoop::load(on_desktop, SystemCalendar);
    // with the Plasma plugin, selecting it is what makes its displays ask for frames
    backend.set_on_desktop(lp.on_desktop);
    let tray = Tray::start(&lp.store.config, wake.clone());
    let mut updates = Updates::new(wake.clone());
    tray.set_problem(Problem::LastRun, last_run_note(crashed_last_time, launched.elapsed()));
    if let Some(e) = &lp.store.unreadable {
        tray.set_problem(Problem::Config, Some(&lp.store.unreadable_note(e)));
    }
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
    let events = EventSchedule::new(seed);
    let mut r: Option<Renderer> = None;
    let mut screens = Screens::new(backend.clone());
    tray.update_desktop(lp.on_desktop);
    tray.update(&lp.store.config, false);
    tray.update_presets(&lp.presets, &lp.store.config);
    let mut lock_screen = crate::lock_screen::LockScreenStill::start(&lp.store.config, super::lock_screen::GnomeLockScreen);
    tray.update_schedule(lp.schedules.schedule());
    tray.set_problem(Problem::Schedule, lp.schedules.problem().as_deref());
    // the system's reduce motion setting, read again each idle tick, and how the screens last drew for it
    let mut shown_motion = Motion::FULL;
    let mut system_reduce_motion = crate::host::reduce_motion();
    let mut next = Instant::now();
    let mut last_config_check = Instant::now();
    let mut demos = crate::demo::DemoWatcher::default();
    let mut fastest_display = backend.refresh_rates().into_iter().max().unwrap_or(60);
    let mut last_cover_check = Instant::now() - COVER_CHECK;
    let mut desktop_was_hidden = false;
    let mut drawing = true;
    let mut woke_in_wait = false;
    let mut paused_look = PausedLook::new(&lp.store.config);
    let (mut wakeups, mut frames, mut wakeup_log) = (0u32, 0u32, Instant::now());
    let mut frame_gaps = FrameGaps::default();
    // the loop's decisions on an event, carried out on the tray, the screens and the renderer;
    // true: quit
    macro_rules! step {
        ($event:expr, $reply:expr) => {{
            let effects = lp.step($event);
            Hands { tray: &tray, screens: &mut screens, r: r.as_ref(), updates: &mut updates,
                    last_cover_check: &mut last_cover_check }
                .carry_out(&lp, effects, $reply)
        }};
    }

    let outcome: Result<(), String> = 'run: loop {
        let mut woke = woke_in_wait;
        // displays changing, our surfaces lost, exposed or shown again
        let happenings = match backend.poll_events() {
            Ok(h) => h,
            Err(e) => {
                log_error!("lost the connection to the compositor: {e}");
                break 'run Err(deepfield_core::tr!("host-linux-compositor-lost", error = &e));
            }
        };
        for h in happenings {
            woke = true;
            screens.happened(h, Instant::now());
        }
        if QUIT.load(std::sync::atomic::Ordering::SeqCst) {
            log_info!("asked to stop by a signal");
            break 'run Ok(());
        }
        if screens.settled(Instant::now()) {
            fastest_display = backend.refresh_rates().into_iter().max().unwrap_or(60);
            woke = true;
        }
        while let Some(action) = tray.poll() {
            if step!(Step::Tray(action), None) {
                break 'run Ok(());
            }
        }
        if let Some(available) = updates.poll() {
            tray.update_available(available);
        }
        if let Some(up) = control.pipe_change() {
            tray.set_problem(Problem::Pipe, (!up).then(deepfield_desktop::tray_menu::pipe_note));
        }
        while let Some((request, reply)) = control.try_next() {
            if step!(Step::Request(request), Some(reply)) {
                break 'run Ok(());
            }
        }
        if last_config_check.elapsed() >= IDLE_TICK {
            last_config_check = Instant::now();
            system_reduce_motion = crate::host::reduce_motion();
            step!(Step::FilesTick, None);
            lock_screen.config_changed(&lp.store.config);
            updates.tick();
            if r.as_ref().is_some_and(|r| !lock_screen.tick(r, &lp.store.config, screens.primary_size())) {
                screens.gpu_failed();
            }
            // the welcome guide's Set as Wallpaper, or Show on Desktop in Customize
            if let Some(s) = app_state.poll() {
                step!(Step::DesktopSetElsewhere(s.wallpaper_enabled), None);
            }
        }

        let tick = screens.tick(Instant::now(), r.as_ref(), lp.on_desktop, &lp.store.config);
        if tick.make_renderer {
            match make_renderer(r.as_ref(), &lp.store) {
                Ok(fresh) => {
                    let first = r.is_none();
                    let r = r.insert(fresh);
                    log_info!("drawing on {}", gpu_name(r));
                    tray.set_problem(Problem::Gpu, software_note(r));
                    screens.renderer_made(r, lp.on_desktop, first);
                    if first {
                        crate::demo::record_wallpaper_clock(r.elapsed());
                        let guide_due = crate::app_state::AppState::load().guide_due();
                        step!(Step::RendererStarted { guide_due }, None);
                    }
                }
                Err(e) => {
                    log_warn!("no GPU yet ({e}); trying again in {:?}", screens.renderer_delay());
                    tray.set_problem(Problem::Gpu, Some(&deepfield_core::tr!("host-linux-no-gpu-tray", headline = &deepfield_render::no_gpu::headline(&e).to_string())));
                }
            }
        }
        tray.set_problem(Problem::Wallpaper, screens.note(r.is_some()).as_deref());
        let stopped = deepfield_desktop::supervise::stopped();
        tray.set_problem(Problem::Bug, bug_note(tick.bug_stopped, &stopped).as_deref());
        tray.set_problem(Problem::LastRun, last_run_note(crashed_last_time, launched.elapsed()));
        // reduced motion as the config meets it: the renderer's clock and calm follow it, and Show
        // a Still holds the frame as a pause does, without being the user's pause
        let motion = Motion::effective(&lp.store.config, system_reduce_motion);
        if let Some(r) = &r {
            r.set_motion(motion);
        }
        // a change draws once, so a still taken up mid-twinkle is drawn again calmed
        if motion != shown_motion {
            shown_motion = motion;
            screens.redraw();
        }
        let held = lp.paused || motion.still;

        if woke && !drawing {
            next = Instant::now();
        }
        let now = Instant::now();
        if now >= next {
            let hidden = super::visibility::desktop_hidden();
            if last_cover_check.elapsed() >= COVER_CHECK {
                last_cover_check = Instant::now();
                screens.cover_check(Instant::now(), lp.on_desktop);
                if hidden != desktop_was_hidden {
                    log_debug!("{} drawing (screen locked: {hidden})", if hidden { "stop" } else { "resume" });
                }
                desktop_was_hidden = hidden;
            }
            let shows = !hidden && screens.any_uncovered();
            if let Some(r) = &r {
                desktop_clock(|k| k.seen(r.elapsed(), shows, hidden));
            }
            if paused_look.changed(held, &lp.store.config) {
                screens.redraw();
            }
            let draw_on = r.as_ref().filter(|_| !hidden && screens.wants_frame(held));
            drawing = draw_on.is_some();
            if let Some(r) = draw_on {
                let slow = super::power::power_saving() || r.software();
                next = next_frame(next, now, frame_interval(lp.store.config.fps, fastest_display, slow));
                demos.poll(r.elapsed());
                let demo = demos.demo(r.elapsed());
                let pass = screens.draw_pass(r, &lp.store, &events, r.elapsed(), &demo, held, None);
                frames += pass.frames;
                if pass.frames > 0 {
                    frame_gaps.presented(Instant::now());
                }
            } else {
                frame_gaps.stopped();
                next = now + idle_wait(hidden, held, screens.len());
            }
        }
        backend.flush();
        let now = Instant::now();
        let mut wait = next.saturating_duration_since(now);
        if let Some(settle) = screens.settle_wait(now) {
            wait = wait.min(settle);
        }
        woke_in_wait = wait_for(&backend, &woken, wait);
        wakeups += 1;
        if wakeup_log.elapsed() >= Duration::from_secs(1) {
            let gaps = frame_gaps.take().map(|g| format!(", gaps {g}")).unwrap_or_default();
            log_debug!("loop: {wakeups} wakeups, {frames} frames in the last second{gaps} (drawing: {drawing})");
            (wakeups, frames, wakeup_log) = (0, 0, Instant::now());
        }
    };
    drop(screens);
    drop(tray);
    drop(control);
    // the record of this run goes: it ended by quitting
    drop(running);
    log_info!("quit");
    outcome
}

/// Waits up to `wait` for the display server or a wake; whether one came.
fn wait_for(backend: &Backend, woken: &super::WakeReceiver, wait: Duration) -> bool {
    let mut fds = [
        libc::pollfd { fd: backend.fd(), events: libc::POLLIN, revents: 0 },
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

/// What the loop's effects act on.
struct Hands<'a> {
    tray: &'a Tray,
    screens: &'a mut Screens,
    r: Option<&'a Renderer>,
    updates: &'a mut Updates,
    last_cover_check: &'a mut Instant,
}

impl Hands<'_> {
    /// Carries out `effects` (`wallpaper_loop::Effect`) in order, answering `reply` with the
    /// step's reply. True: quit.
    fn carry_out(&mut self, lp: &WallpaperLoop<SystemCalendar>, effects: Vec<Effect>, mut reply: Option<Reply>) -> bool {
        let tray = self.tray;
        for effect in effects {
            match effect {
                Effect::UpdateMenu => {
                    tray.update(&lp.store.config, lp.paused);
                    tray.update_presets(&lp.presets, &lp.store.config);
                }
                Effect::RebuildPresets => tray.update_presets(&lp.presets, &lp.store.config),
                Effect::UpdateSchedule => tray.update_schedule(lp.schedules.schedule()),
                Effect::Problem(kind, note) => tray.set_problem(kind, note.as_deref()),
                Effect::SaveOnDesktop(on) => {
                    crate::app_state::AppState::update(|s| s.set_on_desktop(on));
                }
                Effect::ShowOnDesktop(on) => {
                    self.screens.set_on_desktop(on);
                    tray.update_desktop(on);
                }
                Effect::Transition { from, to, seconds, style } => {
                    if let Some(r) = self.r {
                        start_transition(self.screens.panes(), r, &from, to, seconds, style);
                    }
                }
                Effect::OpenCustomize => super::open_customize(),
                Effect::RequestCustomize(req) => super::request_customize(req),
                Effect::Host(action) => self.host(lp, action),
                Effect::Reply(answer) => {
                    if let Some(reply) = reply.take() {
                        reply.send(answer);
                    }
                }
                Effect::Quit { replied } => {
                    if replied {
                        std::thread::sleep(REPLY_GRACE);
                    }
                    return true;
                }
            }
        }
        false
    }

    /// The tray items that are Linux's own work.
    fn host(&mut self, lp: &WallpaperLoop<SystemCalendar>, action: TrayAction) {
        match action {
            TrayAction::EditSettings => super::open(lp.store.path()),
            TrayAction::ShowLogs => match crate::log::path() {
                Some(p) => super::reveal(&p),
                None => super::error_box(deepfield_core::text::text("host-linux-no-log-file")),
            },
            TrayAction::ToggleVerbose => {
                let on = !crate::log::verbose();
                crate::log::set_verbose(on);
                crate::app_state::AppState::update(|s| s.verbose_logging = on);
                self.tray.update_verbose(on);
            }
            TrayAction::ToggleIgnoreOcclusion => {
                super::visibility::set_ignore_occlusion(!super::visibility::ignore_occlusion());
                self.tray.update_ignore_occlusion();
                *self.last_cover_check = Instant::now() - COVER_CHECK;
            }
            TrayAction::CheckForUpdates => self.updates.check_now(),
            TrayAction::ToggleAutoUpdateCheck => {
                let on = !Updates::automatic();
                Updates::set_automatic(on);
                self.tray.update_auto_update(on);
            }
            TrayAction::OpenUpdate => {
                if let Some(v) = Updates::remembered() {
                    super::update::open_release(&v);
                }
            }
            // not in the Linux menu
            _ => {}
        }
    }
}

/// `deepfield quit`: asks a running copy to stop. False when none is running.
pub fn quit_running() -> bool {
    matches!(super::control::send(&Request::Quit), Some(Ok(_)))
}
