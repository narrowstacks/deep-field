//! The lock screen still (`deepfield_render::lock_screen` renders it), set as the system's own
//! lock screen picture by the wallpaper process: when to render it, keeping and restoring the
//! picture it replaces, and the state the Customize window shows. The picture itself is read and
//! set through the platform's `LockScreenImage` (WinRT's LockScreen on Windows).

pub use deepfield_render::lock_screen::*;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use deepfield_core::config::WallpaperConfig;
use deepfield_core::saved::{OnInvalid, Saved, SavedFile, Storage};
use deepfield_core::store::write_atomic_bytes;
use deepfield_render::recovery::{StillRetries, StillRetry, STILL_RETRY};
use deepfield_render::renderer::Renderer;

use crate::supervise::{Panicked, Supervisor};

/// The system's lock screen picture. Its calls are made in order on the still's own thread, and
/// may block.
pub trait LockScreenImage: Send + 'static {
    /// Called once on that thread before the others.
    fn init(&self) {}
    /// The picture's bytes as the system keeps them.
    fn current_image(&self) -> Result<Vec<u8>, String>;
    /// Sets the picture in the image file at `path`.
    fn set_image(&self, path: &Path) -> Result<(), String>;
    /// Whether the system picks the lock screen picture itself (Windows spotlight), which setting
    /// a picture turns off. Only read, never set: a kept copy puts back the picture, not the mode.
    fn spotlight(&self) -> bool {
        false
    }
    /// A moment (Swift reference seconds) as a time of day in the user's own format, for the
    /// status line ("Set at 9:41 PM.").
    fn local_time(&self, t: f64) -> String;
}

const LEFT_ALONE: &str = "Not updated: you chose another lock screen picture. Use Set Now to replace it.";

/// FNV-1a, enough to tell one picture from another.
fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3))
}

/// The original picture's file extension, from its first bytes.
fn image_extension(bytes: &[u8]) -> &'static str {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [b'B', b'M', ..] => "bmp",
        _ => "jpg",
    }
}

// MARK: the wallpaper's side

/// The worker's jobs, done in order. It alone writes lock-screen.json, so a still set just
/// before the setting is turned off is on record for the restore that follows it.
enum Job {
    /// a still is being rendered, for the Customize window's status
    Busy,
    /// a rendered still to save and set, and whether to replace a picture the user chose
    Set { rgba: Vec<u8>, width: u32, height: u32, force: bool },
    /// the render failed, with the status to show
    Failed(&'static str),
    Restore,
}

pub struct LockScreenStill {
    was_enabled: bool,
    last_look: WallpaperConfig,
    due: Option<(Instant, bool)>,
    retries: StillRetries,
    jobs: Sender<Job>,
}

impl LockScreenStill {
    pub fn start(c: &WallpaperConfig, image: impl LockScreenImage) -> LockScreenStill {
        let (jobs, job_rx) = mpsc::channel::<Job>();
        // the system's calls block, and a still's PNG takes a moment to write
        std::thread::Builder::new()
            .name("lock screen".into())
            .spawn(move || worker(image, job_rx))
            .expect("lock screen thread");
        let mut s = LockScreenStill { was_enabled: c.lock_screen_still, last_look: look(c), due: None,
                                     retries: StillRetries::default(), jobs };
        // catch up with changes made while the wallpaper wasn't running (a new build, a new look)
        if s.was_enabled {
            s.due = Some((Instant::now() + Duration::from_secs(2), false));
        } else {
            s.restore();
        }
        s
    }

    /// Called whenever the config may have changed.
    pub fn config_changed(&mut self, c: &WallpaperConfig) {
        if c.lock_screen_still != self.was_enabled {
            self.was_enabled = c.lock_screen_still;
            self.retries.reset();
            self.last_look = look(c);
            if self.was_enabled {
                self.due = Some((Instant::now(), true));
            } else {
                self.restore();
            }
            return;
        }
        let l = look(c);
        if self.was_enabled && l != self.last_look {
            self.last_look = l;
            self.retries.reset();
            self.due = Some((Instant::now() + Duration::from_secs(3), false));
        }
    }

    fn restore(&mut self) {
        self.due = None;
        let _ = self.jobs.send(Job::Restore);
    }

