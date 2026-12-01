//! The lock screen still (`deepfield_render::lock_screen` renders it), set as Windows' own lock
//! screen picture through WinRT by the wallpaper process.

#![cfg_attr(not(windows), allow(dead_code, unused_imports))]

pub use deepfield_render::lock_screen::*;

use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use crate::config::WallpaperConfig;
use crate::recovery::{StillRetries, StillRetry, STILL_RETRY};
use crate::renderer::Renderer;

const LEFT_ALONE: &str = "Not updated: you chose another lock screen picture. Use Set Now to replace it.";

/// FNV-1a, enough to tell one picture from another.
fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3))
}

// MARK: WinRT

#[cfg(windows)]
mod winrt {
    use windows::core::HSTRING;
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::DataReader;
    use windows::System::UserProfile::LockScreen;
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

    /// WinRT on this thread, which the blocking calls below need.
    pub fn init() {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
    }

    /// The lock screen picture's bytes as Windows keeps them.
    pub fn current_image() -> Result<Vec<u8>, String> {
        let read = || -> windows::core::Result<Vec<u8>> {
            let stream = LockScreen::GetImageStream()?;
            let size = stream.Size()? as u32;
            let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
            reader.LoadAsync(size)?.get()?;
            let mut buf = vec![0u8; size as usize];
            reader.ReadBytes(&mut buf)?;
            Ok(buf)
        };
        read().map_err(|e| e.message().to_string())
    }

    pub fn set_image(path: &std::path::Path) -> Result<(), String> {
        let set = || -> windows::core::Result<()> {
            let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?.get()?;
            LockScreen::SetImageFileAsync(&file)?.get()
        };
        set().map_err(|e| e.message().to_string())
    }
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
#[cfg(windows)]
enum Job {
    /// a still is being rendered, for the Customize window's status
    Busy,
    /// a rendered still to save and set, and whether to replace a picture the user chose
    Set { rgba: Vec<u8>, width: u32, height: u32, force: bool },
    /// the render failed, with the status to show
    Failed(&'static str),
    Restore,
}

#[cfg(windows)]
pub struct LockScreenStill {
    was_enabled: bool,
    last_look: WallpaperConfig,
    due: Option<(Instant, bool)>,
    retries: StillRetries,
    jobs: Sender<Job>,
}

#[cfg(windows)]
impl LockScreenStill {
    pub fn start(c: &WallpaperConfig) -> LockScreenStill {
        let (jobs, job_rx) = mpsc::channel::<Job>();
        // the WinRT calls block, and a still's PNG takes a moment to write
        std::thread::Builder::new()
            .name("lock screen".into())
            .spawn(move || worker(job_rx))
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


#[cfg(windows)]
fn worker(jobs: Receiver<Job>) {
    winrt::init();
    for job in jobs {
        let state = match job {
            Job::Busy => {
                let mut s = LockState::load();
                s.busy = true;
                s.status.clear();
                s
            }
            Job::Set { rgba, width, height, force } => set_still(&rgba, width, height, force),
            Job::Failed(status) => {
                let mut s = LockState::load();
                s.busy = false;
                s.status = status.into();
                s
            }
            Job::Restore => {
                let s = restore_original();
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
#[cfg(windows)]
fn set_still(rgba: &[u8], width: u32, height: u32, force: bool) -> LockState {
    let mut state = LockState::load();
    state.busy = false;
    let shown = match winrt::current_image() {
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
    if let Err(e) = crate::capture::write_png(&path.to_string_lossy(), width, height, rgba) {
        state.status = format!("Couldn't make the still: {e}");
        return state;
    }
    if let Err(e) = winrt::set_image(&path) {
        let _ = std::fs::remove_file(&path);
        state.status = format!("Couldn't set the lock screen picture: {e}");
        return state;
    }
    state.ours = winrt::current_image().ok().map(|b| hash(&b));
    state.current = Some(path);
    state.status = format!("Set at {}.", crate::schedule::local_time_string(crate::schedule::now()));
    clean_up(&state);
    state
}

/// Puts back the picture the still replaced, if the still is still showing. If the user has
/// since chosen another, there's nothing to put back.
#[cfg(windows)]
fn restore_original() -> LockState {
    let mut state = LockState::load();
    state.busy = false;
    if state.original.is_none() && state.current.is_none() {
        return state;
    }
    let ours = winrt::current_image().ok().is_some_and(|b| Some(hash(&b)) == state.ours);
    state.status.clear();
    if ours {
        match &state.original {
            Some(original) if original.exists() => match winrt::set_image(original) {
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
#[cfg(windows)]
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

#[cfg(all(test, windows))]
mod system_tests {
    /// Reads (never sets) this machine's lock screen picture through WinRT. Ignored by default
    /// since it depends on the machine: `cargo test --lib -- --ignored lock_screen`.
    #[test]
    #[ignore]
    fn reads_the_lock_screen_picture() {
        super::winrt::init();
        let bytes = super::winrt::current_image().expect("lock screen picture");
        assert!(bytes.len() > 1000, "only {} bytes", bytes.len());
        println!("{} bytes, .{}", bytes.len(), super::image_extension(&bytes));
    }
}
