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
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file name"))?;
    // unique per process and per call, so two processes (or threads) saving at once don't write
    // into the same temporary file
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let tmp = dir.join(format!(".{}.{}-{}.tmp", name.to_string_lossy(), std::process::id(),
                               COUNT.fetch_add(1, Ordering::Relaxed)));
    let written = File::create(&tmp)
        .and_then(|mut f| {
            f.write_all(text.as_bytes())?;
            // on disk before the rename, so a power cut can't leave the new name on empty data
            f.sync_all()
        })
        .and_then(|_| rename(&tmp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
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
    pub fn read<T>(&mut self, parse: impl FnOnce(io::Result<String>) -> Result<T, String>)
                   -> Result<Option<T>, String> {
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
    fn a_failed_write_is_reported_and_leaves_no_file() {
        let dir = temp_dir("unwritable");
        // a file where the folder should be, which no system can create a file inside
        std::fs::write(dir.join("not-a-folder"), "x").unwrap();
        assert!(write_atomic(&dir.join("not-a-folder").join("a.json"), "{}").is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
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