    /// Each second: Set Now from the Customize window, a render that has come due, and finished
    /// work. `screen` is the primary display's size in pixels. False when rendering the still
    /// failed because the GPU was lost (wgpu panics on a lost device); the still stays due, for
    /// the renderer the wallpaper makes next. A render that fails on a working GPU is a bug in
    /// the render, not the GPU's: it's tried a few more times, leaving the wallpaper alone.
    pub fn tick(&mut self, r: &Renderer, c: &WallpaperConfig, screen: (u32, u32)) -> bool {
        if std::fs::remove_file(request_path()).is_ok() && c.lock_screen_still {
            self.due = Some((Instant::now(), true));
            self.retries.reset();
        }
        let Some((when, force)) = self.due else { return true };
        // a lost GPU renders nothing worth keeping: wait for the wallpaper to make a new one
        if Instant::now() < when || !c.lock_screen_still || r.is_lost() {
            return true;
        }
        self.due = None;
        let _ = self.jobs.send(Job::Busy);
        let (tw, th) = (screen.0.max(1), screen.1.max(1));
        // a GPU error during the render (logged, not a panic: a missing pipeline draws black)
        // spoils the still too
        let errors = r.error_count();
        let rendered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| render_still(r, c, (tw, th))))
            .ok()
            .filter(|_| r.error_count() == errors);
        if let Some(rgba) = rendered {
            self.retries.reset();
            let _ = self.jobs.send(Job::Set { rgba, width: tw, height: th, force });
            return true;
        }
        // each case also clears the busy status
        match self.retries.failed(r.is_lost()) {
            StillRetry::NewRenderer => {
                // waits above until the new renderer
                self.due = Some((Instant::now(), force));
                let _ = self.jobs.send(Job::Failed("Waiting for the graphics card; the still is made once it's back."));
                false
            }
            StillRetry::Later => {
                self.due = Some((Instant::now() + STILL_RETRY, force));
                let _ = self.jobs.send(Job::Failed("Couldn't make the still; trying again shortly."));
                true
            }
            StillRetry::GiveUp => {
                let _ = self.jobs.send(Job::Failed("Couldn't make the still. Change the look or use Set Now to try again."));
                true
            }
        }
    }
}

/// How long a restore that couldn't be done waits before trying again, unless the setting is
/// turned back on first.
const RESTORE_RETRY: Duration = Duration::from_secs(30);

/// Reading the picture back right after setting it: how many tries, and the wait between them
/// (the worker's thread may block).
const READ_BACK_TRIES: usize = 3;
const READ_BACK_WAIT: Duration = Duration::from_millis(if cfg!(test) { 1 } else { 300 });

/// The lock screen worker, as the log and the tray name it when it stops after a bug.
pub const FEATURE: &str = "the lock screen still";

/// The status the Customize window shows once the worker has stopped after a bug.
const STOPPED: &str = "Stopped after a bug (Troubleshooting: Show Logs). Restart Deep Field to try again.";

/// lock-screen.json, which says whether a picture of the user's is kept: one that read but isn't
/// valid is left for them to fix or delete rather than replaced, as replacing it would forget
/// where their picture is.
fn record(path: PathBuf) -> Saved<LockStateJson> {
    Saved::open(SavedFile::new(path), OnInvalid::Refuse)
}

fn worker(image: impl LockScreenImage, jobs: Receiver<Job>) {
    image.init();
    let mut w = Worker { image, doc: record(state_path()), folder: folder(), logged: None };
    let mut retry: Option<Instant> = None;
    // A job that panics is a bug in it, and the next job is taken after the restart's wait. Each
    // job reads lock-screen.json again, so it starts from what the file says rather than what the
    // panic left in memory (a file the panic left half written or moved stays as it is).
    let mut guard = Supervisor::new(FEATURE);
    loop {
        let job = match retry {
            Some(at) => match jobs.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(job) => job,
                Err(mpsc::RecvTimeoutError::Timeout) => Job::Restore,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            },
            None => match jobs.recv() {
                Ok(job) => job,
                Err(_) => return,
            },
        };
        // a restore that wasn't done is tried again; any other job means the setting is on again
        let restore = matches!(job, Job::Restore);
        retry = match guard.run(|| w.run(job)) {
            Ok(Done::Later) => Some(Instant::now() + RESTORE_RETRY),
            Ok(Done::Yes) => None,
            // a restore puts the user's own picture back, so one that panicked is tried again too
            Err(Panicked::Again) => restore.then(|| Instant::now() + RESTORE_RETRY),
            Err(Panicked::Stop) => {
                // so the Customize window doesn't show it busy forever
                let _ = catch_unwind(AssertUnwindSafe(|| w.run(Job::Failed(STOPPED))));
                return;
            }
        };
    }
}

/// Whether a job is finished, or (a restore) to be tried again later.
#[derive(Debug, PartialEq)]
enum Done {
    Yes,
    Later,
}

/// The worker's side: the picture, the record of what was set and kept (lock-screen.json), and
/// the folder the kept picture and the stills go in.
struct Worker<I: LockScreenImage, S: Storage> {
    image: I,
    doc: Saved<LockStateJson, S>,
    folder: PathBuf,
    /// Why the record didn't read, as last logged, so a restore retried every 30 s logs it once.
    logged: Option<String>,
}

impl<I: LockScreenImage, S: Storage> Worker<I, S> {
    fn run(&mut self, job: Job) -> Done {
        // the record as the file has it now; one that doesn't read can't say whether a picture of
        // the user's is kept, so nothing is done to the lock screen until it does
        // (the Customize window says so too: `LockState::load`)
        let mut state = match self.doc.editable() {
            Ok(s) => s.clone(),
            Err(u) => {
                if self.logged.as_deref() != Some(u.reason()) {
                    log_warn!("{} doesn't read ({}); the lock screen is left alone until it does", self.doc.storage().name(),
                              u.reason());
                    self.logged = Some(u.reason().to_string());
                }
                return if matches!(job, Job::Restore) { Done::Later } else { Done::Yes };
            }
        };
        self.logged = None;
        // ours couldn't be read back after it was set: the first read that works fills it in,
        // so "taken as ours" lasts one job, not until the next still
        if state.ours_unread {
            if let Ok(b) = self.image.current_image() {
                state.ours = Some(hash(&b));
                state.ours_unread = false;
            }
        }
        let done = match job {
            Job::Busy => {
                state.busy = true;
                state.status.clear();
                Done::Yes
            }
            Job::Set { rgba, width, height, force } => {
                let doc = &mut self.doc;
                let mut save = |s: &LockState| {
                    if s == doc.value() {
                        return Ok(());
                    }
                    doc.save(s.clone()).map(|_| ()).map_err(|e| e.describe("it"))
                };
                set_still(&self.image, &mut state, &self.folder, &rgba, width, height, force, &mut save);
                Done::Yes
            }
            Job::Failed(status) => {
                state.busy = false;
                state.status = status.into();
                Done::Yes
            }
            Job::Restore => restore_original(&self.image, &mut state, &self.folder),
        };
        if state != *self.doc.value() {
            if let Err(e) = self.doc.save(state) {
                log_warn!("couldn't save {}: {}", self.doc.storage().name(), e.describe("it"));
            }
        }
        done
    }
}

