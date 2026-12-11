//! A saved document (config.json, presets.json and the like) and the one rule for what happens to
//! it. Loading finds it read, missing (its default stands in) or unreadable. One that couldn't be
//! read at all is never saved over; one that read but isn't valid is either refused too or kept
//! aside first and replaced, as the document's `OnInvalid`, chosen when it is opened, says. An
//! edit lands on the document as it is stored now (`edit`, `editable`), or is refused when it was
//! worked out from a version another program has since replaced (`edit_seen`). A save writes
//! before it changes the value in memory, so a write that fails leaves memory and storage as they
//! were and returns the error, and nothing shows a change that wasn't saved. `SaveError::describe`
//! is what both apps tell the user about a save that wrote nothing.
//!
//! Where the bytes live is a `Storage`: `SavedFile` (an atomic write, and a version stamp that
//! notices another process's save) for the stores here, and `Handed` for the Mac, which keeps the
//! bytes in UserDefaults and hands them over for each decision (crates/ffi/src/saved.rs).

use std::io;
use std::path::PathBuf;
use std::time::SystemTime;

use crate::store::write_atomic_stamped;

/// Where a document's bytes live.
pub trait Storage {
    /// Tells one stored version from another: a new one is read, one already read is not.
    type Version: PartialEq;
    /// Taken before a read, so a write landing during it shows as a change next time.
    fn version(&self) -> Self::Version;
    /// The bytes stored now; Ok(None) when there are none.
    fn read(&self) -> io::Result<Option<Vec<u8>>>;
    /// Replaces the bytes whole: a reader sees the old ones or the new ones, never a mix. Returns
    /// the version of what it wrote, taken before it takes the place of the old, so another
    /// program's write landing straight after isn't taken for this one.
    fn write(&mut self, bytes: &[u8]) -> io::Result<Self::Version>;
    /// Keeps `bytes`, an unreadable version, apart from the document before it is saved over,
    /// never over an earlier copy that holds other bytes. Returns how a note names the copy.
    fn keep_copy(&mut self, bytes: &[u8]) -> io::Result<String>;
    /// How a note names the document (a file's path).
    fn name(&self) -> String;
}

/// How a document's value is stored as bytes.
pub trait Format {
    /// What stands in while the document is missing or unreadable.
    type Value: Default;
    /// Err with the reason, for a note to show, when the bytes aren't this document.
    fn decode(bytes: &[u8]) -> Result<Self::Value, String>;
    fn encode(value: &Self::Value) -> Result<Vec<u8>, String>;
}

/// What a save does to a document that read but isn't this document (`Unreadable::Invalid`). One
/// that couldn't be read at all is never saved over either way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OnInvalid {
    /// Refused until it reads: for a file the user can fix by hand and would rather keep as it is
    /// (Windows' presets.json, the lock screen's record).
    Refuse,
    /// Kept aside (`Storage::keep_copy`) and then replaced, for a document whose user is told where
    /// the copy went and whose edits would otherwise go nowhere (the settings, the schedule, the
    /// Mac's presets).
    KeepCopy,
}

/// Why the stored document didn't read.
#[derive(Clone, Debug, PartialEq)]
pub enum Unreadable {
    /// Read, but not this document (a typo, a newer version's shape). `OnInvalid` says whether a
    /// save keeps these bytes and replaces them or is refused.
    Invalid { reason: String, bytes: Vec<u8> },
    /// Not read at all (locked, no permission): its contents are unknown and may be fine, so
    /// nothing replaces it until a read works.
    Blocked(String),
}

impl Unreadable {
    pub fn reason(&self) -> &str {
        match self {
            Unreadable::Invalid { reason, .. } | Unreadable::Blocked(reason) => reason,
        }
    }
}

/// What the last read found.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Read,
    /// Nothing stored; the value is the default.
    Missing,
    /// The value is what it was before (the default if nothing ever read).
    Unreadable(Unreadable),
}

/// What `Saved::reload` found.
#[derive(Debug, PartialEq)]
pub enum Reload<T> {
    /// Nothing new since the last look, or a version already reported as unreadable.
    Unchanged,
    /// A new version read and is now the value; this was the one before. The two may be equal:
    /// the version changed, not necessarily what it holds.
    Changed(T),
    /// The document is gone (`State::Missing`) and the value is the default; this was the one
    /// before.
    Gone(T),
    /// A new version doesn't read (why), reported once; it is tried again on every look.
    Unreadable(String),
}

/// Why a save wrote nothing. Memory is as it was in every case.
#[derive(Debug)]
pub enum SaveError {
    /// The document doesn't read (why), so it isn't saved over.
    Unreadable(String),
    /// The copy of the unreadable document couldn't be kept, so it wasn't replaced.
    Copy(io::Error),
    /// The write (or the encoding before it) failed.
    Write(io::Error),
    /// Another program stored a version the edit didn't see, so it isn't saved over it; the next
    /// `reload` picks that version up.
    Changed,
}

impl SaveError {
    /// What to tell the user, both apps' one wording, with `name` for the document ("config.json",
    /// or "it" after a caller's own "couldn't save <the file>: "). The reason comes first where
    /// there is one, since a tray tooltip has room for little else.
    pub fn describe(&self, name: &str) -> String {
        match self {
            SaveError::Unreadable(e) => format!("{name} doesn't read ({e}), so it isn't saved over; fix or move it and try again"),
            SaveError::Copy(e) => format!("{e} (keeping a copy of {name})"),
            SaveError::Write(e) => e.to_string(),
            SaveError::Changed => format!("{name} was changed elsewhere meanwhile, so this change isn't saved; try again"),
        }
    }
}

