//! Saved customizations: everything about the look, but not the machine's own settings. Both apps
//! apply them and read and write their files here (the Mac through crates/ffi/src/presets.rs). Each
//! platform keeps them in presets.json in `config_store::dir()` (%APPDATA%\DeepField on Windows), a list in the Mac's own format (`{"id",
//! "name", "config", "includesPlace"}`); both import and export `.deepfield` files (`{"format":
//! "deep-field-preset", "version": 1, "name", "config", "includesPlace"}`).

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::config::WallpaperConfig;
use crate::tr;
use crate::config_store::dir;
use crate::saved::{Format, OnInvalid, Reload, SaveError, Saved, SavedFile, State, Storage, Unreadable};

pub const FILE_EXTENSION: &str = "deepfield";

/// `Deserialize` reads one as an app holds it in memory (the Mac hands its presets over as JSON),
/// with no migrations; saved entries and files go through the lenient `from_json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserPreset {
    /// A UUID string, as Swift's `UUID` encodes.
    pub id: String,
    pub name: String,
    pub config: WallpaperConfig,
    /// Whether applying it also moves Live Earth to its place, which can be someone's own location.
    #[serde(default)]
    pub includes_place: bool,
}

/// A fresh random (version 4) UUID in Swift's uppercase form.
pub fn new_id() -> String {
    let mut b = [0u8; 16];
    if getrandom::fill(&mut b).is_err() {
        // only if the OS has no randomness to give: the clock is unique enough for a list kept
        // on one machine
        let n = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        b = n.to_be_bytes();
    }
    uuid_text(b, 4)
}

/// `b` as a UUID of `version`, in Swift's uppercase form.
fn uuid_text(mut b: [u8; 16], version: u8) -> String {
    b[6] = (b[6] & 0x0f) | (version << 4);
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02X}")).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

/// Whether `s` is a UUID as Swift's `UUID(uuidString:)` reads one: 8-4-4-4-12 hex digits, either case.
fn is_uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { c == b'-' } else { c.is_ascii_hexdigit() })
}

/// A saved id the Mac can hold: `id` if it's a UUID, else a UUID made from it (a hand-edited file
/// can have any string), as 0.4.10 replaced one. Made from the text rather than at random, so a
/// list read again (Windows reads presets.json on every change) gives the preset the same id.
pub(crate) fn usable_id(id: &str) -> String {
    if is_uuid(id) {
        return id.to_string();
    }
    // FNV-1a, twice from different starting points for 128 bits; version 8 marks a made-up UUID
    let fnv = |seed: u64| id.bytes().fold(seed, |h, c| (h ^ c as u64).wrapping_mul(0x0000_0100_0000_01b3));
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&fnv(0xcbf2_9ce4_8422_2325).to_be_bytes());
    b[8..].copy_from_slice(&fnv(0x6c62_272e_07bb_0142).to_be_bytes());
    uuid_text(b, 8)
}

impl WallpaperConfig {
    /// `self` at `other`'s place for Live Earth. Presets and preset files leave the place out
    /// unless asked: it can be where someone is.
    pub fn with_place_of(&self, other: &WallpaperConfig) -> WallpaperConfig {
        let mut c = self.clone();
        c.home_latitude = other.home_latitude;
        c.home_longitude = other.home_longitude;
        c.home_from_device = other.home_from_device;
        c
    }

    /// `self` with the active scene's own image entry brought up to date. That entry is only
    /// written as the scene is left, so until then it can hold an older copy nothing reads, which
    /// shouldn't make two configs with the same settings compare different.
    pub fn with_own_image_current(&self) -> WallpaperConfig {
        let mut c = self.clone();
        if c.has_own_image(c.scene) {
            let img = c.image();
            c.scene_image.insert(c.scene.raw().to_string(), img);
        }
        c
    }
}

impl UserPreset {
    pub fn new(name: &str, config: WallpaperConfig) -> UserPreset {
        UserPreset { id: new_id(), name: name.to_string(), config, includes_place: false }
    }

    /// `config` with the machine's own settings taken from `current`.
    pub fn applied(&self, current: &WallpaperConfig) -> WallpaperConfig {
        let mut c = if self.includes_place { self.config.clone() } else { self.config.with_place_of(current) };
        c.fps = current.fps;
        c.lock_screen_still = current.lock_screen_still;
        c.lock_screen_smooth = current.lock_screen_smooth;
        c.reduce_motion = current.reduce_motion;
        c.phone_framing = None;
        c.sanitized()
    }