/// What the lock screen shows, as far as the record can tell.
#[derive(Debug, PartialEq)]
enum Showing {
    /// our still, or one we set and couldn't read back, which nothing says the user changed
    Ours,
    /// another picture (its bytes): the user chose it since, or ours was never set
    Theirs(Vec<u8>),
    /// it couldn't be read (why), so it may be either
    Unknown(String),
}

fn showing(image: &impl LockScreenImage, state: &LockState) -> Showing {
    match image.current_image() {
        Err(e) => Showing::Unknown(e),
        Ok(b) if state.ours_unread || state.ours == Some(hash(&b)) => Showing::Ours,
        Ok(b) => Showing::Theirs(b),
    }
}

/// Saves the still and sets it, first keeping a copy of the picture it replaces. The record of
/// that copy is saved (`save`) before the still is set: a still set first and the run ended
/// before the record was written would leave the next Set taking our still for the user's.
#[allow(clippy::too_many_arguments)]
fn set_still(image: &impl LockScreenImage, state: &mut LockState, folder: &Path, rgba: &[u8], width: u32, height: u32,
             force: bool, save: &mut dyn FnMut(&LockState) -> Result<(), String>) {
    state.busy = false;
    match showing(image, state) {
        Showing::Unknown(e) => {
            state.status = format!("Couldn't read the lock screen picture: {e}");
            return;
        }
        // the user picked another picture since we last set ours: leave it unless forced
        // A set that recorded the copy and then didn't finish (the run ended before ours was set),
        // with the kept picture still showing: it is set now, and the copy stays as it is. Without
        // the marker, the kept picture showing is the user choosing it again, and left alone.
        Showing::Theirs(shown)
            if state.setting.is_some()
                && state.original.as_ref().is_some_and(|o| std::fs::read(o).is_ok_and(|b| b == shown)) => {}
        Showing::Theirs(_) if state.original.is_some() && !force => {
            state.status = LEFT_ALONE.into();
            return;
        }
        // the picture to put back: the first one replaced, or the user's newer choice. A copy
        // kept before is moved aside, never written over: a picture that only looks new may be
        // ours as Windows re-encoded it, and the older copy then the user's only one.
        Showing::Theirs(shown) => {
            let copy = folder.join(format!("original.{}", image_extension(&shown)));
            // the record follows the kept copy, so a step that fails after it moved still finds it
            if let Some(old) = state.original.clone().filter(|o| o.exists()) {
                match set_aside(&old, None) {
                    Ok(moved) => state.original = Some(moved),
                    Err(e) => {
                        state.status = format!("Couldn't keep a copy of your lock screen picture: {e}");
                        return;
                    }
                }
            }
            // a file at the new copy's name that the record doesn't know of
            if copy.exists() {
                if let Err(e) = set_aside(&copy, state.original.as_deref()) {
                    state.status = format!("Couldn't keep a copy of your lock screen picture: {e}");
                    return;
                }
            }
            if let Err(e) = write_atomic_bytes(&copy, &shown) {
                state.status = format!("Couldn't keep a copy of your lock screen picture: {e}");
                return;
            }
            state.original = Some(copy);
            // read before ours is set, which turns spotlight off
            state.spotlight = image.spotlight();
        }
        Showing::Ours => {}
    }
    let _ = std::fs::create_dir_all(folder);
    let millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let path = folder.join(format!("still-{millis}.png"));
    if let Err(e) = deepfield_render::capture::write_png(&path.to_string_lossy(), width, height, rgba) {
        state.status = format!("Couldn't make the still: {e}");
        return;
    }
    state.setting = Some(path.clone());
    if let Err(e) = save(state) {
        state.setting = None;
        let _ = std::fs::remove_file(&path);
        state.status = format!("Couldn't save what was kept of your lock screen picture: {e}");
        return;
    }
    let set = image.set_image(&path);
    state.setting = None;
    if let Err(e) = set {
        let _ = std::fs::remove_file(&path);
        state.status = format!("Couldn't set the lock screen picture: {e}");
        return;
    }
    // a moment's wait between tries: the read may fail while Windows is still storing it
    let mut read = image.current_image();
    for _ in 1..READ_BACK_TRIES {
        if read.is_ok() {
            break;
        }
        std::thread::sleep(READ_BACK_WAIT);
        read = image.current_image();
    }
    match read {
        Ok(b) => {
            state.ours = Some(hash(&b));
            state.ours_unread = false;
        }
        Err(e) => {
            log_warn!("couldn't read the lock screen picture back after setting it: {e}; reading it with the next job");
            state.ours = None;
            state.ours_unread = true;
        }
    }
    state.current = Some(path);
    state.status = format!("Set at {}.", image.local_time(deepfield_core::schedule::now()));
    clean_up(state, folder);
}

