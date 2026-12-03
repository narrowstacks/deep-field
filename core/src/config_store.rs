//! The saved settings: config.json in `dir()` (%APPDATA%\DeepField on Windows), the same JSON keys
//! as the macOS app's WallpaperConfig, so a config exported from a Mac reads here (unknown keys are ignored).

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

use crate::config::WallpaperConfig;
use crate::keys::Patch;
use crate::saved::{Format, Reload, SaveError, Saved, SavedFile, Unreadable};

/// Why `ConfigStore::patch` saved nothing, each with the reason to put after "couldn't save the
/// settings".
#[derive(Clone, Debug, PartialEq)]
pub enum PatchError {
    /// A value in the patch doesn't read; the settings are as they were.
    Rejected(String),
    /// The file couldn't be written; the change stands in `config`, the working copy, and is
    /// saved by the next save that works.
    Unsaved(String),
}

impl PatchError {
    pub fn reason(&self) -> &str {
        match self {
            PatchError::Rejected(e) | PatchError::Unsaved(e) => e,
        }
    }
}

/// The settings. `config` is the working copy everything reads and edits: the Customize window
/// holds its pending edits there, and the wallpaper the look it shows, so a change whose save
/// failed stays in it and is saved by the next save that works. What config.json holds, and what
/// happens to a file that doesn't read, is `saved::Saved`'s.
pub struct ConfigStore {
    pub config: WallpaperConfig,
    /// Why the file didn't read when it was loaded (the defaults stand in), to tell the user.
    pub unreadable: Option<String>,
    /// Where a save put the unreadable file it replaced, if one did, so the user can be told.
    pub kept_copy: Option<PathBuf>,
    /// An invalid file is kept as config.invalid.json (or a timestamped name beside it, when that
    /// holds an earlier copy) by the next save (`Saved::overwrite`), so a
    /// bad hand edit costs one change rather than every one after; a file that can't be read at
    /// all is never saved over.
    doc: Saved<ConfigJson>,
}

/// Which platform's folder conventions to follow. `dir` and `cache_dir` use the one this build
/// runs on; the resolvers take it as an argument so every convention is tested on any host.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Os {
    Windows,
    Mac,
    /// Linux and the other Unixes: the XDG base directories.
    Unix,
}

impl Os {
    pub const CURRENT: Os = if cfg!(windows) {
        Os::Windows
    } else if cfg!(target_os = "macos") {
        Os::Mac
    } else {
        Os::Unix
    };
}

/// A variable's value, ignoring an empty one. The XDG spec says a relative path in
/// `XDG_CONFIG_HOME` or `XDG_CACHE_HOME` is invalid and must be ignored too.
fn var(get: &impl Fn(&str) -> Option<OsString>, name: &str, absolute_only: bool) -> Option<PathBuf> {
    let p = PathBuf::from(get(name).filter(|v| !v.is_empty())?);
    (!absolute_only || p.is_absolute()).then_some(p)
}

/// Where the settings, presets, schedule and the like live: `%APPDATA%\DeepField` on Windows,
/// `$XDG_CONFIG_HOME/deepfield` (else `~/.config/deepfield`) on Linux, and
/// `~/Library/Application Support/DeepField` on the Mac (whose app keeps its own files there;
/// these stores aren't used on it). None when the variables that name the base folder are missing.
pub fn resolve_dir(os: Os, get: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    match os {
        Os::Windows => Some(var(&get, "APPDATA", false)?.join("DeepField")),
        Os::Mac => Some(var(&get, "HOME", true)?.join("Library/Application Support/DeepField")),
        Os::Unix => {
            let base = var(&get, "XDG_CONFIG_HOME", true).or_else(|| Some(var(&get, "HOME", true)?.join(".config")))?;
            Some(base.join("deepfield"))
        }
    }
}

/// Where downloaded data that can be fetched again lives: `$XDG_CACHE_HOME/deepfield` (else
/// `~/.cache/deepfield`) on Linux, `~/Library/Caches/DeepField` on the Mac. Windows keeps it in
/// the settings folder, where it has always been.
pub fn resolve_cache_dir(os: Os, get: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    match os {
        Os::Windows => resolve_dir(os, get),
        Os::Mac => Some(var(&get, "HOME", true)?.join("Library/Caches/DeepField")),
        Os::Unix => {
            let base = var(&get, "XDG_CACHE_HOME", true).or_else(|| Some(var(&get, "HOME", true)?.join(".cache")))?;
            Some(base.join("deepfield"))
        }
    }
}

