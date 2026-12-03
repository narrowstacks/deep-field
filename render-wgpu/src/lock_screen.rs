//! The lock screen still (deepfield_core::still), opt-in through `lock_screen_still`. The
//! Mac keeps a still as each screen's desktop picture, which its lock screen shows. Windows has a
//! lock screen picture of its own, so the still goes there instead, through WinRT's `LockScreen`
//! (one picture for every display, rendered at the primary display's size).
//!
//! Before replacing the picture it keeps a copy of the one it replaces, and puts that back when
//! the setting is turned off. The still is re-rendered, a few seconds after the look of the scene
//! changes; a picture the user has since chosen in Windows' settings is left alone until they
//! press Set Now. Quitting leaves the still in place, which is the point: the setting is still
//! on, and the next launch would only set it again. Uninstalling puts the picture back
//! (`deepfield lock-screen restore`, which the installer runs).
//!
//! The wallpaper does the work, since it has the renderer and runs all the time. The Customize
//! window shows its status from `lock-screen.json` and asks for Set Now with a request file.

// Off Windows only the still itself is built (--snapshot --lock-screen); setting it is Windows'.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use deepfield_core::still::*;

use crate::config::WallpaperConfig;
use crate::renderer::Renderer;

pub fn folder() -> PathBuf {
    crate::config_store::dir().join("Lock Screen")
}

pub fn state_path() -> PathBuf {
    crate::config_store::dir().join("lock-screen.json")
}

/// Written by the Customize window's Set Now; the wallpaper picks it up within a second.
pub fn request_path() -> PathBuf {
    crate::config_store::dir().join("lock-screen-request")
}

/// What the wallpaper remembers between runs, and what it tells the Customize window.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LockState {
    /// a copy of the picture the still replaced, to put back
    pub original: Option<PathBuf>,
    /// Windows spotlight was choosing the lock screen picture when `original` was kept. Putting
    /// that copy back sets it as a fixed picture, so the user has to turn spotlight on again.
    pub spotlight: bool,
    /// A hash of the lock screen picture as Windows kept it after we set ours. Windows stores its
    /// own copy, so comparing the picture is the way to tell whether the user changed it since.
    pub ours: Option<u64>,
    /// Ours was set but couldn't be read back, so `ours` is unknown until the next read that
    /// works fills it in; until then the picture showing is taken as ours, since nothing says the
    /// user changed it, rather than kept as their original.
    pub ours_unread: bool,
    /// the still the lock screen shows
    pub current: Option<PathBuf>,
    /// The still being set: saved before it is set and cleared after, so one still here at the
    /// next job means that set didn't finish.
    pub setting: Option<PathBuf>,
    /// what was last done, or what went wrong
    pub status: String,
    /// a render is in flight
    pub busy: bool,
}

impl LockState {
    /// For showing the status. The wallpaper, which acts on it, reads it through `LockStateJson`
    /// instead.
    pub fn load() -> LockState {
        Self::read(&state_path())
    }

    /// A missing file is nothing done yet. One that doesn't read has the wallpaper leave the lock
    /// screen alone until it does, so its status says that, or the user would see nothing happen
    /// and not know why.
    fn read(path: &Path) -> LockState {
        let read = match std::fs::read(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return LockState::default(),
            Err(e) => Err(e.to_string()),
            Ok(b) => serde_json::from_slice(&b).map_err(|e| e.to_string()),
        };
        read.unwrap_or_else(|e| LockState {
            status: format!(
                "lock-screen.json in the settings folder doesn't read ({e}), so the lock screen is left alone until it \
                 does. Fix or delete it; a picture kept from before is in the Lock Screen folder."
            ),
            ..LockState::default()
        })
    }
}

/// lock-screen.json as the wallpaper keeps it (`saved::Saved`): one that doesn't read isn't taken
/// as "no picture kept", which would set the still over the user's picture with no copy kept, or
/// keep our own still as their original.
pub struct LockStateJson;

impl deepfield_core::saved::Format for LockStateJson {
    type Value = LockState;

    fn decode(bytes: &[u8]) -> Result<LockState, String> {
        serde_json::from_slice(bytes).map_err(|e| e.to_string())
    }

    fn encode(s: &LockState) -> Result<Vec<u8>, String> {
        serde_json::to_vec_pretty(s).map_err(|e| e.to_string())
    }
}

/// The still for a screen of size pixels, as RGBA rows (also --snapshot --lock-screen).
pub fn render_still(r: &Renderer, c: &WallpaperConfig, size: (u32, u32)) -> Vec<u8> {
    let (tw, th) = size;
    let p = StillPlan::new(c, tw, th);
    let (w, h) = (tw.div_ceil(p.factor), th.div_ceil(p.factor));
    let cells = crate::capture::render_cells(r, &p.config, w, h, p.time, false, &Default::default());
    crate::capture::upscaled(&cells, w, h, p.factor, tw, th, p.nearest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_that_does_not_read_says_so() {
        let dir = std::env::temp_dir().join(format!("deepfield-lock-state-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("lock-screen.json");
        assert_eq!(LockState::read(&path), LockState::default(), "missing is nothing done");
        std::fs::write(&path, "{ \"original\": ").unwrap();
        assert!(LockState::read(&path).status.contains("left alone"));
        std::fs::write(&path, r#"{"status": "Set at noon."}"#).unwrap();
        assert_eq!(LockState::read(&path).status, "Set at noon.");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
