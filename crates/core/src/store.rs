//! Writing and watching the saved files. The wallpaper, the Customize window and the command line
//! are separate processes that read each other's saves, so a save must never be seen half done and
//! a read that fails must be tried again rather than taken as the file's new state.

use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

/// Writes `text` to a temporary file beside `path` and renames it into place, so a reader sees the
/// old file or the new one, never a truncated one, and a crash mid-write leaves the old file whole.
pub fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    write_atomic_bytes(path, text.as_bytes())
}

/// `write_atomic` for binary files (cached maps and flows).
pub fn write_atomic_bytes(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_atomic_stamped(path, bytes).map(|_| ())
}

/// `write_atomic_bytes`, returning the new file's metadata as it was before the rename (which
/// keeps its time and length), so a save can tell its own version from one another process writes
/// straight after.
pub fn write_atomic_stamped(path: &Path, bytes: &[u8]) -> io::Result<std::fs::Metadata> {
    let staged = Staged::write(path, bytes)?;
    let meta = staged.meta.clone();
    staged.commit().map(|_| meta)
}

/// A new version of a file written and synced beside it, not yet in place: `write_atomic` in two
/// halves, so the slow half (writing, syncing) can run where a wait doesn't matter and the rename
/// where it must happen (under a lock, or once the data is known to be good). Dropped without
/// `commit`, the temporary file is removed.
#[derive(Debug)]
pub struct Staged {
    tmp: PathBuf,
    path: PathBuf,
    meta: std::fs::Metadata,
    done: bool,
}

impl Staged {
    pub fn write(path: &Path, bytes: &[u8]) -> io::Result<Staged> {
        let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        std::fs::create_dir_all(dir)?;
        let name = path.file_name().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file name"))?;
        // unique per process and per call, so two processes (or threads) saving at once don't
        // write into the same temporary file
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let tmp = dir.join(format!(".{}.{}-{}.tmp", name.to_string_lossy(), std::process::id(),
                                   COUNT.fetch_add(1, Ordering::Relaxed)));
        let written = File::create(&tmp).and_then(|mut f| {
            f.write_all(bytes)?;
            // on disk before the rename, so a power cut can't leave the new name on empty data
            f.sync_all()?;
            f.metadata()
        });
        match written {
            Ok(meta) => Ok(Staged { tmp, path: path.to_path_buf(), meta, done: false }),
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                Err(e)
            }
        }
    }

    /// Renames the new version into place (removing the temporary file if that fails).
    pub fn commit(mut self) -> io::Result<()> {
        rename(&self.tmp, &self.path)?;
        self.done = true;
        Ok(())
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if !self.done {
            let _ = std::fs::remove_file(&self.tmp);
        }
    }
}

/// Windows refuses to replace a file another process has open without delete sharing (a virus
/// scanner, an editor, a backup tool) and the hold is usually brief, so try a few more times.
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let mut tries = 0;
    loop {
        match std::fs::rename(from, to) {
            // access denied, sharing violation, lock violation
            Err(e) if cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33)) && tries < 10 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(25));
            }
            r => return r,
        }
    }
}

/// Marks a cache file as just used, so `trim_cache` keeps it over ones not used for longer. A
/// failure only makes the file look older.
pub fn touch(path: &Path) {
    let _ = File::options().write(true).open(path).and_then(|f| f.set_modified(SystemTime::now()));
}

/// Keeps a cache folder (and its subfolders) to `max_bytes`. Only files `evictable` accepts count
/// or go. Files with the same name before the extension, in the same folder, are one entry (a
/// frame's map, flow and note go together); the entries used longest ago go first, judged by
/// their newest file (`touch` moves a file's time on each use). A temporary file from a write
/// that never finished (a crash, a power cut) is removed once it is an hour old; a younger one may
/// still be being written, so it is left alone. Returns how many files went.
pub fn trim_cache(dir: &Path, max_bytes: u64, evictable: impl Fn(&Path) -> bool) -> usize {
    use std::collections::HashMap;
    type Groups = HashMap<(PathBuf, std::ffi::OsString), (SystemTime, u64, Vec<PathBuf>)>;
    fn walk(dir: &Path, depth: u32, evictable: &dyn Fn(&Path) -> bool, groups: &mut Groups, stale: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            let path = entry.path();
            if meta.is_dir() {
                if depth < 4 {
                    walk(&path, depth + 1, evictable, groups, stale);
                }
                continue;
            }
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            if path.extension().is_some_and(|e| e == "tmp") {
                let age = SystemTime::now().duration_since(modified).unwrap_or_default();
                if age > Duration::from_secs(3600) {
                    stale.push(path);
                }
                continue;
            }
            let Some(stem) = path.file_stem().map(|s| s.to_os_string()) else { continue };
            if !evictable(&path) {
                continue;
            }
            let g = groups.entry((dir.to_path_buf(), stem)).or_insert((SystemTime::UNIX_EPOCH, 0, Vec::new()));
            g.0 = g.0.max(modified);
            g.1 += meta.len();
            g.2.push(path);
        }
    }
    let (mut groups, mut stale) = (Groups::new(), Vec::new());
    walk(dir, 0, &evictable, &mut groups, &mut stale);
    let mut removed = stale.iter().filter(|p| std::fs::remove_file(p).is_ok()).count();
    let mut total: u64 = groups.values().map(|g| g.1).sum();
    let mut groups: Vec<_> = groups.into_values().collect();
    groups.sort_by_key(|g| g.0);
    for (_, len, paths) in &groups {
        if total <= max_bytes {
            break;
        }
        removed += paths.iter().filter(|p| std::fs::remove_file(p).is_ok()).count();
        // counted as gone either way: one that can't be removed now shouldn't empty the rest
        total = total.saturating_sub(*len);
    }
    removed
}