    /// Whether `current` is this preset's look, so the menus show it as the current one.
    pub fn matches(&self, current: &WallpaperConfig) -> bool {
        self.applied(current).with_own_image_current() == current.with_own_image_current()
    }

    /// Reads one from a saved list entry or a `.deepfield` file, through the config's lenient
    /// decoder, so one saved by an older or newer version still loads.
    pub fn from_json(dict: &Map<String, Value>) -> Option<UserPreset> {
        let mut config = WallpaperConfig::decode(&dict.get("config")?.to_string())?;
        // a file never makes someone else's computer use its location
        if dict.contains_key("format") {
            config.home_from_device = false;
        }
        let name = dict.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("Imported");
        let id = dict.get("id").and_then(Value::as_str).map(usable_id).unwrap_or_else(new_id);
        let includes_place = dict.get("includesPlace").and_then(Value::as_bool).unwrap_or(false);
        Some(UserPreset { id, name: name.to_string(), config, includes_place })
    }

    /// A `.deepfield` file. Without `include_place` it holds the default place; with it, the place
    /// is a fixed one, since following the device would mean someone else's.
    pub fn file_data(&self, include_place: bool) -> String {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct PresetFile<'a> {
            format: &'static str,
            version: i32,
            name: &'a str,
            config: WallpaperConfig,
            includes_place: bool,
        }
        let mut config =
            if include_place { self.config.clone() } else { self.config.with_place_of(&WallpaperConfig::default()) };
        config.home_from_device = false;
        let file = PresetFile { format: "deep-field-preset", version: 1, name: &self.name, config, includes_place: include_place };
        // through text first, where 32-bit colors print short (0.334, not the 0.33399999141693115
        // a Value's 64-bit numbers would show), then a Value, whose maps are sorted, as the Mac
        // wrote with .sortedKeys
        let text = serde_json::to_string(&file).unwrap_or_default();
        let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        serde_json::to_string_pretty(&value).unwrap_or_default()
    }
}

/// Reads a `.deepfield` (or JSON) file as a preset.
pub fn read_file(path: &Path) -> Result<UserPreset, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(d)) => UserPreset::from_json(&d),
        _ => None,
    }
    .ok_or(format!("{} isn't a Deep Field preset", path.display()))
}

/// Whether the saved preset name `saved` is the name someone typed, the Mac's rule everywhere
/// (menus, Customize, the command line): ignoring case with full case folding ("STRASSE" is
/// "Straße") and the space around what was typed. Saved names are compared as they are.
pub fn same_name(saved: &str, typed: &str) -> bool {
    crate::keys::same_name(saved, typed.trim())
}

/// The preset in `list` called `name`, by `same_name`.
pub fn named<'a>(list: &'a [UserPreset], name: &str) -> Option<&'a UserPreset> {
    list.iter().find(|p| same_name(&p.name, name))
}

/// The user's presets, read from and written to presets.json on every change, so the wallpaper's
/// tray menu and the Customize window see each other's edits. A file that doesn't read is never
/// saved over (on the Mac one that read but isn't a list is kept aside first: `keeping_copies`),
/// and an edit changes the list only once it is written (`saved::Saved`).
pub struct PresetStore<S: Storage = SavedFile> {
    doc: Saved<PresetsJson, S>,
}

/// What presets.json holds: the presets, and the entries this build can't read (a newer
/// version's, say), as the JSON they were, with their place in the file. Every save writes them
/// back as they were.
#[derive(Clone, Debug, Default, PartialEq)]
struct PresetList {
    presets: Vec<UserPreset>,
    unread: Vec<(usize, Value)>,
}

/// presets.json: the list, one entry at a time so an entry that doesn't read is set aside alone.
struct PresetsJson;

impl Format for PresetsJson {
    type Value = PresetList;

    /// Err when the file isn't a list at all.
    fn decode(bytes: &[u8]) -> Result<PresetList, String> {
        let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
        // a file with nothing in it (a crash between creating and writing, or emptied by hand)
        // holds no presets to lose
        if text.trim().is_empty() {
            return Ok(PresetList::default());
        }
        match serde_json::from_str::<Value>(text).map_err(|e| e.to_string())? {
            Value::Array(a) => {
                let mut l = PresetList::default();
                for (i, v) in a.into_iter().enumerate() {
                    match v.as_object().and_then(UserPreset::from_json) {
                        Some(mut p) => {
                            // an entry with no id gets one made from its place and name, not a
                            // random one, so every read of the file (the tray's, Customize's)
                            // gives it the same id
                            if !v.get("id").is_some_and(Value::is_string) {
                                p.id = usable_id(&format!("#{i}:{}", p.name));
                            }
                            l.presets.push(p)
                        }
                        None => l.unread.push((i, v)),
                    }
                }
                Ok(l)
            }
            _ => Err("it isn't a list of presets".into()),
        }
    }

