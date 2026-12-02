//! The lock screen still (`deepfield_render::lock_screen` renders it), set as the system's own
//! lock screen picture by the wallpaper process: when to render it, keeping and restoring the
//! picture it replaces, and the state the Customize window shows. The picture itself is read and
//! set through the platform's `LockScreenImage` (WinRT's LockScreen on Windows).

pub use deepfield_render::lock_screen::*;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use deepfield_core::config::WallpaperConfig;
use deepfield_core::saved::{Saved, SavedFile, Storage};
use deepfield_core::store::write_atomic_bytes;
use deepfield_render::recovery::{StillRetries, StillRetry, STILL_RETRY};
use deepfield_render::renderer::Renderer;

/// The system's lock screen picture. Its calls are made in order on the still's own thread, and
/// may block.
pub trait LockScreenImage: Send + 'static {
    /// Called once on that thread before the others.
    fn init(&self) {}
    /// The picture's bytes as the system keeps them.
    fn current_image(&self) -> Result<Vec<u8>, String>;
    /// Sets the picture in the image file at `path`.
    fn set_image(&self, path: &Path) -> Result<(), String>;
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

fn worker(image: impl LockScreenImage, jobs: Receiver<Job>) {
    image.init();
    let mut w = Worker { image, doc: Saved::open(SavedFile::new(state_path())), folder: folder() };
    let mut retry: Option<Instant> = None;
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
        retry = match w.run(job) {
            Done::Later => Some(Instant::now() + RESTORE_RETRY),
            Done::Yes => None,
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
}

impl<I: LockScreenImage, S: Storage> Worker<I, S> {
    fn run(&mut self, job: Job) -> Done {
        // the record as the file has it now; one that doesn't read can't say whether a picture of
        // the user's is kept, so nothing is done to the lock screen until it does
        let _ = self.doc.reload();
        if let Some(u) = self.doc.unreadable() {
            log_warn!("{} doesn't read ({}); the lock screen is left alone until it does", self.doc.storage().name(),
                      u.reason());
            return if matches!(job, Job::Restore) { Done::Later } else { Done::Yes };
        }
        let mut state = self.doc.value().clone();
        let done = match job {
            Job::Busy => {
                state.busy = true;
                state.status.clear();
                Done::Yes
            }
            Job::Set { rgba, width, height, force } => {
                set_still(&self.image, &mut state, &self.folder, &rgba, width, height, force);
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
                log_warn!("couldn't save {}: {e}", self.doc.storage().name());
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

/// Saves the still and sets it, first keeping a copy of the picture it replaces.
fn set_still(image: &impl LockScreenImage, state: &mut LockState, folder: &Path, rgba: &[u8], width: u32, height: u32,
             force: bool) {
    state.busy = false;
    match showing(image, state) {
        Showing::Unknown(e) => {
            state.status = format!("Couldn't read the lock screen picture: {e}");
            return;
        }
        // the user picked another picture since we last set ours: leave it unless forced
        Showing::Theirs(_) if state.original.is_some() && !force => {
            state.status = LEFT_ALONE.into();
            return;
        }
        // the picture to put back: the first one replaced, or the user's newer choice, which
        // then stands in for the older copy
        Showing::Theirs(shown) => {
            let copy = folder.join(format!("original.{}", image_extension(&shown)));
            if let Err(e) = write_atomic_bytes(&copy, &shown) {
                state.status = format!("Couldn't keep a copy of your lock screen picture: {e}");
                return;
            }
            if let Some(old) = state.original.replace(copy.clone()) {
                if old != copy {
                    let _ = std::fs::remove_file(old);
                }
            }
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
    if let Err(e) = image.set_image(&path) {
        let _ = std::fs::remove_file(&path);
        state.status = format!("Couldn't set the lock screen picture: {e}");
        return;
    }
    match image.current_image() {
        Ok(b) => {
            state.ours = Some(hash(&b));
            state.ours_unread = false;
        }
        Err(e) => {
            log_warn!("couldn't read the lock screen picture back after setting it: {e}");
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
                Ok(()) => state.status = "Restored your lock screen picture.".into(),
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
        Showing::Theirs(_) => state.status.clear(),
    }
    let original = state.original.take();
    state.ours = None;
    state.ours_unread = false;
    state.current = None;
    clean_up(state, folder);
    if let Some(o) = original {
        let _ = std::fs::remove_file(o);
    }
    Done::Yes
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
        /// fails every read after the next set, as a read-back that doesn't work
        fail_reads_after_set: RefCell<bool>,
        fail_sets: RefCell<bool>,
        sets: RefCell<usize>,
    }

    impl LockScreenImage for Fake {
        fn current_image(&self) -> Result<Vec<u8>, String> {
            match &*self.fail_reads.borrow() {
                Some(e) => Err(e.clone()),
                None => Ok(self.shown.borrow().clone()),
            }
        }
        fn set_image(&self, path: &Path) -> Result<(), String> {
            if *self.fail_sets.borrow() {
                return Err("busy".into());
            }
            let mut b = b"stored:".to_vec();
            b.extend(std::fs::read(path).map_err(|e| e.to_string())?);
            *self.shown.borrow_mut() = b;
            *self.sets.borrow_mut() += 1;
            if *self.fail_reads_after_set.borrow() {
                *self.fail_reads.borrow_mut() = Some("not now".into());
            }
            Ok(())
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
        Worker { image, doc: Saved::open(SavedFile::new(dir.join("lock-screen.json"))), folder: dir.join("Lock Screen") }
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

    #[test]
    fn a_picture_the_user_chose_since_is_left_and_the_copy_goes() {
        let mut w = worker("theirs");
        set(&mut w, false);
        *w.image.shown.borrow_mut() = b"another picture".to_vec();
        set(&mut w, false);
        assert_eq!(w.doc.value().status, LEFT_ALONE);
        assert_eq!(&*w.image.shown.borrow(), b"another picture");
        assert_eq!(w.run(Job::Restore), Done::Yes);
        assert_eq!(&*w.image.shown.borrow(), b"another picture");
        assert_eq!((w.doc.value().original.as_ref(), w.image.sets.take()), (None, 1));
        assert!(!w.folder.join("original.jpg").exists());
        done(w);
    }

    #[test]
    fn a_still_that_could_not_be_read_back_is_never_kept_as_the_original() {
        let mut w = worker("readback");
        *w.image.fail_reads_after_set.borrow_mut() = true;
        set(&mut w, false);
        assert!(w.doc.value().ours_unread);
        *w.image.fail_reads_after_set.borrow_mut() = false;
        *w.image.fail_reads.borrow_mut() = None;
        // a new look, and a Set Now: ours is showing, so the user's copy stays as it is
        set(&mut w, false);
        assert_ne!(w.doc.value().status, LEFT_ALONE);
        set(&mut w, true);
        assert_eq!(kept(&w).as_deref(), Some(USERS));
        assert!(!w.doc.value().ours_unread);
        assert_eq!(w.run(Job::Restore), Done::Yes);
        assert_eq!(&*w.image.shown.borrow(), &[b"stored:", USERS].concat());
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
        done(w);
    }
}
