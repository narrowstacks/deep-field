//! The lock screen still (`deepfield_render::lock_screen` renders it), set as the system's own
//! lock screen picture by the wallpaper process: when to render it, keeping and restoring the
//! picture it replaces, and the state the Customize window shows. The picture itself is read and
//! set through the platform's `LockScreenImage` (WinRT's LockScreen on Windows).

pub use deepfield_render::lock_screen::*;

use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use deepfield_core::config::WallpaperConfig;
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

fn worker(image: impl LockScreenImage, jobs: Receiver<Job>) {
    image.init();
    for job in jobs {
        let state = match job {
            Job::Busy => {
                let mut s = LockState::load();
                s.busy = true;
                s.status.clear();
                s
            }
            Job::Set { rgba, width, height, force } => set_still(&image, &rgba, width, height, force),
            Job::Failed(status) => {
                let mut s = LockState::load();
                s.busy = false;
                s.status = status.into();
                s
            }
            Job::Restore => {
                let s = restore_original(&image);
                if s == LockState::load() {
                    continue;
                }
                s
            }
        };
        state.save();
    }
}

/// Saves the still and sets it, first keeping a copy of the picture it replaces.
fn set_still(image: &impl LockScreenImage, rgba: &[u8], width: u32, height: u32, force: bool) -> LockState {
    let mut state = LockState::load();
    state.busy = false;
    let shown = match image.current_image() {
        Ok(b) => b,
        Err(e) => {
            state.status = format!("Couldn't read the lock screen picture: {e}");
            return state;
        }
    };
    let ours = state.ours == Some(hash(&shown));
    if !ours {
        // the user picked another picture since we last set ours: leave it unless forced
        if state.original.is_some() && !force {
            state.status = LEFT_ALONE.into();
            return state;
        }
        let _ = std::fs::create_dir_all(folder());
        let copy = folder().join(format!("original.{}", image_extension(&shown)));
        if let Err(e) = std::fs::write(&copy, &shown) {
            state.status = format!("Couldn't keep a copy of your lock screen picture: {e}");
            return state;
        }
        state.original = Some(copy);
    }
    let _ = std::fs::create_dir_all(folder());
    let millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let path = folder().join(format!("still-{millis}.png"));
    if let Err(e) = deepfield_render::capture::write_png(&path.to_string_lossy(), width, height, rgba) {
        state.status = format!("Couldn't make the still: {e}");
        return state;
    }
    if let Err(e) = image.set_image(&path) {
        let _ = std::fs::remove_file(&path);
        state.status = format!("Couldn't set the lock screen picture: {e}");
        return state;
    }
    state.ours = image.current_image().ok().map(|b| hash(&b));
    state.current = Some(path);
    state.status = format!("Set at {}.", image.local_time(deepfield_core::schedule::now()));
    clean_up(&state);
    state
}

/// Puts back the picture the still replaced, if the still is still showing. If the user has
/// since chosen another, there's nothing to put back.
fn restore_original(image: &impl LockScreenImage) -> LockState {
    let mut state = LockState::load();
    state.busy = false;
    if state.original.is_none() && state.current.is_none() {
        return state;
    }
    let ours = image.current_image().ok().is_some_and(|b| Some(hash(&b)) == state.ours);
    state.status.clear();
    if ours {
        match &state.original {
            Some(original) if original.exists() => match image.set_image(original) {
                Ok(()) => state.status = "Restored your lock screen picture.".into(),
                Err(e) => {
                    state.status = format!("Couldn't restore your lock screen picture: {e}");
                    return state;
                }
            },
            _ => {
                state.status = "The original picture is gone; the still stays.".into();
                return state;
            }
        }
    }
    let original = state.original.take();
    state.ours = None;
    state.current = None;
    clean_up(&state);
    if let Some(o) = original {
        let _ = std::fs::remove_file(o);
    }
    state
}

/// Deletes stills the lock screen doesn't use any more (Windows keeps its own copy, but the
/// current one stays for reference).
fn clean_up(state: &LockState) {
    let Ok(files) = std::fs::read_dir(folder()) else { return };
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
}