/// One saved document: its value as last read or saved, and what the last read found.
pub struct Saved<F: Format, S: Storage = SavedFile> {
    storage: S,
    value: F::Value,
    state: State,
    on_invalid: OnInvalid,
    /// The version last read or written; None until one is.
    seen: Option<S::Version>,
    /// The version last reported as unreadable, so it is reported once while still retried.
    failed: Option<S::Version>,
    /// The value before a version that `edit_seen` read and refused to save over, for the next
    /// `reload` to report as a change, since the caller hasn't heard of it.
    unreported: Option<F::Value>,
}

impl<F: Format, S: Storage> Saved<F, S> {
    /// Reads the document now.
    pub fn open(storage: S, on_invalid: OnInvalid) -> Self {
        let mut s = Self::unread(storage, State::Missing, on_invalid);
        // what it found is the state
        let _ = s.read_now();
        s
    }

    /// A document that refuses saves for `why` without being read (there is nowhere to read it
    /// from); `reload` still tries.
    pub fn refusing(storage: S, why: String) -> Self {
        Self::unread(storage, State::Unreadable(Unreadable::Blocked(why)), OnInvalid::Refuse)
    }

    fn unread(storage: S, state: State, on_invalid: OnInvalid) -> Self {
        Saved { storage, value: F::Value::default(), state, on_invalid, seen: None, failed: None, unreported: None }
    }