/// Puts back the picture the still replaced, if the still is still showing. If the user has
/// since chosen another, there's nothing to put back. The kept copy is deleted only after it is
/// back, or once a read shows another picture; a read or a restore that fails keeps it and the
/// record, to try again later.
fn restore_original(image: &impl LockScreenImage, state: &mut LockState, folder: &Path) -> Done {
    state.busy = false;
    if state.original.is_none() && state.current.is_none() {
        return Done::Yes;
    }
    match showing(image, state) {
        Showing::Unknown(e) => {
            state.status = format!("Couldn't check the lock screen picture ({e}); trying again shortly.");
            return Done::Later;
        }
        Showing::Ours => match &state.original {
            Some(original) if original.exists() => match image.set_image(original) {
                Ok(()) => state.status = restored_status(state.spotlight),
                Err(e) => {
                    state.status = format!("Couldn't restore your lock screen picture ({e}); trying again shortly.");
                    return Done::Later;
                }
            },
            _ => {
                state.status = "The original picture is gone; the still stays.".into();
                return Done::Yes;
            }
        },
        // Another picture by its hash. That's no proof the user chose it (Windows may hand back
        // ours re-encoded), so the kept copy is moved aside rather than deleted, and stays
        // findable.
        Showing::Theirs(_) => {
            state.status.clear();
            if let Some(o) = state.original.as_ref().filter(|o| o.exists()) {
                match set_aside(o, None) {
                    Ok(p) => state.status = format!("Left the picture showing; your earlier one is kept as {}.", p.display()),
                    Err(e) => {
                        state.status = format!("Couldn't keep your earlier lock screen picture aside ({e}); trying again shortly.");
                        return Done::Later;
                    }
                }
            }
        }
    }
    // restored, or moved aside: the copy at its old name is no longer needed
    let original = state.original.take();
    state.spotlight = false;
    state.ours = None;
    state.ours_unread = false;
    state.current = None;
    state.setting = None;
    clean_up(state, folder);
    if let Some(o) = original {
        let _ = std::fs::remove_file(o);
    }
    Done::Yes
}

fn restored_status(spotlight: bool) -> String {
    if spotlight {
        format!("Restored your lock screen picture. {SPOTLIGHT_OFF}")
    } else {
        "Restored your lock screen picture.".into()
    }
}

/// Windows has no supported way for an app to turn spotlight back on, so the user is told how.
/// Hedged, since spotlight is told from a registry value Microsoft doesn't document.
const SPOTLIGHT_OFF: &str =
    "If it was a Windows spotlight picture, turn spotlight on again in Settings > Personalization > Lock screen.";

/// Puts the user's picture back now, from outside the wallpaper (`deepfield lock-screen restore`,
/// which the uninstaller runs after quitting it): what it did, or why it couldn't. The wallpaper
/// mustn't be running, since its worker is the one that writes lock-screen.json while it runs.
pub fn restore_now(image: impl LockScreenImage) -> Result<String, String> {
    image.init();
    let mut w = Worker { image, doc: record(state_path()), folder: folder(), logged: None };
    w.restore_once()
}

impl<I: LockScreenImage, S: Storage> Worker<I, S> {
    fn restore_once(&mut self) -> Result<String, String> {
        let before = match self.doc.editable() {
            Ok(s) => s,
            Err(u) => {
                return Err(format!("{} doesn't read ({}), so the lock screen is left alone. Fix or delete it; a picture \
                                    kept from before is in {}.", self.doc.storage().name(), u.reason(), self.folder.display()))
            }
        };
        if before.original.is_none() && before.current.is_none() {
            return Ok("Deep Field hasn't set the lock screen picture; nothing to put back.".into());
        }
        let done = self.run(Job::Restore);
        let status = self.doc.value().status.clone();
        match done {
            // another picture shows, and no copy was kept to set aside
            Done::Yes if status.is_empty() => Ok("Left the lock screen picture showing: it isn't Deep Field's still.".into()),
            Done::Yes => Ok(status),
            Done::Later => Err(status),
        }
    }
}

/// The pictures moved aside in `folder` (`original-<seconds>.<ext>`).
fn set_aside_files(folder: &Path) -> Vec<PathBuf> {
    let Ok(files) = std::fs::read_dir(folder) else { return Vec::new() };
    files.flatten().map(|f| f.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("original-"))).collect()
}