    /// The list, with the unread entries back where they were.
    fn encode(l: &PresetList) -> Result<Vec<u8>, String> {
        let mut entries: Vec<Value> =
            l.presets.iter().map(|p| serde_json::to_value(p).map_err(|e| e.to_string())).collect::<Result<_, _>>()?;
        // each unread entry at its old place, or at the end if the list is shorter now
        for (i, v) in &l.unread {
            entries.insert((*i).min(entries.len()), v.clone());
        }
        serde_json::to_string_pretty(&entries).map(String::into_bytes).map_err(|e| e.to_string())
    }
}

impl PresetStore {
    pub fn load() -> PresetStore {
        Self::at(dir().join("presets.json"))
    }

    pub fn at(path: PathBuf) -> PresetStore {
        Self::open(SavedFile::new(path))
    }
}

impl<S: Storage> PresetStore<S> {
    /// presets.json as Windows keeps it: a file that read but isn't a list blocks saves until the
    /// user fixes or moves it, since they can, and would rather not lose what is in it.
    pub fn open(storage: S) -> PresetStore<S> {
        PresetStore { doc: Saved::open(storage, OnInvalid::Refuse) }
    }

    /// For a store whose user can't fix the stored list by hand (the Mac's UserDefaults, read just
    /// before through `saved::Handed`): a list that read but isn't one is kept aside by the next
    /// save and replaced, rather than blocking every save.
    pub fn keeping_copies(storage: S) -> PresetStore<S> {
        PresetStore { doc: Saved::open(storage, OnInvalid::KeepCopy) }
    }

    /// The presets as last read or saved.
    pub fn presets(&self) -> &[UserPreset] {
        &self.doc.value().presets
    }

    /// What the last read found.
    pub fn state(&self) -> &State {
        self.doc.state()
    }

    /// The storage, for a caller that stores what was decided itself (`saved::Handed`).
    pub fn into_storage(self) -> S {
        self.doc.into_storage()
    }

    fn name(&self) -> String {
        self.doc.storage().name()
    }

    /// Picks up changes another program made; true when the list changed. A file that doesn't
    /// read keeps the list as it was (and stops saves over it) and is read again next time.
    pub fn reload_if_changed(&mut self) -> bool {
        let was = self.doc.unreadable().map(|u| u.reason().to_string());
        match self.doc.reload() {
            // the menus show the problem line, so a file that reads again is a change too
            Reload::Changed(before) | Reload::Gone(before) => before != *self.doc.value() || was.is_some(),
            Reload::Unchanged => false,
            Reload::Unreadable(e) => was.as_ref() != Some(&e),
        }
    }

    /// What to tell the user when the file holds entries this build can't read or doesn't read
    /// at all; None when all is well.
    pub fn problem(&self) -> Option<String> {
        if let Some(u) = self.doc.unreadable() {
            // a list kept aside by the next save is no reason to stop saving
            return Some(match (u, self.doc.on_invalid()) {
                (Unreadable::Invalid { reason, .. }, OnInvalid::KeepCopy) => {
                    tr!("saved-presets-invalid", file = &self.name(), reason = &reason.to_string())
                }
                _ => tr!("saved-presets-blocked", file = &self.name(), reason = &u.reason().to_string()),
            });
        }
        match self.doc.value().unread.len() {
            0 => None,
            n => Some(tr!("saved-presets-unread", count = n as f64, file = &self.name())),
        }
    }

    /// Why a save wrote nothing, as the menus and the command line show it.
    fn failed(&self, e: SaveError) -> String {
        tr!("saved-presets-save-failed", file = &self.name(), error = &e.describe("it"))
    }

    /// An edit of the list as the file has it now (`Saved::edit`), so it lands on another
    /// program's change rather than on an older copy (the Customize window and the tray each hold
    /// one). `change` edits the list it is given; the list is written only if it changed, and
    /// becomes the list in memory only once it is, so a failed save leaves the menus showing what
    /// the file holds.
    fn edit<T>(&mut self, change: impl FnOnce(&mut PresetList) -> Result<T, String>) -> Result<T, String> {
        let edited = self.doc.edit(|now| {
            let mut list = now.clone();
            let out = change(&mut list);
            let new = (out.is_ok() && list != *now).then_some(list);
            (new, out)
        });
        match edited {
            Ok((out, _)) => out,
            Err(e) => Err(self.failed(e)),
        }
    }