    pub fn value(&self) -> &F::Value {
        &self.value
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// Why the document doesn't read, while it doesn't.
    pub fn unreadable(&self) -> Option<&Unreadable> {
        match &self.state {
            State::Unreadable(u) => Some(u),
            _ => None,
        }
    }

    /// What a save does to an invalid version, as chosen when this was opened.
    pub fn on_invalid(&self) -> OnInvalid {
        self.on_invalid
    }

    pub fn storage(&self) -> &S {
        &self.storage
    }

    pub fn into_storage(self) -> S {
        self.storage
    }

    /// The stored bytes, decoded: Ok(None) when there are none.
    fn fetch(&self) -> Result<Option<F::Value>, Unreadable> {
        match self.storage.read() {
            Ok(None) => Ok(None),
            Ok(Some(bytes)) => match F::decode(&bytes) {
                Ok(v) => Ok(Some(v)),
                Err(reason) => Err(Unreadable::Invalid { reason, bytes }),
            },
            Err(e) => Err(Unreadable::Blocked(e.to_string())),
        }
    }

    /// Takes a fetched version as the value, returning the one before.
    fn adopt(&mut self, found: Option<F::Value>) -> F::Value {
        let (value, state) = match found {
            Some(v) => (v, State::Read),
            None => (F::Value::default(), State::Missing),
        };
        self.state = state;
        std::mem::replace(&mut self.value, value)
    }

    /// Reads whatever is stored, whether or not it changed: Ok with the value before.
    fn read_now(&mut self) -> Result<F::Value, Unreadable> {
        let version = self.storage.version();
        match self.fetch() {
            Ok(found) => {
                self.seen = Some(version);
                self.failed = None;
                Ok(self.adopt(found))
            }
            Err(u) => {
                self.failed = Some(version);
                self.state = State::Unreadable(u.clone());
                Err(u)
            }
        }
    }

    /// Picks up a version another program stored since the last look, and reads an unreadable
    /// one again on every call (a lock or a half-finished write may be over), quietly after the
    /// first. A version that doesn't read keeps the value as it was. An edit goes through `edit`,
    /// `editable` or `edit_seen`, which look first themselves; a change `edit_seen` found and
    /// refused to save over is still reported here, once.
    pub fn reload(&mut self) -> Reload<F::Value> {
        let found = self.look();
        let Some(before) = self.unreported.take() else { return found };
        match found {
            // the bad version is news too; the change is reported next time
            Reload::Unreadable(e) => {
                self.unreported = Some(before);
                Reload::Unreadable(e)
            }
            _ if self.state == State::Missing => Reload::Gone(before),
            _ => Reload::Changed(before),
        }
    }

    /// `reload`, but for what is stored only.
    fn look(&mut self) -> Reload<F::Value> {
        let version = self.storage.version();
        // while unreadable, the version last read is read again: a good file put back with the
        // time and length it had then (a restore, an editor's undo) shows that old stamp. Not the
        // one `reject` turned down, which is both.
        if self.seen.as_ref() == Some(&version) && (self.unreadable().is_none() || self.failed.as_ref() == Some(&version)) {
            return Reload::Unchanged;
        }
        let quiet = self.failed.as_ref() == Some(&version);
        match self.read_now() {
            Ok(before) if self.state == State::Missing => Reload::Gone(before),
            Ok(before) => Reload::Changed(before),
            Err(_) if quiet => Reload::Unchanged,
            Err(u) => Reload::Unreadable(u.reason().to_string()),
        }
    }

    /// Writes `new`, then makes it the value. A document that doesn't read is refused, or, one
    /// that read but is invalid under `OnInvalid::KeepCopy`, kept aside first: Ok with the copy's
    /// name (`Storage::keep_copy`) when one was kept.
    pub fn save(&mut self, new: F::Value) -> Result<Option<String>, SaveError> {
        let keeps = self.on_invalid == OnInvalid::KeepCopy;
        if keeps && matches!(self.state, State::Unreadable(Unreadable::Invalid { .. })) {
            self.recheck_invalid()?;
        }
        let kept = match &self.state {
            State::Unreadable(Unreadable::Invalid { bytes, .. }) if keeps => {
                // the copy is extra, not the document, so it may stay even if the write then fails
                Some(self.storage.keep_copy(bytes).map_err(SaveError::Copy)?)
            }
            State::Unreadable(u) => return Err(SaveError::Unreadable(u.reason().to_string())),
            _ => None,
        };
        self.commit(new)?;
        Ok(kept)
    }

    /// The value to edit, as stored now: another program's version since the last look is read
    /// first, and one that didn't read is read again, since a transient failure (a lock, a
    /// half-finished write) may be over. Err, why it doesn't read, when a save would be refused;
    /// an invalid document that a save keeps aside gives the value it had (the default if none
    /// read). For a job that saves more than once; `edit` is the one-save form.
    pub fn editable(&mut self) -> Result<&F::Value, Unreadable> {
        let _ = self.look();
        match &self.state {
            State::Unreadable(u @ Unreadable::Blocked(_)) => Err(u.clone()),
            State::Unreadable(u) if self.on_invalid == OnInvalid::Refuse => Err(u.clone()),
            _ => Ok(&self.value),
        }
    }

    /// An edit of the document as stored now (`editable`): `change` gets that value and returns
    /// the new one, or None to save nothing, with what the caller wants back. Refused, without
    /// calling `change`, when a save would be; Ok with that and the kept copy's name (`save`).
    pub fn edit<T>(&mut self, change: impl FnOnce(&F::Value) -> (Option<F::Value>, T)) -> Result<(T, Option<String>), SaveError> {
        let current = self.editable().map_err(|u| SaveError::Unreadable(u.reason().to_string()))?;
        match change(current) {
            (None, out) => Ok((out, None)),
            (Some(new), out) => Ok((out, self.save(new)?)),
        }
    }

    /// An edit worked out from the value as last read (a whole list, the schedule a window
    /// shows) rather than the one stored now: refused (`SaveError::Changed`) when another program
    /// has since stored, or deleted, something else. That version becomes the value rather than
    /// being undone, and the next `reload` still reports it. `change` is as `edit`'s, given the
    /// value; `save` decides about a version that doesn't read.
    pub fn edit_seen<T>(&mut self, change: impl FnOnce(&F::Value) -> (Option<F::Value>, T)) -> Result<(T, Option<String>), SaveError>
    where
        F::Value: PartialEq,
    {
        self.check_seen()?;
        match change(&self.value) {
            (None, out) => Ok((out, None)),
            (Some(new), out) => Ok((out, self.save(new)?)),
        }
    }

    /// For `edit_seen`: whether what is stored now is still what the value was taken from. One
    /// that reads (or is gone) is taken in, quietly when it holds the same, else kept for `reload`
    /// to report and Err; one that doesn't read becomes the state, for `save` to decide on. A
    /// document that couldn't be read is looked at again every time, as `reload` does.
    fn check_seen(&mut self) -> Result<(), SaveError>
    where
        F::Value: PartialEq,
    {
        let version = self.storage.version();
        match &self.state {
            State::Read | State::Missing if self.seen.as_ref() == Some(&version) => return Ok(()),
            State::Unreadable(Unreadable::Invalid { .. }) if self.failed.as_ref() == Some(&version) => return Ok(()),
            _ => {}
        }
        match self.fetch() {
            Ok(found) => {
                let same = match &found {
                    Some(v) => *v == self.value,
                    None => self.value == F::Value::default(),
                };
                self.seen = Some(version);
                self.failed = None;
                let before = self.adopt(found);
                if same {
                    return Ok(());
                }
                // the earliest value it replaced, when a second one comes before the report
                self.unreported.get_or_insert(before);
                Err(SaveError::Changed)
            }
            Err(u) => {
                self.failed = Some(version);
                self.state = State::Unreadable(u);
                Ok(())
            }
        }
    }

    /// Before an invalid document is replaced: whether it is still the version that didn't read.
    /// Another program may have written since, and what it wrote decides anew: a version that
    /// reads is theirs to keep (Err, left for `reload`), a different bad one is the one to copy,
    /// and a deleted one leaves nothing to lose.
    fn recheck_invalid(&mut self) -> Result<(), SaveError> {
        let version = self.storage.version();
        if self.failed.as_ref() == Some(&version) {
            return Ok(());
        }
        match self.fetch() {
            Ok(Some(_)) => Err(SaveError::Changed),
            Ok(None) => {
                self.state = State::Missing;
                Ok(())
            }
            Err(u) => {
                self.failed = Some(version);
                self.state = State::Unreadable(u);
                Ok(())
            }
        }
    }

    /// The caller couldn't use the version that read (the Mac's own decoder turned down what the
    /// core made of it, a bug on our side, not the user's), so from here it is treated as one
    /// that read but is invalid, which `save` refuses or keeps aside as `OnInvalid` says.
    pub fn reject(&mut self, reason: String) {
        if self.state != State::Read {
            return;
        }
        let version = self.storage.version();
        if let Ok(Some(bytes)) = self.storage.read() {
            self.failed = Some(version);
            self.state = State::Unreadable(Unreadable::Invalid { reason, bytes });
        }
    }

    fn commit(&mut self, new: F::Value) -> Result<(), SaveError> {
        let bytes = F::encode(&new).map_err(|e| SaveError::Write(io::Error::other(e)))?;
        let version = self.storage.write(&bytes).map_err(SaveError::Write)?;
        self.seen = Some(version);
        self.failed = None;
        self.state = State::Read;
        self.value = new;
        Ok(())
    }
}

/// A modification time and length, what tells a file's new version from the one already read.
pub type Stamp = Option<(SystemTime, u64)>;

fn stamp(m: &std::fs::Metadata) -> Stamp {
    Some((m.modified().ok()?, m.len()))
}

/// A document kept in a file, which other processes (the wallpaper, the Customize window, the
/// command line) may write too. An unreadable version is kept beside it as `<name>.invalid.<ext>`,
/// or, when that holds an earlier copy with other bytes, as `<name>.invalid-<unix seconds>.<ext>`
/// (`-2` and on after that), the name the Mac gives its second copy (SavedCore.swift). A copy
/// already holding the same bytes, under either name, is reused.
pub struct SavedFile {
    path: PathBuf,
}

impl SavedFile {
    pub fn new(path: PathBuf) -> SavedFile {
        SavedFile { path }
    }

    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    /// Where `keep_copy` puts the first unreadable version: config.json's is config.invalid.json.
    pub fn copy_path(&self) -> PathBuf {
        self.copy_named("")
    }