/// Where the log is kept (`crate::log`): `~/Library/Logs/DeepField` on the Mac, where Console
/// finds it; `%LOCALAPPDATA%\DeepField\Logs` on Windows, which doesn't roam with the profile;
/// `$XDG_STATE_HOME/deepfield` (else `~/.local/state/deepfield`), the XDG home of logs, on Linux.
pub fn resolve_log_dir(os: Os, get: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    match os {
        Os::Windows => Some(var(&get, "LOCALAPPDATA", false)?.join("DeepField").join("Logs")),
        Os::Mac => Some(var(&get, "HOME", true)?.join("Library/Logs/DeepField")),
        Os::Unix => {
            let base = var(&get, "XDG_STATE_HOME", true).or_else(|| Some(var(&get, "HOME", true)?.join(".local/state")))?;
            Some(base.join("deepfield"))
        }
    }
}

/// The log folder, or why there isn't one.
pub fn try_log_dir() -> Result<PathBuf, String> {
    resolve_log_dir(Os::CURRENT, env).ok_or_else(|| {
        if Os::CURRENT == Os::Windows { "no log folder: LOCALAPPDATA isn't set to a folder".into() } else { missing(Os::CURRENT, "log") }
    })
}

fn env(name: &str) -> Option<OsString> {
    std::env::var_os(name)
}

/// The settings folder, or why there isn't one.
pub fn try_dir() -> Result<PathBuf, String> {
    resolve_dir(Os::CURRENT, env).ok_or_else(|| missing(Os::CURRENT, "settings"))
}

/// The cache folder, or why there isn't one.
pub fn try_cache_dir() -> Result<PathBuf, String> {
    resolve_cache_dir(Os::CURRENT, env).ok_or_else(|| missing(Os::CURRENT, "cache"))
}

fn missing(os: Os, what: &str) -> String {
    let vars = match os {
        Os::Windows => "APPDATA",
        Os::Mac => "HOME",
        Os::Unix => "HOME (or the XDG base folder variable)",
    };
    format!("no {what} folder: {vars} isn't set to a folder")
}

/// Where a folder that can't be had points: a path nothing can be created under, so a save
/// fails and says so. A temporary folder would be a guessable path another user could create
/// first, and the current directory would scatter files into whatever project a terminal is in.
fn unusable() -> PathBuf {
    PathBuf::from(if cfg!(windows) { "\\\\.\\NUL\\DeepField" } else { "/dev/null/deepfield" })
}

/// For callers that can't fail. Callers that can report an error use `try_dir`.
pub fn dir() -> PathBuf {
    try_dir().unwrap_or_else(|why| {
        crate::log_error!("{why}; settings won't be saved");
        unusable()
    })
}

/// See `resolve_cache_dir`; like `dir`, `unusable` when there is none.
pub fn cache_dir() -> PathBuf {
    try_cache_dir().unwrap_or_else(|why| {
        crate::log_warn!("{why}; downloads won't be cached");
        unusable()
    })
}

/// config.json, through the saved-config loader, the one the Mac loads its saves with too: keys
/// missing from older saves take their defaults, and one bad value falls back alone instead of
/// resetting everything. A saved scene the app doesn't list (the parked Nebula) becomes Black
/// Hole (`show_listed_scene`); the Mac loads through here too (df_saved_read).
pub struct ConfigJson;

impl Format for ConfigJson {
    type Value = WallpaperConfig;

    fn decode(bytes: &[u8]) -> Result<WallpaperConfig, String> {
        let mut c = std::str::from_utf8(bytes)
            .ok()
            .and_then(WallpaperConfig::decode)
            .ok_or_else(|| "it isn't valid settings JSON".to_string())?;
        c.show_listed_scene();
        Ok(c)
    }

    fn encode(c: &WallpaperConfig) -> Result<Vec<u8>, String> {
        serde_json::to_string_pretty(c).map(String::into_bytes).map_err(|e| e.to_string())
    }
}