    /// Saves `config` under `name`, replacing a preset of the same name (which keeps its place
    /// option unless `include_place` is given).
    pub fn save_current(&mut self, name: &str, config: &WallpaperConfig, include_place: Option<bool>) -> Result<UserPreset, String> {
        self.edit(|list| {
            let trimmed = name.trim();
            let mut p = UserPreset::new(if trimmed.is_empty() { "Untitled" } else { trimmed }, config.clone());
            if list.unread_named(&p.name) {
                return Err(tr!("saved-presets-unread-named", name = &p.name));
            }
            p.includes_place = include_place.unwrap_or(false);
            if let Some(i) = list.presets.iter().position(|q| same_name(&q.name, &p.name)) {
                p.id = list.presets[i].id.clone();
                p.includes_place = include_place.unwrap_or(list.presets[i].includes_place);
                list.presets[i] = p.clone();
            } else {
                list.presets.push(p.clone());
            }
            Ok(p)
        })
    }

    /// Every preset at once (the command line works out the list in
    /// deepfield_core::cli::service; the Mac hands over the one it holds). `list` was worked out
    /// from `presets`, so it is refused when the file holds something else now (`Saved::edit_seen`):
    /// another program's change since, or the real list of a file that didn't read when this
    /// store was made, which `list` would replace whole. Entries this build can't read are written
    /// back as ever.
    pub fn replace(&mut self, list: Vec<UserPreset>) -> Result<(), String> {
        self.doc
            .edit_seen(|now| (Some(PresetList { presets: list, unread: now.unread.clone() }), ()))
            .map(|_| ())
            .map_err(|e| self.failed(e))
    }

    /// The preset keeps the place it was saved with either way, so this can be switched back.
    pub fn set_includes_place(&mut self, id: &str, on: bool) -> Result<(), String> {
        self.edit(|list| {
            if let Some(p) = list.presets.iter_mut().find(|p| p.id == id) {
                p.includes_place = on;
            }
            Ok(())
        })
    }

    pub fn delete(&mut self, id: &str) -> Result<(), String> {
        self.edit(|list| {
            list.presets.retain(|p| p.id != id);
            Ok(())
        })
    }

    /// Ok(false), changing nothing, when the name is empty or another preset has it.
    pub fn rename(&mut self, id: &str, name: &str) -> Result<bool, String> {
        self.edit(|list| {
            let trimmed = name.trim();
            if trimmed.is_empty() || named(&list.presets, trimmed).is_some_and(|o| o.id != id) || list.unread_named(trimmed) {
                return Ok(false);
            }
            let Some(p) = list.presets.iter_mut().find(|p| p.id == id) else { return Ok(false) };
            p.name = trimmed.to_string();
            Ok(true)
        })
    }

    /// The preset called `name`, ignoring case and surrounding space.
    pub fn named(&self, name: &str) -> Option<&UserPreset> {
        named(self.presets(), name)
    }

    pub fn by_id(&self, id: &str) -> Option<&UserPreset> {
        self.presets().iter().find(|p| p.id == id)
    }

    /// `base`, with a number if a preset already has it.
    pub fn unused_name(&self, base: &str) -> String {
        self.doc.value().unused_name(base)
    }

    /// The preset `config` matches, if any.
    pub fn current(&self, config: &WallpaperConfig) -> Option<&UserPreset> {
        self.presets().iter().find(|p| p.matches(config))
    }

    /// Reads a `.deepfield` file and adds it (a name already in use gets a number).
    pub fn import_file(&mut self, path: &Path) -> Result<UserPreset, String> {
        self.add(read_file(path)?)
    }

    /// Adds a preset read from a file (`read_file`), as a new one: a name already in use gets a
    /// number. Returns it as saved.
    pub fn add(&mut self, preset: UserPreset) -> Result<UserPreset, String> {
        self.edit(|list| {
            let mut p = preset;
            p.id = new_id();
            p.name = list.unused_name(&p.name);
            list.presets.push(p.clone());
            Ok(p)
        })
    }
}

impl PresetList {
    /// Whether an entry this build can't read is called `name` (it may still have a readable
    /// name), so a new or renamed preset doesn't take it.
    fn unread_named(&self, name: &str) -> bool {
        self.unread.iter().any(|(_, v)| v.get("name").and_then(Value::as_str).is_some_and(|n| same_name(n, name)))
    }