    /// The copy's name with `suffix` after `.invalid`.
    fn copy_named(&self, suffix: &str) -> PathBuf {
        let stem = self.path.file_stem().unwrap_or_default().to_string_lossy();
        let name = match self.path.extension() {
            Some(ext) => format!("{stem}.invalid{suffix}.{}", ext.to_string_lossy()),
            None => format!("{stem}.invalid{suffix}"),
        };
        self.path.with_file_name(name)
    }

    /// Where `keep_copy` puts `bytes` at `secs` since 1970, and whether that copy is there
    /// already: any copy holding these bytes (so a save that keeps failing doesn't add one per
    /// try), else the first free name. A taken one is never written over, since a second bad
    /// version would replace the user's first (often the settings they actually had) with what
    /// came after.
    fn copy_target(&self, bytes: &[u8], secs: u64) -> io::Result<(PathBuf, bool)> {
        let holds = |p: &PathBuf| std::fs::read(p).is_ok_and(|b| b == bytes);
        // a name that can't be looked at (no permission) counts as taken
        let free = |p: &PathBuf| std::fs::symlink_metadata(p).is_err_and(|e| e.kind() == io::ErrorKind::NotFound);
        let first = self.copy_path();
        if let Some(same) = std::iter::once(first.clone()).chain(self.stamped_copies()).find(holds) {
            return Ok((same, true));
        }
        if free(&first) {
            return Ok((first, false));
        }
        (1..=1000)
            .map(|n| self.copy_named(&if n == 1 { format!("-{secs}") } else { format!("-{secs}-{n}") }))
            .find(free)
            .map(|p| (p, false))
            .ok_or_else(|| io::Error::other(format!("no free name for a copy beside {}", first.display())))
    }

    /// The copies kept under a timestamped name (`<stem>.invalid-<secs>[-<n>].<ext>`).
    fn stamped_copies(&self) -> Vec<PathBuf> {
        let stem = self.path.file_stem().unwrap_or_default().to_string_lossy();
        let prefix = format!("{stem}.invalid-");
        let suffix = self.path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        let dir = self.path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(std::path::Path::new("."));
        let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
        let mut found: Vec<PathBuf> = entries
            .flatten()
            .filter(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                n.starts_with(&prefix) && n.ends_with(&suffix) && n.len() > prefix.len() + suffix.len()
            })
            .map(|e| e.path())
            .collect();
        found.sort();
        found
    }
}

/// Writes `bytes` as a new file at `path`, failing with AlreadyExists if one is there, so two
/// processes keeping a copy in the same second can't replace each other's. A failed write
/// removes what it made; a crash may leave a partial copy, which a later copy goes beside.
fn write_new(path: &std::path::Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    let written = f.write_all(bytes).and_then(|_| f.sync_all());
    if written.is_err() {
        drop(f);
        let _ = std::fs::remove_file(path);
    }
    written
}

impl Storage for SavedFile {
    type Version = Stamp;

    fn version(&self) -> Stamp {
        std::fs::metadata(&self.path).ok().as_ref().and_then(stamp)
    }

    fn read(&self) -> io::Result<Option<Vec<u8>>> {
        match std::fs::read(&self.path) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The written file's stamp, from the temporary file before the rename, which keeps both. A
    /// system may still move the time as the file is closed (NTFS can), so when the file's stamp
    /// now differs, the file is read back: holding these bytes, it is this write and its stamp is
    /// now's; holding others, another program wrote since and the next look reads it.
    fn write(&mut self, bytes: &[u8]) -> io::Result<Stamp> {
        let written = stamp(&write_atomic_stamped(&self.path, bytes)?);
        let now = self.version();
        if now == written || std::fs::read(&self.path).is_ok_and(|b| b == bytes) {
            Ok(now)
        } else {
            Ok(written)
        }
    }

    /// Returns the copy's path.
    fn keep_copy(&mut self, bytes: &[u8]) -> io::Result<String> {
        let secs = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        // another process may take the name between the choice and the write: choose again
        let mut tries = 0;
        loop {
            let (target, there) = self.copy_target(bytes, secs)?;
            if there {
                return Ok(target.display().to_string());
            }
            match write_new(&target, bytes) {
                Ok(()) => return Ok(target.display().to_string()),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists && tries < 3 => tries += 1,
                Err(e) => return Err(e),
            }
        }
    }

    fn name(&self) -> String {
        self.path.display().to_string()
    }
}

/// A document whose bytes the caller keeps (the Mac's UserDefaults) and hands over for each
/// decision. What a save writes, and what it keeps aside first, are collected here for the caller
/// to store. One process holds the Mac's settings, so nothing else writes between the hand-over
/// and the caller storing the answer.
pub struct Handed {
    bytes: Option<Vec<u8>>,
    version: u64,
    name: String,
    /// What the last write stored, for the caller to store in its place.
    pub written: Option<Vec<u8>>,
    /// What a save kept aside before replacing it (the bytes handed over, which didn't read), for
    /// the caller to keep apart from the document.
    pub kept: Option<Vec<u8>>,
}

impl Handed {
    /// `bytes` is None when nothing is stored; `name` is how notes name the document.
    pub fn new(bytes: Option<Vec<u8>>, name: &str) -> Handed {
        Handed { bytes, version: 0, name: name.to_string(), written: None, kept: None }
    }
}

impl Storage for Handed {
    type Version = u64;