impl ConfigStore {
    /// Without a settings folder the store holds the defaults, says why in `unreadable` (for the
    /// tray and the command line to show), and refuses to save.
    pub fn load() -> ConfigStore {
        match try_dir() {
            Ok(d) => Self::at(d.join("config.json")),
            Err(why) => ConfigStore {
                config: WallpaperConfig::default(),
                unreadable: Some(why.clone()),
                kept_copy: None,
                doc: Saved::refusing(SavedFile::new(unusable().join("config.json")), why),
            },
        }
    }

    pub fn at(path: PathBuf) -> ConfigStore {
        // another program may be partway through writing it, or hold it open for a moment (a new
        // document each time, since one reports a bad version only once)
        let mut doc: Saved<ConfigJson> = Saved::open(SavedFile::new(path.clone()));
        for _ in 0..3 {
            if doc.unreadable().is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
            doc = Saved::open(SavedFile::new(path.clone()));
        }
        let mut store = ConfigStore {
            config: doc.value().clone(),
            unreadable: doc.unreadable().map(|u| u.reason().to_string()),
            kept_copy: None,
            doc,
        };
        if !store.path().exists() {
            if let Err(e) = store.save() {
                crate::log_error!("couldn't save {}: {e}", store.path().display());
            }
        }
        store
    }

    /// The saved settings, or the defaults, without writing anything (for the command line,
    /// which shouldn't create the file just by looking).
    pub fn saved() -> WallpaperConfig {
        let path = match try_dir() {
            Ok(d) => d.join("config.json"),
            Err(why) => {
                crate::log_warn!("{why}; using the defaults");
                return WallpaperConfig::default();
            }
        };
        let doc: Saved<ConfigJson> = Saved::open(SavedFile::new(path.clone()));
        if let Some(e) = doc.unreadable() {
            crate::log_warn!("{} doesn't read ({}); using the defaults", path.display(), e.reason());
        }
        doc.value().clone()
    }

    pub fn path(&self) -> &PathBuf {
        self.doc.storage().path()
    }

    /// Where the first unreadable config.json is kept before a save replaces it; a later one with
    /// other bytes goes beside it under a timestamped name (`kept_copy` says which).
    pub fn invalid_path(&self) -> PathBuf {
        self.doc.storage().copy_path()
    }

    /// What to tell the user about `e`, an error from loading or reloading, in a tray tooltip's
    /// room: what happens to the file next.
    pub fn unreadable_note(&self, e: &str) -> String {
        if matches!(self.doc.unreadable(), Some(Unreadable::Blocked(_))) {
            format!("can't read config.json ({e}); not saving over it until it reads")
        } else {
            "config.json isn't valid; the next change keeps a copy of it first".to_string()
        }
    }

    /// What to tell the user after a good save: where an unreadable file went, if one was kept.
    pub fn kept_note(&self) -> Option<String> {
        let name = self.kept_copy.as_ref()?.file_name()?.to_string_lossy().into_owned();
        Some(format!("kept your unreadable settings as {name}"))
    }

    /// Saves `config`. An invalid file is kept aside first (`kept_copy`); one that can't be
    /// read at all isn't saved over.
    pub fn save(&mut self) -> io::Result<()> {
        match self.doc.overwrite(self.config.clone()) {
            Ok(kept) => {
                if let Some(path) = kept {
                    self.kept_copy = Some(PathBuf::from(path));
                }
                Ok(())
            }
            Err(SaveError::Unreadable(e)) => {
                Err(io::Error::other(format!("{e}; the settings file couldn't be read, so it isn't saved over")))
            }
            // the reason first: a tray tooltip has room for little else
            Err(SaveError::Copy(e)) => Err(io::Error::new(e.kind(), format!("{e} (keeping a copy of config.json)"))),
            Err(SaveError::Write(e)) => Err(e),
            // fixed by another program since it was read: the next reload shows that file
            Err(SaveError::Changed) => Err(io::Error::other("config.json changed while saving, so it isn't saved over; try again")),
        }
    }

    /// One writer's change, saved without losing another's: the file is read again if another
    /// program changed it since, `patch` (`keys::patch_between`) goes on top, and the result is
    /// saved. While the wallpaper runs it does this for everyone (`Request::Patch`), so it is the
    /// only process writing; otherwise each writer does it itself. The warnings are `deepfield
    /// set`'s, for values that were clamped. On an error nothing is saved; a patch that doesn't
    /// apply leaves the config as the file had it.
    pub fn patch(&mut self, patch: &Patch) -> Result<Vec<String>, PatchError> {
        // an unreadable file keeps the config as it was, and `save` says what happens to it
        let _ = self.reload_if_changed();
        let (config, warnings) = crate::keys::apply_patch(patch, &self.config).map_err(PatchError::Rejected)?;
        self.config = config;
        self.save().map_err(|e| PatchError::Unsaved(e.to_string()))?;
        Ok(warnings)
    }