/// Moves a kept picture to `original-<seconds since 1970>.<ext>` beside it (a number added if
/// that is taken), never over another file; where it went, which is logged. One already moved
/// aside with the same bytes stands for it instead. Then `prune_set_aside`.
fn set_aside(path: &Path, keep: Option<&Path>) -> std::io::Result<PathBuf> {
    let folder = path.parent().unwrap_or(Path::new("."));
    let bytes = std::fs::read(path)?;
    if let Some(same) = set_aside_files(folder).into_iter().find(|p| p != path && std::fs::read(p).is_ok_and(|b| b == bytes)) {
        std::fs::remove_file(path)?;
        log_info!("the earlier lock screen picture is already kept as {}", same.display());
        return Ok(same);
    }
    let now = std::time::SystemTime::now();
    let secs = now.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let ext = path.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_else(|| "jpg".into());
    let mut n = 0;
    let to = loop {
        let name = if n == 0 { format!("original-{secs}.{ext}") } else { format!("original-{secs}-{n}.{ext}") };
        let to = path.with_file_name(name);
        if !to.exists() {
            break to;
        }
        n += 1;
    };
    std::fs::rename(path, &to)?;
    log_info!("kept the earlier lock screen picture as {}", to.display());
    prune_set_aside(folder, &to, keep);
    Ok(to)
}

/// Deletes the moved-aside pictures whose bytes another moved-aside one that stays holds too
/// (`kept`, just moved aside, or one earlier in name order). Nothing else is deleted: not a unique
/// one, however old, since the oldest is the likeliest to be the user's own picture, from before a
/// re-encoded still of ours was taken for theirs; not one that looks like our still, since `ours`
/// may have been read from the user's picture after a failed read-back; and not `keep`, the
/// record's original, nor a copy of it, since a restore deletes that once it is back. Each new one
/// takes a Set Now or turning the setting off, so they stay few.
fn prune_set_aside(folder: &Path, kept: &Path, keep: Option<&Path>) {
    let mut held: Vec<Vec<u8>> = std::fs::read(kept).ok().into_iter().collect();
    let mut aside = set_aside_files(folder);
    // in name order, so which of a duplicate pair stays doesn't depend on the folder's listing
    aside.sort();
    for p in aside.into_iter().filter(|p| p != kept && Some(p.as_path()) != keep) {
        let Ok(b) = std::fs::read(&p) else { continue };
        if held.contains(&b) {
            if std::fs::remove_file(&p).is_ok() {
                log_info!("deleted {}, a copy of a picture kept beside it", p.display());
            }
        } else {
            held.push(b);
        }
    }
}

