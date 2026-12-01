//! The saved settings: %APPDATA%\DeepField\config.json, the same JSON keys as the macOS app's
//! WallpaperConfig, so a config exported from a Mac reads here (unknown keys are ignored).

use std::io;
use std::path::PathBuf;
use std::time::Duration;

use crate::config::WallpaperConfig;
use crate::store::{write_atomic, Watcher};

pub struct ConfigStore {
    pub config: WallpaperConfig,
    /// Why the file didn't read when it was loaded (the defaults stand in), to tell the user.
    pub unreadable: Option<String>,
    watch: Watcher,
    /// The file on disk didn't read, so the next save first copies it to `config.invalid.json`
    /// rather than leave nothing of someone's hand edits.
    keep_aside: bool,
}

pub fn dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("DeepField")
}

/// Through the saved-config loader, the one the Mac loads its saves with too: keys missing from
/// older saves take their defaults, and one bad value falls back alone instead of resetting
/// everything. None when there is no file.
fn parse(text: io::Result<String>) -> Result<Option<WallpaperConfig>, String> {
    match text {
        Ok(t) => WallpaperConfig::decode(&t).map(Some).ok_or_else(|| "it isn't valid settings JSON".to_string()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

impl ConfigStore {
    pub fn load() -> ConfigStore {
        Self::at(dir().join("config.json"))
    }

    pub fn at(path: PathBuf) -> ConfigStore {
        // another program may be partway through writing it, or hold it open for a moment (a new
        // watcher each time, since one reports a bad version only once)
        let mut watch = Watcher::new(path.clone());
        let mut read = watch.read(parse);
        for _ in 0..3 {
            if read.is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
            watch = Watcher::new(path.clone());
            read = watch.read(parse);
        }
        let unreadable = read.as_ref().err().cloned();
        let config = read.ok().flatten().flatten().unwrap_or_default();
        let mut store = ConfigStore { config, keep_aside: unreadable.is_some(), unreadable, watch };
        if !store.path().exists() {
            if let Err(e) = store.save() {
                eprintln!("deepfield: couldn't save {}: {e}", store.path().display());
            }
        }
        store
    }

    /// The saved settings, or the defaults, without writing anything (for the command line,
    /// which shouldn't create the file just by looking).
    pub fn saved() -> WallpaperConfig {
        let path = dir().join("config.json");
        let read = parse(std::fs::read_to_string(&path)).unwrap_or_else(|e| {
            eprintln!("deepfield: {} doesn't read ({e}); using the defaults", path.display());
            None
        });
        read.unwrap_or_default()
    }

    pub fn path(&self) -> &PathBuf {
        self.watch.path()
    }

    /// Where an unreadable config.json is kept before a save replaces it.
    pub fn invalid_path(&self) -> PathBuf {
        self.path().with_file_name("config.invalid.json")
    }

    pub fn save(&mut self) -> io::Result<()> {
        if self.keep_aside {
            match std::fs::copy(self.path(), self.invalid_path()) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => {
                    let msg = format!("couldn't keep a copy of the unreadable {}: {e}", self.path().display());
                    return Err(io::Error::new(e.kind(), msg));
                }
                _ => self.keep_aside = false,
            }
        }
        let text = serde_json::to_string_pretty(&self.config).map_err(io::Error::other)?;
        write_atomic(self.path(), &text)?;
        self.watch.mark_seen();
        Ok(())
    }

    /// Picks up edits made to the file by another program or by hand: Ok(true) when the config
    /// changed, Err (once per version of the file) when it doesn't read. An unreadable file keeps
    /// the config as it was, is read again on the next call, and is copied aside before the next
    /// save.
    pub fn reload_if_changed(&mut self) -> Result<bool, String> {
        match self.watch.read(parse) {
            Ok(Some(Some(c))) => {
                self.keep_aside = false;
                self.config = c;
                Ok(true)
            }
            // unchanged, or deleted (the next save writes it again)
            Ok(_) => Ok(false),
            Err(e) => {
                self.keep_aside = true;
                Err(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use crate::config::SceneKind;
    use crate::store::tests::{set_mtime, temp_dir};

    fn saved_scene(path: &Path) -> SceneKind {
        WallpaperConfig::decode(&std::fs::read_to_string(path).unwrap()).unwrap().scene
    }

    #[test]
    fn a_bad_edit_is_retried_and_a_fix_in_the_same_tick_is_read() {
        let dir = temp_dir("config-reload");
        let path = dir.join("config.json");
        let mut store = ConfigStore::at(path.clone());
        assert_eq!(store.reload_if_changed(), Ok(false));
        let mut c = store.config.clone();
        c.set_scene(SceneKind::GasGiant);
        let good = serde_json::to_string_pretty(&c).unwrap();
        // the same length, so only the contents tell them apart
        let bad = format!("{}x", &good[..good.len() - 1]);
        let t = std::time::SystemTime::now() + Duration::from_secs(5);
        std::fs::write(&path, &bad).unwrap();
        set_mtime(&path, t);
        assert!(store.reload_if_changed().is_err());
        assert_eq!(store.reload_if_changed(), Ok(false), "reported once");
        assert_ne!(store.config.scene, SceneKind::GasGiant);
        std::fs::write(&path, &good).unwrap();
        set_mtime(&path, t);
        assert_eq!(store.reload_if_changed(), Ok(true));
        assert_eq!(store.config.scene, SceneKind::GasGiant);
        // a good read means nothing to keep aside
        store.save().unwrap();
        assert!(!store.invalid_path().exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unreadable_file_is_kept_before_the_first_save() {
        let dir = temp_dir("config-invalid");
        let path = dir.join("config.json");
        std::fs::write(&path, "{ \"scene\": ").unwrap();
        let mut store = ConfigStore::at(path.clone());
        assert!(store.unreadable.is_some());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ \"scene\": ", "loading writes nothing");
        store.config.set_scene(SceneKind::GasGiant);
        store.save().unwrap();
        assert_eq!(std::fs::read_to_string(store.invalid_path()).unwrap(), "{ \"scene\": ");
        assert_eq!(saved_scene(&path), SceneKind::GasGiant);

        // the same for a bad hand edit picked up while running
        std::fs::write(&path, "oops").unwrap();
        set_mtime(&path, std::time::SystemTime::now() + Duration::from_secs(5));
        assert!(store.reload_if_changed().is_err());
        store.save().unwrap();
        assert_eq!(std::fs::read_to_string(store.invalid_path()).unwrap(), "oops");
        assert_eq!(saved_scene(&path), SceneKind::GasGiant);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_save_is_reported() {
        let dir = temp_dir("config-unwritable");
        std::fs::write(dir.join("not-a-folder"), "x").unwrap();
        let mut store = ConfigStore::at(dir.join("not-a-folder").join("config.json"));
        assert!(store.save().is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn its_own_save_is_not_a_change() {
        let dir = temp_dir("config-own");
        let mut store = ConfigStore::at(dir.join("config.json"));
        store.config.set_scene(SceneKind::GasGiant);
        store.save().unwrap();
        assert_eq!(store.reload_if_changed(), Ok(false));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
