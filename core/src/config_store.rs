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
    /// Where a save put the unreadable file it replaced, if one did, so the user can be told.
    pub kept_copy: Option<PathBuf>,
    watch: Watcher,
    /// The file on disk isn't valid settings, so the next save first copies it to
    /// `config.invalid.json` rather than leave nothing of someone's hand edits.
    keep_aside: bool,
    /// The file couldn't be read at all (locked, no permission): its contents are unknown and may
    /// be fine, so nothing is saved over it until a read works.
    blocked: Option<String>,
}

pub fn dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("DeepField")
}

/// Why config.json didn't read.
#[derive(Clone, Debug, PartialEq)]
enum Unreadable {
    /// read, but not valid settings
    Invalid,
    /// not read at all
    Io(String),
}

impl std::fmt::Display for Unreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Unreadable::Invalid => write!(f, "it isn't valid settings JSON"),
            Unreadable::Io(e) => write!(f, "{e}"),
        }
    }
}

/// Through the saved-config loader, the one the Mac loads its saves with too: keys missing from
/// older saves take their defaults, and one bad value falls back alone instead of resetting
/// everything. None when there is no file.
fn parse(text: io::Result<String>) -> Result<Option<WallpaperConfig>, Unreadable> {
    match text {
        Ok(t) => WallpaperConfig::decode(&t).map(Some).ok_or(Unreadable::Invalid),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Unreadable::Io(e.to_string())),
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
        let mut store = ConfigStore {
            config: WallpaperConfig::default(),
            unreadable: None,
            kept_copy: None,
            watch,
            keep_aside: false,
            blocked: None,
        };
        match read {
            Ok(c) => store.config = c.flatten().unwrap_or_default(),
            Err(e) => {
                store.unreadable = Some(e.to_string());
                store.note_unreadable(e);
            }
        }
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

    /// What to tell the user about `e`, an error from loading or reloading, in a tray tooltip's
    /// room: what happens to the file next.
    pub fn unreadable_note(&self, e: &str) -> String {
        if self.blocked.is_some() {
            format!("can't read config.json ({e}); not saving over it until it reads")
        } else {
            "config.json isn't valid; the next change keeps it as config.invalid.json".to_string()
        }
    }

    /// What to tell the user after a good save: where an unreadable file went, if one was kept.
    pub fn kept_note(&self) -> Option<String> {
        self.kept_copy.as_ref().map(|_| "kept your unreadable settings as config.invalid.json".to_string())
    }

    fn note_unreadable(&mut self, e: Unreadable) {
        match e {
            Unreadable::Invalid => self.keep_aside = true,
            Unreadable::Io(e) => self.blocked = Some(e),
        }
    }

    pub fn save(&mut self) -> io::Result<()> {
        if let Some(e) = &self.blocked {
            return Err(io::Error::other(format!("{e}; the settings file couldn't be read, so it isn't saved over")));
        }
        if self.keep_aside {
            match std::fs::copy(self.path(), self.invalid_path()) {
                Ok(_) => self.kept_copy = Some(self.invalid_path()),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                // the reason first: a tray tooltip has room for little else
                Err(e) => return Err(io::Error::new(e.kind(), format!("{e} (keeping a copy of config.json)"))),
            }
            self.keep_aside = false;
        }
        let text = serde_json::to_string_pretty(&self.config).map_err(io::Error::other)?;
        write_atomic(self.path(), &text)?;
        self.watch.mark_seen();
        Ok(())
    }

    /// Picks up edits made to the file by another program or by hand: Ok(true) when the config
    /// changed, Err (once per version of the file) when it doesn't read. An unreadable file keeps
    /// the config as it was and is read again on the next call; one that isn't valid is copied
    /// aside before the next save, and one that can't be read at all blocks saves until it reads.
    pub fn reload_if_changed(&mut self) -> Result<bool, String> {
        match self.watch.read(parse) {
            Ok(Some(c)) => {
                self.keep_aside = false;
                self.blocked = None;
                // None: deleted, and the next save writes it again
                Ok(c.map(|c| self.config = c).is_some())
            }
            Ok(None) => Ok(false),
            Err(e) => {
                let msg = e.to_string();
                self.note_unreadable(e);
                Err(msg)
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
        assert_eq!(store.kept_copy, None);
        store.save().unwrap();
        assert_eq!(store.kept_copy, Some(store.invalid_path()));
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
        let folder = dir.join("DeepField");
        let mut store = ConfigStore::at(folder.join("config.json"));
        assert!(store.unreadable.is_none() && folder.join("config.json").exists());
        // the folder replaced by a file, which no system can write a file inside
        std::fs::remove_dir_all(&folder).unwrap();
        std::fs::write(&folder, "x").unwrap();
        assert!(store.save().is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_never_saved_over() {
        let dir = temp_dir("config-blocked");
        let path = dir.join("config.json");
        // a folder in its place: opening it to read fails on every system, as a lock would
        std::fs::create_dir(&path).unwrap();
        let mut store = ConfigStore::at(path.clone());
        assert!(store.unreadable.is_some());
        assert!(store.save().is_err());
        assert_eq!(store.reload_if_changed(), Ok(false), "reported at load, retried quietly");
        assert!(store.save().is_err(), "still refused");
        assert!(path.is_dir() && !store.invalid_path().exists());
        // once it reads, saves work again
        std::fs::remove_dir(&path).unwrap();
        let mut c = WallpaperConfig::default();
        c.set_scene(SceneKind::GasGiant);
        std::fs::write(&path, serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(store.reload_if_changed(), Ok(true));
        store.config.pixel_size += 1;
        store.save().unwrap();
        assert_eq!(saved_scene(&path), SceneKind::GasGiant);
        assert!(!store.invalid_path().exists());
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