    /// `base`, with a number if a preset already has it.
    fn unused_name(&self, base: &str) -> String {
        let mut name = base.to_string();
        let mut n = 2;
        while named(&self.presets, &name).is_some() || self.unread_named(&name) {
            name = format!("{base} {n}");
            n += 1;
        }
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_keep_numbers_short() {
        let text = UserPreset::new("Short", WallpaperConfig::default()).file_data(false);
        assert!(text.contains("\"format\": \"deep-field-preset\""));
        assert!(!text.contains("0.33399999"), "a color written at 64-bit length");
        let v: Value = serde_json::from_str(&text).unwrap();
        let back = UserPreset::from_json(v.as_object().unwrap()).unwrap();
        assert_eq!(back.config, WallpaperConfig::default());
    }
    use crate::config::SceneKind;

    #[test]
    fn one_name_rule_for_the_store_and_the_command_line() {
        // the Mac's: full case folding, the typed name trimmed, saved names as they are
        let list = vec![UserPreset::new("Straße", WallpaperConfig::default()), UserPreset::new(" Spaced", WallpaperConfig::default())];
        assert_eq!(named(&list, " STRASSE ").map(|p| p.name.as_str()), Some("Straße"));
        assert!(named(&list, "spaced").is_none());
        assert!(named(&list, " spaced").is_none());
        let dir = std::env::temp_dir().join(format!("deepfield-presets-{}", std::process::id()));
        let mut store = PresetStore::at(dir.join("presets.json"));
        store.replace(list.clone()).unwrap();
        assert_eq!(store.named("strasse").map(|p| p.id.as_str()), Some(list[0].id.as_str()));
        let saved = store.save_current("STRASSE", &WallpaperConfig::default(), None).unwrap();
        assert_eq!((saved.id.as_str(), store.presets().len()), (list[0].id.as_str(), 2));
        let mut c = WallpaperConfig::default();
        assert!(crate::keys::apply_preset(" straße ", &dir.join("none"), &list, &mut c).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn presets_keep_the_machines_own_settings() {
        let mut look = WallpaperConfig::default();
        look.set_scene(SceneKind::Comet);
        look.tilt = 17.0;
        look.home_latitude = 51.5;
        look.fps = 60;
        let p = UserPreset::new("p", look.clone());
        let mut now = WallpaperConfig::default();
        now.fps = 30;
        now.home_latitude = -33.9;
        let a = p.applied(&now);
        assert_eq!((a.scene, a.tilt, a.fps, a.home_latitude), (SceneKind::Comet, 17.0, 30, -33.9));
        assert!(p.matches(&a));
        let mut with_place = p.clone();
        with_place.includes_place = true;
        assert_eq!(with_place.applied(&now).home_latitude, 51.5);
    }

    #[test]
    fn own_image_settings_compare_as_they_are() {
        // the active scene's own image entry is stale until the scene is left
        let mut c = WallpaperConfig::default();
        c.scene_image.insert(c.scene.raw().into(), c.image());
        c.shared_image = Some(c.image());
        let p = UserPreset::new("p", c.clone());
        c.bloom = 1.0;
        assert!(!p.matches(&c));
        let p = UserPreset::new("q", c.clone());
        assert!(p.matches(&c));
    }

    #[test]
    fn files_round_trip_and_leave_the_place_out() {
        let mut c = WallpaperConfig::default();
        c.set_scene(SceneKind::LiveEarth);
        c.home_latitude = 51.5;
        c.home_from_device = true;
        let p = UserPreset::new("Home", c);
        let text = p.file_data(false);
        assert!(text.contains("\"format\": \"deep-field-preset\""));
        let Value::Object(d) = serde_json::from_str(&text).unwrap() else { panic!() };
        let back = UserPreset::from_json(&d).unwrap();
        assert_eq!(back.name, "Home");
        assert_eq!(back.config.home_latitude, WallpaperConfig::default().home_latitude);
        assert!(!back.config.home_from_device && !back.includes_place);
        let Value::Object(d) = serde_json::from_str(&p.file_data(true)).unwrap() else { panic!() };
        let back = UserPreset::from_json(&d).unwrap();
        assert!(back.includes_place && back.config.home_latitude == 51.5 && !back.config.home_from_device);
    }

    #[test]
    fn an_id_that_isnt_a_uuid_becomes_one() {
        let read = |id: Value| {
            let v = serde_json::json!({"id": id, "name": "Odd", "config": {"bloom": 2}});
            UserPreset::from_json(v.as_object().unwrap()).unwrap().id
        };
        // a UUID stays as it is, in either case
        let upper = new_id();
        assert_eq!(read(upper.clone().into()), upper);
        assert_eq!(read(upper.to_lowercase().into()), upper.to_lowercase());
        // anything else gets a UUID, the same one each time it's read
        for odd in ["not-a-uuid", "", "E621E1F8-C36C-495A-93FC-0C247A3E6E5", "E621E1F8_C36C_495A_93FC_0C247A3E6E5F"] {
            let id = read(odd.into());
            assert!(is_uuid(&id) && id != odd, "{odd:?} read as {id:?}");
            assert_eq!(read(odd.into()), id);
        }
        assert_ne!(read("night".into()), read("day".into()));
        // as does an entry in a saved list
        let list = br#"[{"id": "night", "name": "Night", "config": {}}]"#;
        let l = PresetsJson::decode(list).unwrap();
        assert_eq!((l.presets.len(), l.presets[0].id.clone()), (1, read("night".into())));
        // a file's missing id or one that isn't a string gets a fresh one (it's given a new id anyway)
        assert!(is_uuid(&read(Value::Null)) && is_uuid(&read(7.into())));
        // a list entry's, one made from its place and name, the same on every read
        let list = br#"[{"name": "A", "config": {}}, {"id": 7, "name": "A", "config": {}}, {"name": "B", "config": {}}]"#;
        let ids = || PresetsJson::decode(list).unwrap().presets.into_iter().map(|p| p.id).collect::<Vec<_>>();
        let first = ids();
        assert_eq!(first, ids());
        assert!(first.iter().all(|id| is_uuid(id)));
        assert_eq!(first.iter().collect::<std::collections::BTreeSet<_>>().len(), 3, "{first:?}");
    }

    #[test]
    fn the_store_names_and_saves() {
        let path = std::env::temp_dir().join(format!("deepfield-presets-{}.json", new_id()));
        let mut s = PresetStore::at(path.clone());
        let c = WallpaperConfig::default();
        let a = s.save_current("  Night ", &c, Some(true)).unwrap();
        assert_eq!(a.name, "Night");
        // the same name, any case, replaces it and keeps its id and place option
        let b = s.save_current("night", &c, None).unwrap();
        assert_eq!((s.presets().len(), b.id.clone(), b.includes_place), (1, a.id.clone(), true));
        assert_eq!(s.unused_name("Night"), "Night 2");
        s.save_current("Day", &c, None).unwrap();
        assert!(!s.rename(&a.id, "DAY").unwrap() && !s.rename(&a.id, " ").unwrap() && s.rename(&a.id, "Dusk").unwrap());
        // a second store sees it all
        let other = PresetStore::at(path.clone());
        assert_eq!(other.presets(), s.presets());
        assert_eq!(other.current(&c).map(|p| p.name.as_str()), Some("Dusk"));
        s.delete(&a.id).unwrap();
        assert_eq!(PresetStore::at(path.clone()).presets().len(), 1);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn an_edit_from_an_older_copy_keeps_the_other_change() {
        let dir = crate::store::tests::temp_dir("presets-two");
        let path = dir.join("presets.json");
        let c = WallpaperConfig::default();
        // the Customize window and the command line, each with the list as it was
        let mut window = PresetStore::at(path.clone());
        let mut cli = PresetStore::at(path.clone());
        window.save_current("Night", &c, None).unwrap();
        cli.save_current("Day", &c, None).unwrap();
        let night = window.presets()[0].id.clone();
        window.rename(&night, "Dusk").unwrap();
        let names = |p: &Path| PresetStore::at(p.to_path_buf()).presets().iter().map(|p| p.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&path), ["Dusk", "Day"]);
        // a whole list worked out before the other change is refused rather than undo it
        let mut list = cli.presets().to_vec();
        list.retain(|p| p.name != "Day");
        window.delete(&night).unwrap();
        assert!(cli.replace(list).unwrap_err().contains("changed elsewhere meanwhile"));
        assert_eq!(names(&path), ["Day"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_reload_that_fails_keeps_the_list_and_tries_again() {
        let dir = crate::store::tests::temp_dir("presets-reload");
        let path = dir.join("presets.json");
        let mut s = PresetStore::at(path.clone());
        s.save_current("Night", &WallpaperConfig::default(), None).unwrap();
        let mut other = PresetStore::at(path.clone());
        other.save_current("Day", &WallpaperConfig::default(), None).unwrap();
        let good = std::fs::read_to_string(&path).unwrap();
        // caught partway through a write, then the whole file, both at the same time
        let t = SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::write(&path, format!("{}x", &good[..good.len() - 1])).unwrap();
        crate::store::tests::set_mtime(&path, t);
        // the problem line appears in the menus, so that counts as a change; the list stands
        assert!(s.reload_if_changed());
        assert_eq!(s.presets().len(), 1);
        assert!(s.problem().is_some());
        assert!(!s.reload_if_changed());
        std::fs::write(&path, &good).unwrap();
        crate::store::tests::set_mtime(&path, t);
        assert!(s.reload_if_changed());
        assert_eq!(s.presets(), other.presets());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A saved list with a good preset, an entry this build can't read (a newer version's shape,
    /// with fields it has never heard of) and another good preset.
    fn list_with_a_stranger(path: &Path) -> (String, Value) {
        let good = |n: &str| serde_json::to_value(UserPreset::new(n, WallpaperConfig::default())).unwrap();
        let stranger = serde_json::json!({ "id": "X", "name": "From the future", "kind": "v9", "layers": [1, 2, 3], "config": "sealed" });
        let list = Value::Array(vec![good("A"), stranger.clone(), good("B")]);
        let text = serde_json::to_string_pretty(&list).unwrap();
        std::fs::write(path, &text).unwrap();
        (text, stranger)
    }

    fn entries(path: &Path) -> Vec<Value> {
        serde_json::from_str::<Vec<Value>>(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn an_entry_that_does_not_read_survives_every_change() {
        let dir = crate::store::tests::temp_dir("presets-unread");
        let path = dir.join("presets.json");
        let (_, stranger) = list_with_a_stranger(&path);
        let mut s = PresetStore::at(path.clone());
        assert_eq!(s.presets().len(), 2);
        assert!(s.problem().unwrap().contains("1 preset"));
        let c = WallpaperConfig::default();
        let a = s.presets()[0].id.clone();
        s.save_current("New", &c, None).unwrap();
        assert!(entries(&path).contains(&stranger));
        s.set_includes_place(&a, true).unwrap();
        assert!(entries(&path).contains(&stranger));
        assert!(s.rename(&a, "Renamed").unwrap());
        s.delete(&s.presets()[1].id.clone()).unwrap();
        // in its old place, between what was first and second
        let e = entries(&path);
        assert_eq!((e.len(), &e[1]), (3, &stranger));
        // a fresh store reads the same, and the stranger is still reported
        let again = PresetStore::at(path.clone());
        assert_eq!((again.presets().len(), again.problem().is_some()), (2, true));
        s.replace(Vec::new()).unwrap();
        assert_eq!(entries(&path), vec![stranger]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_does_not_read_is_never_saved_over() {
        let dir = crate::store::tests::temp_dir("presets-corrupt");
        let path = dir.join("presets.json");
        for bad in ["[{\"id\": \"A\", \"name\": ", "{\"not\": \"a list\"}"] {
            std::fs::write(&path, bad).unwrap();
            let mut s = PresetStore::at(path.clone());
            assert!(s.presets().is_empty() && s.problem().is_some());
            let c = WallpaperConfig::default();
            assert!(s.save_current("Night", &c, None).unwrap_err().contains("presets.json"));
            assert!(s.replace(vec![UserPreset::new("x", c.clone())]).is_err());
            assert!(s.delete("none").is_err() && s.rename("none", "y").is_err() && s.set_includes_place("none", true).is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), bad);
            assert!(s.presets().is_empty(), "a refused save left the list changed");
        }
        // fixed by hand (or the failure was only for a moment): the next save works
        let mut s = PresetStore::at(path.clone());
        std::fs::write(&path, "[]").unwrap();
        s.save_current("Night", &WallpaperConfig::default(), None).unwrap();
        assert_eq!(PresetStore::at(path).presets().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_empty_file_is_an_empty_list() {
        let dir = crate::store::tests::temp_dir("presets-empty");
        let path = dir.join("presets.json");
        for text in ["", " \n"] {
            std::fs::write(&path, text).unwrap();
            let mut s = PresetStore::at(path.clone());
            assert!(s.problem().is_none());
            s.save_current("Night", &WallpaperConfig::default(), None).unwrap();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_list_worked_out_from_a_failed_read_is_never_written() {
        // the command line's sequence: the store is made while the file is locked, the new list
        // is built from its empty one, and by the time it is saved the file reads fine
        let dir = crate::store::tests::temp_dir("presets-stale");
        let path = dir.join("presets.json");
        let c = WallpaperConfig::default();
        let mut real = PresetStore::at(path.clone());
        for n in ["A", "B", "C"] {
            real.save_current(n, &c, None).unwrap();
        }
        let good = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, "[").unwrap();
        let mut cli = PresetStore::at(path.clone());
        assert!(cli.presets().is_empty());
        std::fs::write(&path, &good).unwrap();
        let mut list = cli.presets().to_vec();
        list.push(UserPreset::new("Night", c.clone()));
        assert!(cli.replace(list).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), good);
        // a reload sees the file read again and says the menus have changed
        assert!(cli.reload_if_changed());
        assert_eq!(cli.presets().len(), 3);
        cli.save_current("Night", &c, None).unwrap();
        assert_eq!(PresetStore::at(path).presets().len(), 4);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn names_in_unread_entries_are_taken() {
        let dir = crate::store::tests::temp_dir("presets-names");
        let path = dir.join("presets.json");
        list_with_a_stranger(&path);
        let mut s = PresetStore::at(path.clone());
        assert_eq!(s.unused_name("from the future"), "from the future 2");
        assert!(s.save_current("From the Future", &WallpaperConfig::default(), None).is_err());
        let a = s.presets()[0].id.clone();
        assert!(!s.rename(&a, "From the future").unwrap());
        assert!(s.problem().unwrap().contains("presets.json"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_edit_whose_write_fails_changes_nothing() {
        use crate::saved::tests::Memory;
        let dir = crate::store::tests::temp_dir("presets-unwritable");
        let file = dir.join("Shared.deepfield");
        std::fs::write(&file, UserPreset::new("Shared", WallpaperConfig::default()).file_data(false)).unwrap();
        let m = Memory::default();
        let mut s = PresetStore::open(m.clone());
        let c = WallpaperConfig::default();
        let night = s.save_current("Night", &c, None).unwrap();
        let (list, saved) = (s.presets().to_vec(), m.text());
        // a read-only folder, a full disk, a sync client holding the file
        m.0.borrow_mut().fail_writes = true;
        assert!(s.save_current("Day", &c, None).unwrap_err().contains("disk full"));
        assert!(s.save_current("Night", &c, Some(true)).is_err());
        assert!(s.set_includes_place(&night.id, true).is_err());
        assert!(s.rename(&night.id, "Dusk").is_err());
        assert!(s.delete(&night.id).is_err());
        assert!(s.import_file(&file).is_err());
        assert!(s.replace(Vec::new()).is_err());
        assert_eq!((s.presets(), m.text()), (&list[..], saved), "the menus show only what was saved");
        // the next save that works carries none of the failed edits with it
        m.0.borrow_mut().fail_writes = false;
        s.save_current("Day", &c, None).unwrap();
        let again = PresetStore::open(m.clone());
        let names: Vec<(&str, bool)> = again.presets().iter().map(|p| (p.name.as_str(), p.includes_place)).collect();
        assert_eq!(names, [("Night", false), ("Day", false)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn replacing_while_keeping_a_copy_saves_over_only_an_invalid_list() {
        use crate::saved::tests::Memory;
        let p = UserPreset::new("Night", WallpaperConfig::default());
        // a list that isn't one: kept, then replaced
        let m = Memory::holding("{\"not\": \"a list\"}");
        let mut s = PresetStore::keeping_copies(m.clone());
        assert!(s.problem().unwrap().contains("keeps a copy"), "the note says what the next save does");
        assert!(PresetStore::open(m.clone()).problem().unwrap().contains("does not save presets until"));
        assert_eq!(s.replace(vec![p.clone()]), Ok(()));
        assert_eq!(m.0.borrow().copy.as_deref(), Some(&b"{\"not\": \"a list\"}"[..]));
        assert_eq!(PresetStore::open(m.clone()).presets(), std::slice::from_ref(&p));
        // a list that reads keeps the entries it can't read, and nothing is copied
        let m = Memory::holding(r#"[{"id": "B", "name": "Newer", "config": 7}]"#);
        let mut s = PresetStore::keeping_copies(m.clone());
        assert_eq!(s.replace(vec![p.clone()]), Ok(()));
        assert!(m.text().unwrap().contains("Newer") && m.0.borrow().copy.is_none());
        // one that can't be read at all is still never saved over
        let m = Memory::holding("[]");
        m.0.borrow_mut().fail_reads = Some("locked".into());
        let mut s = PresetStore::keeping_copies(m.clone());
        assert!(s.replace(vec![p]).is_err());
        assert_eq!(m.0.borrow().writes, 0);
    }
}