/// A file's modification time and length, what tells a new version from the one already read.
type Stamp = Option<(SystemTime, u64)>;

fn stamp(path: &Path) -> Stamp {
    std::fs::metadata(path).ok().and_then(|m| Some((m.modified().ok()?, m.len())))
}

/// Notices another process changing a file. A version counts as seen only once it has read, so
/// one caught mid-write, or a typo fixed within the same clock tick, is read again on the next look.
pub struct Watcher {
    path: PathBuf,
    /// None until the first read
    seen: Option<Stamp>,
    /// the version last reported as unreadable, so it is reported once while still retried
    failed: Option<Stamp>,
}

impl Watcher {
    pub fn new(path: PathBuf) -> Watcher {
        Watcher { path, seen: None, failed: None }
    }

    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    /// The file as it is now counts as seen: after this process saved it.
    pub fn mark_seen(&mut self) {
        self.seen = Some(stamp(&self.path));
        self.failed = None;
    }

    /// Reads the file through `parse` when it changed since it last read: Ok(Some) with the new
    /// value, Ok(None) when unchanged, Err the first time a version does not read (later looks at
    /// that version try again but stay quiet).
    pub fn read<T, E>(&mut self, parse: impl FnOnce(io::Result<String>) -> Result<T, E>)
                      -> Result<Option<T>, E> {
        // taken before the read, so a write landing during it shows as a change next time
        let now = stamp(&self.path);
        if self.seen == Some(now) {
            return Ok(None);
        }
        match parse(std::fs::read_to_string(&self.path)) {
            Ok(v) => {
                self.seen = Some(now);
                self.failed = None;
                Ok(Some(v))
            }
            Err(_) if self.failed == Some(now) => Ok(None),
            Err(e) => {
                self.failed = Some(now);
                Err(e)
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A fresh, empty folder under the system's temp folder.
    pub(crate) fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("deepfield-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Gives `path` the modification time `t`, as a second write within one clock tick would.
    pub(crate) fn set_mtime(path: &Path, t: SystemTime) {
        File::options().write(true).open(path).unwrap().set_modified(t).unwrap();
    }

    #[test]
    fn a_reader_never_sees_half_a_save() {
        let dir = temp_dir("atomic");
        let path = dir.join("big.json");
        let a = format!("[{}]", vec!["1"; 200_000].join(","));
        let b = format!("[{}]", vec!["2"; 150_000].join(","));
        write_atomic(&path, &a).unwrap();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let writer = {
            let (path, a, b, stop) = (path.clone(), a.clone(), b.clone(), stop.clone());
            std::thread::spawn(move || {
                let mut n = 0;
                while !stop.load(Ordering::Relaxed) {
                    write_atomic(&path, if n % 2 == 0 { &b } else { &a }).unwrap();
                    n += 1;
                }
                n
            })
        };
        let mut reads = 0;
        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_millis(1500) {
            // Windows can refuse the open for the instant of a rename; that's a failed read the
            // watcher retries, not a partial one
            if let Ok(t) = std::fs::read_to_string(&path) {
                assert!(t == a || t == b, "read {} bytes, neither whole version", t.len());
                reads += 1;
            }
        }
        stop.store(true, Ordering::Relaxed);
        let writes = writer.join().unwrap();
        assert!(reads > 10 && writes > 2, "{reads} reads, {writes} writes");
        // no temporary files left behind
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_staged_file_takes_its_place_only_when_committed() {
        let dir = temp_dir("staged");
        let path = dir.join("map.jpg");
        write_atomic_bytes(&path, b"old").unwrap();
        let count = || std::fs::read_dir(&dir).unwrap().count();
        let dropped = Staged::write(&path, b"bad").unwrap();
        assert_eq!((std::fs::read(&path).unwrap(), count()), (b"old".to_vec(), 2), "written beside it");
        drop(dropped);
        assert_eq!((std::fs::read(&path).unwrap(), count()), (b"old".to_vec(), 1), "and removed unused");
        Staged::write(&path, b"new").unwrap().commit().unwrap();
        assert_eq!((std::fs::read(&path).unwrap(), count()), (b"new".to_vec(), 1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_write_is_reported_and_leaves_no_file() {
        let dir = temp_dir("unwritable");
        // a file where the folder should be, which no system can create a file inside
        std::fs::write(dir.join("not-a-folder"), "x").unwrap();
        assert!(write_atomic(&dir.join("not-a-folder").join("a.json"), "{}").is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trimming_a_cache_removes_the_longest_unused_files_first() {
        let dir = temp_dir("trim");
        let sub = dir.join("gibs");
        let base = SystemTime::now() - Duration::from_secs(100_000);
        // five 1000-byte files, file k last used k hours after `base`, two of them in a subfolder
        let paths: Vec<PathBuf> = (0..5).map(|k| if k % 2 == 0 { dir.join(format!("{k}.png")) } else { sub.join(format!("{k}.flow")) }).collect();
        for (k, p) in paths.iter().enumerate() {
            write_atomic_bytes(p, &[k as u8; 1000]).unwrap();
            set_mtime(p, base + Duration::from_secs(3600 * k as u64));
        }
        // one the caller keeps, oldest of all, which neither counts nor goes
        let kept = dir.join("colormap.xml");
        std::fs::write(&kept, [0u8; 5000]).unwrap();
        set_mtime(&kept, base - Duration::from_secs(3600));
        let all = |p: &Path| p.extension().is_some_and(|e| e != "xml");
        // under the cap: nothing goes
        assert_eq!(trim_cache(&dir, 5000, all), 0);
        // using the oldest makes it the newest
        touch(&paths[0]);
        assert_eq!(trim_cache(&dir, 3000, all), 2);
        let left: Vec<bool> = paths.iter().map(|p| p.exists()).collect();
        assert_eq!(left, [true, false, false, true, true]);
        assert!(kept.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trimming_removes_a_frames_files_together() {
        let dir = temp_dir("trim-group");
        let base = SystemTime::now() - Duration::from_secs(100_000);
        for (k, t) in [(0u64, "100"), (1, "200")] {
            for ext in ["png", "flow", "partial"] {
                let p = dir.join(format!("{t}.{ext}"));
                std::fs::write(&p, [0u8; 100]).unwrap();
                set_mtime(&p, base + Duration::from_secs(3600 * k));
            }
        }
        // a frame's newest file sets its age: 100's map was used last, so 200 goes
        touch(&dir.join("100.png"));
        assert_eq!(trim_cache(&dir, 400, |_| true), 3);
        assert!(dir.join("100.partial").exists() && !dir.join("200.partial").exists() && !dir.join("200.png").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trimming_removes_only_abandoned_temporary_files() {
        let dir = temp_dir("trim-tmp");
        let old = dir.join(".1.png.99-0.tmp");
        let young = dir.join("2.png.tmp");
        std::fs::write(&old, [0u8; 10]).unwrap();
        std::fs::write(&young, [0u8; 10]).unwrap();
        set_mtime(&old, SystemTime::now() - Duration::from_secs(7200));
        assert_eq!(trim_cache(&dir, 1 << 30, |_| true), 1);
        assert!(!old.exists() && young.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn binary_writes_leave_only_the_file() {
        let dir = temp_dir("atomic-bytes");
        let path = dir.join("sub").join("1.flow");
        write_atomic_bytes(&path, &[1, 2, 3]).unwrap();
        write_atomic_bytes(&path, &[4, 5]).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), [4, 5]);
        assert_eq!(std::fs::read_dir(dir.join("sub")).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unreadable_version_is_reported_once_and_retried() {
        let dir = temp_dir("watcher");
        let path = dir.join("n.json");
        let parse = |t: io::Result<String>| t.map_err(|e| e.to_string())?.trim().parse::<i64>().map_err(|e| e.to_string());
        std::fs::write(&path, "1").unwrap();
        let mut w = Watcher::new(path.clone());
        assert_eq!(w.read(parse), Ok(Some(1)));
        assert_eq!(w.read(parse), Ok(None));
        // a bad version, then a good one of the same length with the same time
        let t = SystemTime::now() + Duration::from_secs(5);
        std::fs::write(&path, "x").unwrap();
        set_mtime(&path, t);
        assert!(w.read(parse).is_err());
        assert_eq!(w.read(parse), Ok(None));
        std::fs::write(&path, "2").unwrap();
        set_mtime(&path, t);
        assert_eq!(w.read(parse), Ok(Some(2)));
        assert_eq!(w.read(parse), Ok(None));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