/// Deletes stills the lock screen doesn't use any more (Windows keeps its own copy, but the
/// current one stays for reference).
fn clean_up(state: &LockState, folder: &Path) {
    let Ok(files) = std::fs::read_dir(folder) else { return };
    for f in files.flatten() {
        let p = f.path();
        let still = p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("still-") && n.ends_with(".png"));
        if still && state.current.as_ref() != Some(&p) {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_picture_is_named_by_its_format() {
        assert_eq!(image_extension(b"\x89PNG\r\n"), "png");
        assert_eq!(image_extension(b"BM...."), "bmp");
        assert_eq!(image_extension(&[0xff, 0xd8, 0xff]), "jpg");
        assert_eq!(image_extension(b""), "jpg");
    }

    #[test]
    fn the_hash_tells_pictures_apart() {
        assert_ne!(hash(b"one picture"), hash(b"another picture"));
        assert_eq!(hash(b"one picture"), hash(b"one picture"));
        // FNV-1a's offset basis, so a value saved in lock-screen.json keeps its meaning
        assert_eq!(hash(b""), 0xcbf2_9ce4_8422_2325);
    }

    use std::cell::RefCell;

    /// A lock screen in memory. Setting a picture stores it re-encoded, as Windows keeps its own
    /// copy, so its bytes differ from the file's.
    #[derive(Default)]
    struct Fake {
        shown: RefCell<Vec<u8>>,
        fail_reads: RefCell<Option<String>>,
        /// how many reads fail after each set, as a read-back that doesn't work
        fail_after_set: RefCell<usize>,
        /// reads still to fail
        failing: RefCell<usize>,
        fail_sets: RefCell<bool>,
        /// a set that never returns, as the run ending while setting
        panic_sets: RefCell<bool>,
        sets: RefCell<usize>,
        /// spotlight chooses the picture until one is set
        spotlight: RefCell<bool>,
    }

    impl LockScreenImage for Fake {
        fn current_image(&self) -> Result<Vec<u8>, String> {
            if let Some(e) = &*self.fail_reads.borrow() {
                return Err(e.clone());
            }
            let mut failing = self.failing.borrow_mut();
            if *failing > 0 {
                *failing -= 1;
                return Err("not now".into());
            }
            Ok(self.shown.borrow().clone())
        }
        fn set_image(&self, path: &Path) -> Result<(), String> {
            if *self.fail_sets.borrow() {
                return Err("busy".into());
            }
            if *self.panic_sets.borrow() {
                panic!("ended while setting");
            }
            let mut b = b"stored:".to_vec();
            b.extend(std::fs::read(path).map_err(|e| e.to_string())?);
            *self.shown.borrow_mut() = b;
            *self.sets.borrow_mut() += 1;
            *self.failing.borrow_mut() = *self.fail_after_set.borrow();
            *self.spotlight.borrow_mut() = false;
            Ok(())
        }
        fn spotlight(&self) -> bool {
            *self.spotlight.borrow()
        }
        fn local_time(&self, _: f64) -> String {
            "noon".into()
        }
    }

    /// The user's own picture, as Windows hands it back.
    const USERS: &[u8] = b"\xff\xd8\xff the user's picture";

    /// A worker on a scratch folder, rather than the user's settings folder, with the user's
    /// picture showing.
    fn worker(name: &str) -> Worker<Fake, SavedFile> {
        let dir = std::env::temp_dir().join(format!("deepfield-lock-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let image = Fake::default();
        *image.shown.borrow_mut() = USERS.to_vec();
        Worker { image, doc: record(dir.join("lock-screen.json")), folder: dir.join("Lock Screen"),
                 logged: None }
    }

    fn set(w: &mut Worker<Fake, SavedFile>, force: bool) {
        assert_eq!(w.run(Job::Set { rgba: vec![9, 9, 9, 255], width: 1, height: 1, force }), Done::Yes);
    }

    fn kept(w: &Worker<Fake, SavedFile>) -> Option<Vec<u8>> {
        w.doc.value().original.as_ref().and_then(|p| std::fs::read(p).ok())
    }

    fn done(w: Worker<Fake, SavedFile>) {
        let _ = std::fs::remove_dir_all(w.folder.parent().unwrap());
    }

    #[test]
    fn the_users_picture_is_kept_and_put_back() {
        let mut w = worker("restore");
        set(&mut w, false);
        assert_eq!(kept(&w).as_deref(), Some(USERS));
        assert!(w.image.shown.borrow().starts_with(b"stored:"));
        assert_eq!(w.run(Job::Restore), Done::Yes);
        assert_eq!(&*w.image.shown.borrow(), &[b"stored:", USERS].concat());
        assert_eq!(w.doc.value().original, None);
        assert!(!w.folder.join("original.jpg").exists());
        done(w);
    }

    #[test]
    fn the_copy_is_recorded_before_the_still_is_set() {
        let mut w = worker("interrupted");
        *w.image.panic_sets.borrow_mut() = true;
        let job = Job::Set { rgba: vec![9, 9, 9, 255], width: 1, height: 1, force: false };
        assert!(catch_unwind(AssertUnwindSafe(|| w.run(job))).is_err());
        // what the file says, as the next run finds it
        let _ = w.doc.reload();
        assert_eq!(kept(&w).as_deref(), Some(USERS));
        assert!(w.doc.value().setting.is_some());
        assert_eq!(&*w.image.shown.borrow(), USERS);
        // the next Set finishes the job rather than leaving the user's picture as a newer choice
        *w.image.panic_sets.borrow_mut() = false;
        set(&mut w, false);
        assert!(w.image.shown.borrow().starts_with(b"stored:"));
        assert!(w.doc.value().status.starts_with("Set at"));
        assert_eq!(kept(&w).as_deref(), Some(USERS));
        assert!(set_aside_copies(&w).is_empty());
        assert_eq!(w.run(Job::Restore), Done::Yes);
        assert_eq!(&*w.image.shown.borrow(), &[b"stored:", USERS].concat());
        done(w);
    }

    #[test]
    fn the_kept_picture_chosen_again_after_a_finished_set_is_left_alone() {
        let mut w = worker("chosen-again");
        set(&mut w, false);
        assert_eq!(w.doc.value().setting, None);
        // the user picks the same picture again in Windows' settings
        *w.image.shown.borrow_mut() = USERS.to_vec();
        set(&mut w, false);
        assert_eq!(w.doc.value().status, LEFT_ALONE);
        assert_eq!(&*w.image.shown.borrow(), USERS);
        done(w);
    }

    #[test]
    fn a_read_that_fails_keeps_the_users_picture_until_it_is_back() {
        let mut w = worker("unread");
        set(&mut w, false);
        *w.image.fail_reads.borrow_mut() = Some("no stream".into());
        assert_eq!(w.run(Job::Restore), Done::Later);
        assert_eq!(kept(&w).as_deref(), Some(USERS), "not taken for the user choosing another");
        assert!(w.doc.value().status.contains("no stream"));
        // a restore that fails keeps it too
        *w.image.fail_reads.borrow_mut() = None;
        *w.image.fail_sets.borrow_mut() = true;
        assert_eq!(w.run(Job::Restore), Done::Later);
        assert_eq!(kept(&w).as_deref(), Some(USERS));
        // and the retry puts it back
        *w.image.fail_sets.borrow_mut() = false;
        assert_eq!(w.run(Job::Restore), Done::Yes);
        assert_eq!(&*w.image.shown.borrow(), &[b"stored:", USERS].concat());
        assert_eq!(w.doc.value().original, None);
        done(w);
    }

    /// The pictures moved aside in the folder (`original-<seconds>.<ext>`), by their bytes.
    fn set_aside_copies(w: &Worker<Fake, SavedFile>) -> Vec<Vec<u8>> {
        let mut v: Vec<Vec<u8>> = std::fs::read_dir(&w.folder).unwrap().flatten()
            .filter(|f| f.file_name().to_string_lossy().starts_with("original-"))
            .map(|f| std::fs::read(f.path()).unwrap())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn a_picture_that_only_looks_new_never_costs_the_users_copy() {
        // Windows hands ours back with other bytes (re-encoded, say): turning the setting off
        // leaves it showing, but the user's copy is moved aside, not deleted
        let mut w = worker("theirs");
        set(&mut w, false);
        *w.image.shown.borrow_mut() = b"ours, re-encoded".to_vec();
        set(&mut w, false);
        assert_eq!(w.doc.value().status, LEFT_ALONE);
        assert_eq!(w.run(Job::Restore), Done::Yes);
        assert_eq!(&*w.image.shown.borrow(), b"ours, re-encoded");
        assert_eq!((w.doc.value().original.as_ref(), w.image.sets.take()), (None, 1));
        assert!(!w.folder.join("original.jpg").exists());
        assert_eq!(set_aside_copies(&w), [USERS.to_vec()]);
        assert!(w.doc.value().status.contains("kept as"));
        done(w);
    }

    #[test]
    fn set_now_over_a_picture_that_looks_new_keeps_the_older_copy() {
        let mut w = worker("forced");
        set(&mut w, false);
        *w.image.shown.borrow_mut() = b"ours, re-encoded".to_vec();
        set(&mut w, true);
        // the new one is what a restore puts back, and the user's own stays beside it
        assert_eq!(kept(&w).as_deref(), Some(&b"ours, re-encoded"[..]));
        assert_eq!(set_aside_copies(&w), [USERS.to_vec()]);
        done(w);
    }

    #[test]
    fn the_record_follows_a_copy_moved_aside_when_the_next_step_fails() {
        let mut w = worker("follows");
        let users_png = b"\x89PNG the user's picture".to_vec();
        *w.image.shown.borrow_mut() = users_png.clone();
        set(&mut w, false);
        assert!(w.folder.join("original.png").exists());
        // Set Now over a picture that looks new, with its copy's name taken by something that
        // can't be moved: nothing is set, and the record still finds the user's copy
        *w.image.shown.borrow_mut() = b"ours, re-encoded".to_vec();
        std::fs::create_dir_all(w.folder.join("original.jpg")).unwrap();
        set(&mut w, true);
        assert!(w.doc.value().status.starts_with("Couldn't keep a copy"));
        assert_eq!(kept(&w), Some(users_png));
        done(w);
    }

    #[test]
    fn pictures_moved_aside_are_not_repeated_and_unique_ones_all_stay() {
        let dir = std::env::temp_dir().join(format!("deepfield-lock-aside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("original.jpg");
        // the same picture twice is kept once
        std::fs::write(&p, "same").unwrap();
        let first = set_aside(&p, None).unwrap();
        std::fs::write(&p, "same").unwrap();
        assert_eq!(set_aside(&p, None).unwrap(), first);
        assert!(!p.exists());
        assert_eq!(set_aside_files(&dir).len(), 1);
        // however many, every unique one stays, the oldest included
        let mut all = vec![first.clone()];
        for i in 0..8 {
            std::fs::write(&p, format!("picture {i}")).unwrap();
            all.push(set_aside(&p, Some(&first)).unwrap());
        }
        let left = set_aside_files(&dir);
        assert_eq!(left.len(), all.len());
        assert!(all.iter().all(|a| left.contains(a)));
        // duplicates left by an earlier build go, one of each set staying
        std::fs::write(dir.join("original-1-1.jpg"), "same").unwrap();
        std::fs::write(dir.join("original-2.jpg"), "same").unwrap();
        std::fs::write(&p, "picture 9").unwrap();
        let newest = set_aside(&p, None).unwrap();
        let left = set_aside_files(&dir);
        assert!(left.contains(&dir.join("original-1-1.jpg")) && left.contains(&newest));
        assert!(!left.contains(&dir.join("original-2.jpg")));
        assert!(!left.contains(&first), "a duplicate of original-1-1.jpg, first by name");
        // the eight others, original-1-1.jpg standing for `first`, and the newest
        assert_eq!(left.len(), all.len() + 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_picture_taken_for_ours_after_a_failed_read_back_is_never_deleted() {
        let mut w = worker("ours-misread");
        // the user's P is kept; they pick R, and Set Now moves P aside
        set(&mut w, false);
        *w.image.shown.borrow_mut() = b"R".to_vec();
        set(&mut w, true);
        assert_eq!(set_aside_copies(&w), [USERS.to_vec()]);
        // a still whose read-back fails, then the user picks P again, which the next job takes
        // as ours
        *w.image.fail_after_set.borrow_mut() = 10;
        set(&mut w, false);
        *w.image.fail_after_set.borrow_mut() = 0;
        *w.image.failing.borrow_mut() = 0;
        *w.image.shown.borrow_mut() = USERS.to_vec();
        assert_eq!(w.run(Job::Busy), Done::Yes);
        assert_eq!(w.doc.value().ours, Some(hash(USERS)));
        // they pick Q and Set Now: R is moved aside, and P stays
        *w.image.shown.borrow_mut() = b"Q".to_vec();
        set(&mut w, true);
        assert_eq!(set_aside_copies(&w), [b"R".to_vec(), USERS.to_vec()]);
        done(w);
    }

    #[test]
    fn a_read_back_is_tried_again_and_then_filled_in_by_the_next_job() {
        let mut w = worker("readback");
        // two failed reads: the tries right after setting get it
        *w.image.fail_after_set.borrow_mut() = 2;
        set(&mut w, false);
        assert!(!w.doc.value().ours_unread && w.doc.value().ours.is_some());
        // more than the tries: the next job's first read that works fills it in
        *w.image.fail_after_set.borrow_mut() = 10;
        set(&mut w, false);
        assert!(w.doc.value().ours_unread);
        *w.image.fail_after_set.borrow_mut() = 0;
        *w.image.failing.borrow_mut() = 0;
        assert_eq!(w.run(Job::Busy), Done::Yes);
        assert!(!w.doc.value().ours_unread);
        assert_eq!(w.doc.value().ours, Some(hash(&w.image.shown.borrow())));
        // the user's copy was never replaced by ours, and a Set Now leaves it too
        set(&mut w, true);
        assert_eq!(kept(&w).as_deref(), Some(USERS));
        assert_eq!(w.run(Job::Restore), Done::Yes);
        assert_eq!(&*w.image.shown.borrow(), &[b"stored:", USERS].concat());
        done(w);
    }

    #[test]
    fn a_still_that_could_not_be_read_back_is_never_kept_as_the_original() {
        let mut w = worker("unverified");
        *w.image.fail_after_set.borrow_mut() = 10;
        set(&mut w, false);
        assert!(w.doc.value().ours_unread);
        // reads work again by the next set, which takes the still showing as ours
        *w.image.failing.borrow_mut() = 0;
        *w.image.fail_after_set.borrow_mut() = 0;
        set(&mut w, true);
        assert_eq!(kept(&w).as_deref(), Some(USERS));
        assert!(set_aside_copies(&w).is_empty());
        done(w);
    }

    #[test]
    fn a_spotlight_picture_is_put_back_with_a_note_to_turn_spotlight_on() {
        let mut w = worker("spotlight");
        *w.image.spotlight.borrow_mut() = true;
        set(&mut w, false);
        assert!(w.doc.value().spotlight, "read before ours turned it off");
        assert!(!*w.image.spotlight.borrow());
        assert_eq!(w.run(Job::Restore), Done::Yes);
        assert_eq!(&*w.image.shown.borrow(), &[b"stored:", USERS].concat());
        assert!(w.doc.value().status.contains("turn spotlight on again"));
        assert!(!w.doc.value().spotlight);
        // a plain picture says nothing of spotlight
        set(&mut w, false);
        assert!(!w.doc.value().spotlight);
        assert_eq!(w.run(Job::Restore), Done::Yes);
        assert_eq!(w.doc.value().status, "Restored your lock screen picture.");
        done(w);
    }

    #[test]
    fn spotlight_is_read_again_when_set_now_keeps_a_newer_picture() {
        let mut w = worker("spotlight-forced");
        set(&mut w, false);
        assert!(!w.doc.value().spotlight);
        // the user turns spotlight on, then Set Now: its picture is the one to put back
        *w.image.shown.borrow_mut() = b"a spotlight picture".to_vec();
        *w.image.spotlight.borrow_mut() = true;
        set(&mut w, true);
        assert!(w.doc.value().spotlight);
        assert_eq!(kept(&w).as_deref(), Some(&b"a spotlight picture"[..]));
        done(w);
    }

    #[test]
    fn restoring_from_the_command_line_says_what_happened() {
        let mut w = worker("cli");
        assert!(w.restore_once().unwrap().contains("nothing to put back"));
        assert_eq!(w.image.sets.take(), 0);
        set(&mut w, false);
        // a read that fails keeps the copy, and says so as an error
        *w.image.fail_reads.borrow_mut() = Some("no stream".into());
        let e = w.restore_once().unwrap_err();
        assert!(e.contains("no stream"), "{e}");
        assert_eq!(kept(&w).as_deref(), Some(USERS));
        *w.image.fail_reads.borrow_mut() = None;
        assert_eq!(w.restore_once().unwrap(), "Restored your lock screen picture.");
        assert_eq!(&*w.image.shown.borrow(), &[b"stored:", USERS].concat());
        assert!(w.restore_once().unwrap().contains("nothing to put back"));
        // the user chose another picture and no copy is kept: said, not an empty line
        set(&mut w, false);
        std::fs::remove_file(w.doc.value().original.clone().unwrap()).unwrap();
        *w.image.shown.borrow_mut() = b"another".to_vec();
        assert!(w.restore_once().unwrap().contains("isn't Deep Field's still"));
        // a record that doesn't read touches nothing
        std::fs::write(w.doc.storage().path(), "{").unwrap();
        assert!(w.restore_once().unwrap_err().contains("left alone"));
        done(w);
    }

    #[test]
    fn a_record_that_does_not_read_leaves_the_lock_screen_alone() {
        let mut w = worker("record");
        set(&mut w, false);
        let path = w.doc.storage().path().clone();
        std::fs::write(&path, "{ \"original\": ").unwrap();
        let shown = w.image.shown.borrow().clone();
        // neither a new still (which would keep ours as the user's picture) nor a restore
        set(&mut w, true);
        assert_eq!(w.run(Job::Restore), Done::Later);
        assert_eq!((&*w.image.shown.borrow(), w.image.sets.take()), (&shown, 1));
        assert_eq!(std::fs::read(w.folder.join("original.jpg")).unwrap(), USERS);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ \"original\": ", "not saved over");
        // logged once, not on every 30 s retry, and again after it reads and breaks anew
        let reason = w.logged.clone().unwrap();
        assert_eq!(w.run(Job::Restore), Done::Later);
        assert_eq!(w.logged.as_ref(), Some(&reason));
        std::fs::write(&path, "{}").unwrap();
        assert_eq!(w.run(Job::Busy), Done::Yes);
        assert_eq!(w.logged, None);
        done(w);
    }
}