    /// Picks up edits made to the file by another program or by hand: Ok(true) when the config
    /// changed, Err (once per version of the file) when it doesn't read. An unreadable file keeps
    /// the config as it was and is read again on the next call; one that isn't valid is copied
    /// aside before the next save, and one that can't be read at all blocks saves until it reads.
    pub fn reload_if_changed(&mut self) -> Result<bool, String> {
        match self.doc.reload() {
            Reload::Changed(_) => {
                self.config = self.doc.value().clone();
                Ok(true)
            }
            // deleted: the config stands, and the next save writes it again
            Reload::Gone(_) | Reload::Unchanged => Ok(false),
            Reload::Unreadable(e) => Err(e),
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
        // the first copy stands; this one goes beside it, and the note names it
        assert_eq!(std::fs::read_to_string(store.invalid_path()).unwrap(), "{ \"scene\": ");
        let second = store.kept_copy.clone().unwrap();
        assert_ne!(second, store.invalid_path());
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "oops");
        let name = second.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("config.invalid-") && store.kept_note().unwrap().ends_with(&name));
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
    fn two_writers_patching_keep_both_changes() {
        let dir = temp_dir("config-patch");
        let path = dir.join("config.json");
        let mut a = ConfigStore::at(path.clone());
        let mut b = ConfigStore::at(path.clone());
        // A saves bloom; B, which loaded before that, patches the pixel size
        a.config.bloom = 0.61;
        a.save().unwrap();
        let mut wanted = b.config.clone();
        wanted.pixel_size = 5;
        assert_eq!(b.patch(&crate::keys::patch_between(&b.config, &wanted)), Ok(vec![]));
        // and A, still holding its old copy, patches a scene switch
        let mut wanted = a.config.clone();
        wanted.set_scene(SceneKind::GasGiant);
        a.patch(&crate::keys::patch_between(&a.config, &wanted)).unwrap();
        let saved = WallpaperConfig::decode(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!((saved.bloom, saved.pixel_size, saved.scene), (0.61, 5, SceneKind::GasGiant));
        assert_eq!(a.config, saved);
        // a patch that doesn't apply saves nothing
        let mut bad = Patch::new();
        bad.insert("bloom".into(), serde_json::json!("lots"));
        assert!(b.patch(&bad).is_err());
        assert_eq!(WallpaperConfig::decode(&std::fs::read_to_string(&path).unwrap()).unwrap(), saved);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_saved_unlisted_scene_loads_as_black_hole() {
        let dir = temp_dir("config-unlisted");
        let path = dir.join("config.json");
        let mut c = WallpaperConfig::default();
        c.tilt = 30.0;
        c.set_scene(SceneKind::Nebula);
        c.tilt = 12.0;
        std::fs::write(&path, serde_json::to_string_pretty(&c).unwrap()).unwrap();
        let mut store = ConfigStore::at(path.clone());
        assert_eq!(store.config.scene, SceneKind::BlackHole);
        // switched to as picking it does: each keeps its own tilt
        assert_eq!((store.config.tilt, store.config.scene_tilt.get("nebula")), (30.0, Some(&12.0)));
        // a reload reads it the same way
        c.fps += 1;
        std::fs::write(&path, serde_json::to_string_pretty(&c).unwrap()).unwrap();
        set_mtime(&path, std::time::SystemTime::now() + Duration::from_secs(5));
        assert_eq!(store.reload_if_changed(), Ok(true));
        assert_eq!(store.config.scene, SceneKind::BlackHole);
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

    /// A fake environment, so these tests don't touch the real one (and can't race each other).
    fn vars<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |name| pairs.iter().find(|(k, _)| *k == name).map(|(_, v)| OsString::from(*v))
    }

    // the Unix conventions need absolute `/` paths, which Windows doesn't count as absolute
    #[cfg(not(windows))]
    #[test]
    fn xdg_folders_win_when_set_and_home_stands_in_when_not() {
        let set = [("XDG_CONFIG_HOME", "/x/cfg"), ("XDG_CACHE_HOME", "/x/cache"), ("HOME", "/home/a")];
        assert_eq!(resolve_dir(Os::Unix, vars(&set)), Some(PathBuf::from("/x/cfg/deepfield")));
        assert_eq!(resolve_cache_dir(Os::Unix, vars(&set)), Some(PathBuf::from("/x/cache/deepfield")));
        let home = [("HOME", "/home/a")];
        assert_eq!(resolve_dir(Os::Unix, vars(&home)), Some(PathBuf::from("/home/a/.config/deepfield")));
        assert_eq!(resolve_cache_dir(Os::Unix, vars(&home)), Some(PathBuf::from("/home/a/.cache/deepfield")));
        // an empty or relative XDG value is ignored, as the spec says
        let bad = [("XDG_CONFIG_HOME", ""), ("XDG_CACHE_HOME", "rel/cache"), ("HOME", "/home/a")];
        assert_eq!(resolve_dir(Os::Unix, vars(&bad)), Some(PathBuf::from("/home/a/.config/deepfield")));
        assert_eq!(resolve_cache_dir(Os::Unix, vars(&bad)), Some(PathBuf::from("/home/a/.cache/deepfield")));
    }

    #[test]
    fn no_base_folder_is_an_error_not_the_current_directory() {
        let none: [(&str, &str); 0] = [];
        for os in [Os::Windows, Os::Mac, Os::Unix] {
            assert_eq!(resolve_dir(os, vars(&none)), None, "{os:?}");
            assert_eq!(resolve_cache_dir(os, vars(&none)), None, "{os:?}");
        }
        let relative = [("HOME", "home"), ("XDG_CONFIG_HOME", "cfg")];
        assert_eq!(resolve_dir(Os::Unix, vars(&relative)), None);
        assert!(missing(Os::Unix, "settings").starts_with("no settings folder"));
    }

    #[test]
    fn windows_folders() {
        let roaming = "C:\\Users\\a\\AppData\\Roaming";
        let win = [("APPDATA", roaming), ("LOCALAPPDATA", "C:\\L"), ("HOME", "/ignored")];
        let expected = PathBuf::from(roaming).join("DeepField");
        assert_eq!(resolve_dir(Os::Windows, vars(&win)), Some(expected.clone()));
        // unchanged on Windows: the cache stays beside the settings
        assert_eq!(resolve_cache_dir(Os::Windows, vars(&win)), Some(expected));
    }

    #[cfg(not(windows))]
    #[test]
    fn mac_folders() {
        let mac = [("HOME", "/Users/a"), ("XDG_CONFIG_HOME", "/ignored")];
        assert_eq!(resolve_dir(Os::Mac, vars(&mac)), Some(PathBuf::from("/Users/a/Library/Application Support/DeepField")));
        assert_eq!(resolve_cache_dir(Os::Mac, vars(&mac)), Some(PathBuf::from("/Users/a/Library/Caches/DeepField")));
        assert_eq!(resolve_log_dir(Os::Mac, vars(&mac)), Some(PathBuf::from("/Users/a/Library/Logs/DeepField")));
    }

    #[test]
    fn log_folders() {
        let win = [("APPDATA", "C:\\R"), ("LOCALAPPDATA", "C:\\L")];
        assert_eq!(resolve_log_dir(Os::Windows, vars(&win)), Some(PathBuf::from("C:\\L").join("DeepField").join("Logs")));
        let none: [(&str, &str); 0] = [];
        for os in [Os::Windows, Os::Mac, Os::Unix] {
            assert_eq!(resolve_log_dir(os, vars(&none)), None, "{os:?}");
        }
        #[cfg(not(windows))]
        {
            assert_eq!(resolve_log_dir(Os::Unix, vars(&[("XDG_STATE_HOME", "/x/state"), ("HOME", "/home/a")])),
                       Some(PathBuf::from("/x/state/deepfield")));
            assert_eq!(resolve_log_dir(Os::Unix, vars(&[("HOME", "/home/a")])), Some(PathBuf::from("/home/a/.local/state/deepfield")));
        }
    }

    /// Whatever the environment, the folders are never the current directory.
    #[test]
    fn the_real_folders_are_absolute() {
        assert!(dir().is_absolute() && cache_dir().is_absolute());
    }
}