    fn version(&self) -> u64 {
        self.version
    }

    fn read(&self) -> io::Result<Option<Vec<u8>>> {
        Ok(self.bytes.clone())
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<u64> {
        self.bytes = Some(bytes.to_vec());
        self.written = Some(bytes.to_vec());
        self.version += 1;
        Ok(self.version)
    }

    /// The caller picks where the copy goes (SavedCore.swift's `keepCopy`).
    fn keep_copy(&mut self, bytes: &[u8]) -> io::Result<String> {
        self.kept = Some(bytes.to_vec());
        Ok(format!("a copy of {}", self.name))
    }

    fn name(&self) -> String {
        self.name.clone()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::RefCell;
    use OnInvalid::{KeepCopy, Refuse};
    use std::rc::Rc;

    /// What a `Memory` storage holds; the test keeps a handle to change it underneath.
    #[derive(Default)]
    pub(crate) struct Held {
        pub bytes: Option<Vec<u8>>,
        pub copy: Option<Vec<u8>>,
        /// bumped by every write, the test's own included, as a file's stamp would be
        pub version: u64,
        pub fail_reads: Option<String>,
        pub fail_writes: bool,
        pub fail_copies: bool,
        pub writes: usize,
        /// another program's write, landing straight after the next one of ours
        pub then: Option<Vec<u8>>,
    }

    /// Storage in memory, whose reads, writes and copies can be made to fail.
    #[derive(Clone, Default)]
    pub(crate) struct Memory(pub Rc<RefCell<Held>>);

    impl Memory {
        pub fn holding(text: &str) -> Memory {
            let m = Memory::default();
            m.set(text);
            m
        }

        /// Another program's write.
        pub fn set(&self, text: &str) {
            let mut h = self.0.borrow_mut();
            h.bytes = Some(text.as_bytes().to_vec());
            h.version += 1;
        }

        pub fn text(&self) -> Option<String> {
            self.0.borrow().bytes.as_ref().map(|b| String::from_utf8_lossy(b).into_owned())
        }
    }

    impl Storage for Memory {
        type Version = u64;

        fn version(&self) -> u64 {
            self.0.borrow().version
        }

        fn read(&self) -> io::Result<Option<Vec<u8>>> {
            let h = self.0.borrow();
            match &h.fail_reads {
                Some(e) => Err(io::Error::other(e.clone())),
                None => Ok(h.bytes.clone()),
            }
        }

        fn write(&mut self, bytes: &[u8]) -> io::Result<u64> {
            let mut h = self.0.borrow_mut();
            if h.fail_writes {
                return Err(io::Error::other("disk full"));
            }
            h.bytes = Some(bytes.to_vec());
            h.version += 1;
            h.writes += 1;
            let ours = h.version;
            if let Some(b) = h.then.take() {
                h.bytes = Some(b);
                h.version += 1;
            }
            Ok(ours)
        }

        fn keep_copy(&mut self, bytes: &[u8]) -> io::Result<String> {
            let mut h = self.0.borrow_mut();
            if h.fail_copies {
                return Err(io::Error::other("read-only"));
            }
            h.copy = Some(bytes.to_vec());
            Ok("copy".into())
        }

        fn name(&self) -> String {
            "memory".into()
        }
    }

    /// A number, stored as its digits.
    struct Number;

    impl Format for Number {
        type Value = i64;
        fn decode(bytes: &[u8]) -> Result<i64, String> {
            std::str::from_utf8(bytes).map_err(|e| e.to_string())?.trim().parse().map_err(|_| "not a number".to_string())
        }
        fn encode(v: &i64) -> Result<Vec<u8>, String> {
            Ok(v.to_string().into_bytes())
        }
    }

    #[test]
    fn loading_tells_read_missing_and_unreadable_apart() {
        let read: Saved<Number, Memory> = Saved::open(Memory::holding("7"), Refuse);
        assert_eq!((read.state(), *read.value()), (&State::Read, 7));
        let missing: Saved<Number, Memory> = Saved::open(Memory::default(), Refuse);
        assert_eq!((missing.state(), *missing.value()), (&State::Missing, 0));
        let invalid: Saved<Number, Memory> = Saved::open(Memory::holding("x"), Refuse);
        assert_eq!(invalid.unreadable(), Some(&Unreadable::Invalid { reason: "not a number".into(), bytes: b"x".to_vec() }));
        let locked = Memory::holding("7");
        locked.0.borrow_mut().fail_reads = Some("locked".into());
        let blocked: Saved<Number, Memory> = Saved::open(locked, Refuse);
        assert_eq!(blocked.unreadable(), Some(&Unreadable::Blocked("locked".into())));
    }

    #[test]
    fn a_failed_write_leaves_memory_and_storage_as_they_were() {
        let m = Memory::holding("1");
        let mut s: Saved<Number, Memory> = Saved::open(m.clone(), KeepCopy);
        m.0.borrow_mut().fail_writes = true;
        assert!(matches!(s.save(2), Err(SaveError::Write(_))));
        assert!(matches!(s.edit(|_| (Some(2), ())), Err(SaveError::Write(_))));
        assert_eq!((*s.value(), m.text().as_deref(), s.state()), (1, Some("1"), &State::Read));
        // and its own failed write isn't taken for another program's change
        assert_eq!(s.reload(), Reload::Unchanged);
        m.0.borrow_mut().fail_writes = false;
        s.save(2).unwrap();
        assert_eq!((*s.value(), m.text().as_deref()), (2, Some("2")));
        assert_eq!(s.reload(), Reload::Unchanged, "its own save isn't a change");
    }

    #[test]
    fn an_unreadable_document_is_saved_over_only_by_choice_and_after_a_copy() {
        let m = Memory::holding("x");
        let mut r: Saved<Number, Memory> = Saved::open(m.clone(), Refuse);
        assert!(matches!(r.save(3), Err(SaveError::Unreadable(_))));
        assert_eq!(r.reload(), Reload::Unchanged, "reported at load, retried quietly");
        let mut s: Saved<Number, Memory> = Saved::open(m.clone(), KeepCopy);
        // no copy, no write
        m.0.borrow_mut().fail_copies = true;
        assert!(matches!(s.save(3), Err(SaveError::Copy(_))));
        assert_eq!((m.text().as_deref(), *s.value()), (Some("x"), 0));
        m.0.borrow_mut().fail_copies = false;
        assert!(s.save(3).unwrap().is_some(), "a copy kept");
        assert_eq!((m.text().as_deref(), m.0.borrow().copy.clone()), (Some("3"), Some(b"x".to_vec())));
        assert_eq!((*s.value(), s.state()), (3, &State::Read));
        assert!(s.save(4).unwrap().is_none(), "nothing left to keep");
    }

    #[test]
    fn a_document_that_cannot_be_read_is_never_saved_over() {
        let m = Memory::holding("5");
        m.0.borrow_mut().fail_reads = Some("locked".into());
        let mut s: Saved<Number, Memory> = Saved::open(m.clone(), KeepCopy);
        assert!(matches!(s.save(1), Err(SaveError::Unreadable(_))));
        let mut r: Saved<Number, Memory> = Saved::open(m.clone(), Refuse);
        assert!(matches!(r.save(1), Err(SaveError::Unreadable(_))));
        assert_eq!(m.0.borrow().writes, 0);
        // the lock goes without the version changing: the next look reads it again
        m.0.borrow_mut().fail_reads = None;
        assert_eq!(s.reload(), Reload::Changed(0));
        assert_eq!(*s.value(), 5);
        s.save(6).unwrap();
        let mut r: Saved<Number, Memory> = Saved::refusing(Memory::default(), "no folder".into());
        assert!(matches!(r.save(1), Err(SaveError::Unreadable(e)) if e == "no folder"));
    }

    #[test]
    fn a_new_version_is_read_and_a_bad_one_reported_once() {
        let m = Memory::holding("1");
        let mut s: Saved<Number, Memory> = Saved::open(m.clone(), Refuse);
        assert_eq!(s.reload(), Reload::Unchanged);
        m.set("x");
        assert_eq!(s.reload(), Reload::Unreadable("not a number".into()));
        assert_eq!(s.reload(), Reload::Unchanged, "reported once");
        assert_eq!(*s.value(), 1, "the value stands");
        m.set("2");
        assert_eq!(s.reload(), Reload::Changed(1));
        assert_eq!((*s.value(), s.state()), (2, &State::Read));
        m.0.borrow_mut().bytes = None;
        m.0.borrow_mut().version += 1;
        assert_eq!(s.reload(), Reload::Gone(2));
        assert_eq!((*s.value(), s.state()), (0, &State::Missing));
    }

    #[test]
    fn a_bad_version_replaced_by_a_good_one_since_is_not_saved_over() {
        let m = Memory::holding("x");
        let mut s: Saved<Number, Memory> = Saved::open(m.clone(), KeepCopy);
        // another program fixes it, and an edit comes before the next look
        m.set("5");
        assert!(matches!(s.save(3), Err(SaveError::Changed)));
        assert_eq!((m.text().as_deref(), m.0.borrow().copy.clone()), (Some("5"), None));
        assert_eq!(s.reload(), Reload::Changed(0));
        assert_eq!(*s.value(), 5);
        // a different bad version since is the one kept
        m.set("y");
        assert!(matches!(s.reload(), Reload::Unreadable(_)));
        m.set("w");
        assert!(s.save(4).unwrap().is_some());
        assert_eq!((m.text().as_deref(), m.0.borrow().copy.clone()), (Some("4"), Some(b"w".to_vec())));
        // and a deleted one leaves nothing to keep
        m.set("v");
        assert!(matches!(s.reload(), Reload::Unreadable(_)));
        m.0.borrow_mut().bytes = None;
        m.0.borrow_mut().version += 1;
        assert!(s.save(6).unwrap().is_none());
        assert_eq!(m.text().as_deref(), Some("6"));
    }

    #[test]
    fn a_good_version_restored_with_its_old_stamp_is_read() {
        let m = Memory::holding("1");
        let mut s: Saved<Number, Memory> = Saved::open(m.clone(), KeepCopy);
        let good = m.0.borrow().version;
        m.set("x");
        assert!(matches!(s.reload(), Reload::Unreadable(_)));
        // put back as it was, time and length included
        {
            let mut h = m.0.borrow_mut();
            h.bytes = Some(b"1".to_vec());
            h.version = good;
        }
        // an edit before the next look leaves it alone, and that look reads it
        assert!(matches!(s.save(3), Err(SaveError::Changed)));
        assert_eq!(s.reload(), Reload::Changed(1));
        assert_eq!((s.state(), *s.value()), (&State::Read, 1));
        assert_eq!(s.reload(), Reload::Unchanged);
    }

    #[test]
    fn a_write_landing_straight_after_its_own_is_still_read() {
        let m = Memory::holding("1");
        let mut s: Saved<Number, Memory> = Saved::open(m.clone(), Refuse);
        m.0.borrow_mut().then = Some(b"9".to_vec());
        s.save(2).unwrap();
        assert_eq!(s.reload(), Reload::Changed(2));
        assert_eq!(*s.value(), 9);
    }

    #[test]
    fn a_file_fixed_within_the_same_clock_tick_is_read_and_its_bad_version_kept() {
        use crate::store::tests::{set_mtime, temp_dir};
        let dir = temp_dir("saved-file");
        let path = dir.join("n.json");
        std::fs::write(&path, "1").unwrap();
        let mut s: Saved<Number> = Saved::open(SavedFile::new(path.clone()), KeepCopy);
        assert_eq!(s.reload(), Reload::Unchanged);
        // a bad version, then a good one of the same length with the same time
        let t = SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::write(&path, "x").unwrap();
        set_mtime(&path, t);
        assert!(matches!(s.reload(), Reload::Unreadable(_)));
        assert_eq!(s.reload(), Reload::Unchanged);
        std::fs::write(&path, "2").unwrap();
        set_mtime(&path, t);
        assert_eq!(s.reload(), Reload::Changed(1));
        // and a bad one kept beside it when saved over
        std::fs::write(&path, "y").unwrap();
        set_mtime(&path, t + std::time::Duration::from_secs(1));
        assert!(matches!(s.reload(), Reload::Unreadable(_)));
        assert!(s.save(3).unwrap().is_some());
        assert_eq!(std::fs::read_to_string(dir.join("n.invalid.json")).unwrap(), "y");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "3");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_rejected_version_is_kept_before_it_is_replaced() {
        let m = Memory::holding("7");
        let mut r: Saved<Number, Memory> = Saved::open(m.clone(), Refuse);
        r.reject("the app couldn't use it".into());
        assert_eq!(r.reload(), Reload::Unchanged, "a look doesn't take back the rejection");
        assert!(matches!(r.save(1), Err(SaveError::Unreadable(e)) if e == "the app couldn't use it"));
        let mut s: Saved<Number, Memory> = Saved::open(m.clone(), KeepCopy);
        s.reject("the app couldn't use it".into());
        assert_eq!(s.reload(), Reload::Unchanged, "a look doesn't take back the rejection");
        assert!(s.save(1).unwrap().is_some(), "a copy kept");
        assert_eq!((m.text().as_deref(), m.0.borrow().copy.clone()), (Some("1"), Some(b"7".to_vec())));
        // only a version that read can be rejected: nothing else changes state
        let mut missing: Saved<Number, Memory> = Saved::open(Memory::default(), Refuse);
        missing.reject("x".into());
        assert_eq!(missing.state(), &State::Missing);
    }

    #[test]
    fn handed_bytes_come_back_as_what_to_write_and_keep() {
        let mut s: Saved<Number, Handed> = Saved::open(Handed::new(Some(b"x".to_vec()), "n"), KeepCopy);
        assert!(s.unreadable().is_some());
        assert!(s.save(4).unwrap().is_some());
        assert_eq!((s.storage().written.as_deref(), s.storage().kept.as_deref()), (Some(&b"4"[..]), Some(&b"x"[..])));
        let mut fresh: Saved<Number, Handed> = Saved::open(Handed::new(None, "n"), KeepCopy);
        assert_eq!(fresh.state(), &State::Missing);
        assert!(fresh.save(2).unwrap().is_none());
        assert_eq!((fresh.storage().written.as_deref(), fresh.storage().kept.as_deref()), (Some(&b"2"[..]), None));
    }

    #[test]
    fn an_edit_lands_on_the_document_as_stored_now() {
        let m = Memory::holding("1");
        let mut s: Saved<Number, Memory> = Saved::open(m.clone(), Refuse);
        m.set("5");
        assert_eq!(s.edit(|n| (Some(n + 1), *n)).unwrap(), (5, None));
        assert_eq!((m.text().as_deref(), *s.value()), (Some("6"), 6));
        assert_eq!(s.reload(), Reload::Unchanged, "the edit's look took it in");
        // nothing to change writes nothing
        let writes = m.0.borrow().writes;
        assert_eq!(s.edit(|_| (None, "kept")).unwrap(), ("kept", None));
        assert_eq!(m.0.borrow().writes, writes);
    }

    #[test]
    fn an_edit_is_refused_before_it_is_worked_out_as_the_document_says() {
        // a bad version: refused where the document refuses it, and kept aside where it doesn't
        let m = Memory::holding("1");
        let mut r: Saved<Number, Memory> = Saved::open(m.clone(), Refuse);
        let mut k: Saved<Number, Memory> = Saved::open(m.clone(), KeepCopy);
        m.set("x");
        let mut asked = false;
        assert!(matches!(r.edit(|n| { asked = true; (Some(n + 1), ()) }), Err(SaveError::Unreadable(e)) if e == "not a number"));
        assert!(!asked, "a refused edit isn't worked out");
        assert!(r.editable().is_err());
        assert_eq!(*k.editable().unwrap(), 1, "the value it had stands in");
        assert_eq!(k.edit(|n| (Some(n + 1), ())).unwrap(), ((), Some("copy".into())));
        assert_eq!((m.text().as_deref(), m.0.borrow().copy.as_deref()), (Some("2"), Some(&b"x"[..])));
        // one that can't be read is refused by both, and read again by the next edit
        m.0.borrow_mut().fail_reads = Some("locked".into());
        m.set("3");
        assert!(matches!(k.edit(|n| (Some(n + 1), ())), Err(SaveError::Unreadable(e)) if e == "locked"));
        assert!(matches!(k.editable(), Err(Unreadable::Blocked(_))));
        m.0.borrow_mut().fail_reads = None;
        assert_eq!(*k.editable().unwrap(), 3);
    }

    #[test]
    fn an_edit_from_the_value_seen_never_undoes_a_change_it_did_not_see() {
        let m = Memory::holding("1");
        let mut s: Saved<Number, Memory> = Saved::open(m.clone(), KeepCopy);
        // another program's change: refused, and it is the value now, which the next look reports
        m.set("5");
        assert!(matches!(s.edit_seen(|_| (Some(9), ())), Err(SaveError::Changed)));
        assert_eq!((m.text().as_deref(), *s.value()), (Some("5"), 5));
        assert_eq!(s.reload(), Reload::Changed(1));
        assert_eq!(s.reload(), Reload::Unchanged, "once");
        // a new version holding the same is no change, and the edit saves
        m.set("5");
        assert_eq!(s.edit_seen(|n| (Some(n + 1), ())).unwrap(), ((), None));
        assert_eq!(m.text().as_deref(), Some("6"));
        // deleted is a change too, unless the value was the default
        m.0.borrow_mut().bytes = None;
        m.0.borrow_mut().version += 1;
        assert!(matches!(s.edit_seen(|_| (Some(9), ())), Err(SaveError::Changed)));
        assert_eq!(s.reload(), Reload::Gone(6));
        m.0.borrow_mut().version += 1;
        assert!(s.edit_seen(|_| (Some(9), ())).is_ok());
        // a bad version since is kept aside, as this document does
        m.set("x");
        assert_eq!(s.edit_seen(|_| (Some(2), ())).unwrap(), ((), Some("copy".into())));
        assert_eq!((m.text().as_deref(), m.0.borrow().copy.as_deref()), (Some("2"), Some(&b"x"[..])));
        // and refused by one that refuses it
        let mut r: Saved<Number, Memory> = Saved::open(m.clone(), Refuse);
        m.set("y");
        assert!(matches!(r.edit_seen(|_| (Some(3), ())), Err(SaveError::Unreadable(_))));
        assert_eq!(m.text().as_deref(), Some("y"));
    }

    #[test]
    fn a_value_worked_out_while_the_document_did_not_read_is_never_saved_over_it() {
        // read while it was half written, so the value is the default; whole again by the save
        let m = Memory::holding("[");
        let mut s: Saved<Number, Memory> = Saved::open(m.clone(), KeepCopy);
        m.set("7");
        assert!(matches!(s.edit_seen(|_| (Some(1), ())), Err(SaveError::Changed)));
        assert_eq!(m.text().as_deref(), Some("7"));
        assert_eq!(s.reload(), Reload::Changed(0), "reported by the next look");
    }

    #[test]
    fn save_errors_read_the_same_everywhere() {
        let e = |k| io::Error::other(k);
        assert_eq!(SaveError::Write(e("disk full")).describe("config.json"), "disk full");
        assert_eq!(SaveError::Copy(e("read-only")).describe("config.json"), "read-only (keeping a copy of config.json)");
        assert_eq!(SaveError::Unreadable("locked".into()).describe("schedule.json"),
                   "schedule.json doesn't read (locked), so it isn't saved over; fix or move it and try again");
        assert_eq!(SaveError::Changed.describe("schedule.json"),
                   "schedule.json was changed elsewhere meanwhile, so this change isn't saved; try again");
    }

    #[test]
    fn copies_go_beside_the_file() {
        assert_eq!(SavedFile::new(PathBuf::from("d/config.json")).copy_path(), PathBuf::from("d/config.invalid.json"));
        assert_eq!(SavedFile::new(PathBuf::from("d/notes")).copy_path(), PathBuf::from("d/notes.invalid"));
    }

    #[test]
    fn a_kept_copy_is_never_written_over() {
        use crate::store::tests::temp_dir;
        let dir = temp_dir("saved-copies");
        let mut f = SavedFile::new(dir.join("n.json"));
        let first = dir.join("n.invalid.json");
        assert_eq!(f.keep_copy(b"x").unwrap(), first.display().to_string());
        // the same bytes again reuse it
        assert_eq!(f.keep_copy(b"x").unwrap(), first.display().to_string());
        // other bytes go to a stamped name, and the first copy stands
        let second = PathBuf::from(f.keep_copy(b"y").unwrap());
        let name = second.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("n.invalid-") && name.ends_with(".json"), "{name}");
        assert_eq!((std::fs::read(&first).unwrap(), std::fs::read(&second).unwrap()), (b"x".to_vec(), b"y".to_vec()));
        // the same bytes again, a second later, reuse that one rather than add another
        assert_eq!(f.keep_copy(b"y").unwrap(), second.display().to_string());
        assert_eq!(f.copy_target(b"y", 9).unwrap(), (second.clone(), true));
        // within the same second, a third is numbered
        assert_eq!(f.copy_target(b"z", 7).unwrap(), (dir.join("n.invalid-7.json"), false));
        std::fs::write(dir.join("n.invalid-7.json"), "w").unwrap();
        assert_eq!(f.copy_target(b"z", 7).unwrap(), (dir.join("n.invalid-7-2.json"), false));
        // and the search for a name ends
        for n in 2..=1000 {
            std::fs::write(dir.join(format!("n.invalid-5-{n}.json")), "t").unwrap();
        }
        std::fs::write(dir.join("n.invalid-5.json"), "t").unwrap();
        assert!(f.copy_target(b"z", 5).is_err());
        // a name taken meanwhile is never written over
        assert_eq!(write_new(&first, b"q").unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&first).unwrap(), b"x");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
