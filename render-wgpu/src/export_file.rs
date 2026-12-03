//! Saving an export (a still or a movie) without risking the file it replaces: the new file is
//! written under a temporary name next to the target and renamed over it only once it is
//! complete, so a failed or abandoned export leaves the old file as it was.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// A temporary name an export to `target` may be written under: `wall.mp4` becomes
/// `wall.partial-<process>-<n>.mp4`, in the same folder (so the rename stays on one volume and is
/// atomic). The extension stays because Media Foundation picks the container from it.
fn partial_path(target: &Path, n: u64) -> PathBuf {
    let stem = target.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let tag = format!("partial-{}-{n}", std::process::id());
    let name = match target.extension() {
        Some(ext) => format!("{stem}.{tag}.{}", ext.to_string_lossy()),
        None => format!("{stem}.{tag}"),
    };
    target.with_file_name(name)
}

/// Makes the temporary file for an export to `target`, at a name nothing uses: created here, so
/// it is ours to delete. A file already at a name is never touched, since it may be a finished
/// export kept after a failed rename, or a file of the user's.
fn claim_temp(target: &Path) -> Result<PathBuf, String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    claim_temp_from(target, &NEXT)
}

/// `claim_temp`, numbering the names from `next`.
fn claim_temp_from(target: &Path, next: &AtomicU64) -> Result<PathBuf, String> {
    let mut last = None;
    for _ in 0..100 {
        let temp = partial_path(target, next.fetch_add(1, Ordering::Relaxed));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(_) => return Ok(temp),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => last = Some(e),
            Err(e) => return Err(format!("could not write next to {}: {e}", target.display())),
        }
    }
    Err(format!("could not write next to {}: {}", target.display(), last.expect("the loop ran")))
}

/// The path a save dialog returned, checked against the file type being saved (`ext` without the
/// dot). No extension gets `ext`; the right one is kept as typed; any other is refused rather
/// than rewritten, since the dialog already asked about replacing the name it was given, and
/// `wall.jpg` must not end up holding PNG bytes.
pub fn checked_extension(path: &Path, ext: &str) -> Result<PathBuf, String> {
    match path.extension() {
        None => {
            let mut name = path.as_os_str().to_os_string();
            name.push(".");
            name.push(ext);
            Ok(PathBuf::from(name))
        }
        Some(have) if have.to_string_lossy().eq_ignore_ascii_case(ext) => Ok(path.to_path_buf()),
        Some(have) => Err(format!(
            "this file type is .{ext}, not .{}; pick a name ending in .{ext}",
            have.to_string_lossy()
        )),
    }
}

/// Removes `path`, saying so when that fails for a reason other than the file not being there.
fn discard(path: &Path) {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            eprintln!("deepfield: couldn't delete the unfinished {}: {e}", path.display());
        }
        _ => {}
    }
}

/// Deletes the temporary file unless the export was committed, including when `write` panics.
struct Cleanup<'a> {
    temp: &'a Path,
    keep: bool,
}

impl Drop for Cleanup<'_> {
    fn drop(&mut self) {
        if !self.keep {
            discard(self.temp);
        }
    }
}

/// Replaces `target` with `temp`. On Windows `rename` replaces an existing file; an antivirus
/// scan or the encoder can still hold the new file for a moment, so a refusal is retried briefly.
fn replace(temp: &Path, target: &Path) -> Result<(), String> {
    let mut last = None;
    for attempt in 0..5 {
        match std::fs::rename(temp, target) {
            Ok(()) => return Ok(()),
            Err(e) => last = Some(e),
        }
        if attempt < 4 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    let e = last.expect("the loop ran");
    Err(format!("could not replace {}: {e}", target.display()))
}

/// Runs `write` with a temporary path next to `target` (an empty file made for it), and renames
/// its file over `target` when `write` succeeds. When it fails (or panics) the temporary file is
/// deleted and `target` is untouched. Only the file made for this call is ever deleted.
pub fn write_replacing<T>(target: &Path, write: impl FnOnce(&Path) -> Result<T, String>) -> Result<T, String> {
    let temp = claim_temp(target)?;
    let mut cleanup = Cleanup { temp: &temp, keep: false };
    let value = write(&temp)?;
    // from here the temporary file is a finished export: if the rename fails (the target is open
    // in a player, say) it is kept and named, not thrown away with the minutes it took
    cleanup.keep = true;
    replace(&temp, target).map_err(|e| format!("{e}; the finished file is kept as {}", temp.display()))?;
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_name_keeps_the_extension_and_folder() {
        let pid = std::process::id();
        assert_eq!(partial_path(Path::new("/a/b/wall.mp4"), 3), PathBuf::from(format!("/a/b/wall.partial-{pid}-3.mp4")));
        assert_eq!(partial_path(Path::new("wall.tar.png"), 0), PathBuf::from(format!("wall.tar.partial-{pid}-0.png")));
        assert_eq!(partial_path(Path::new("/a/wall"), 1), PathBuf::from(format!("/a/wall.partial-{pid}-1")));
    }

    /// The files in `dir` with "partial" in their names.
    fn partials(dir: &Path) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().flatten().map(|f| f.path())
            .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().contains("partial"))).collect();
        v.sort();
        v
    }

    #[test]
    fn extension_is_checked_not_rewritten() {
        assert_eq!(checked_extension(Path::new("/a/wall"), "png"), Ok(PathBuf::from("/a/wall.png")));
        assert_eq!(checked_extension(Path::new("/a/wall.PNG"), "png"), Ok(PathBuf::from("/a/wall.PNG")));
        assert!(checked_extension(Path::new("/a/wall.jpg"), "png").unwrap_err().contains(".png"));
        assert!(checked_extension(Path::new("/a/wall.mov"), "mp4").is_err());
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("deepfield-export-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn success_replaces_the_target_and_leaves_no_temp() {
        let dir = scratch("ok");
        let target = dir.join("a.png");
        std::fs::write(&target, b"old").unwrap();
        write_replacing(&target, |tmp| std::fs::write(tmp, b"new").map_err(|e| e.to_string())).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new");
        assert!(partials(&dir).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn failure_keeps_the_old_file_and_deletes_the_temp() {
        let dir = scratch("fail");
        let target = dir.join("a.png");
        std::fs::write(&target, b"old").unwrap();
        let result: Result<(), String> = write_replacing(&target, |tmp| {
            std::fs::write(tmp, b"half").unwrap();
            Err("disk full".into())
        });
        assert_eq!(result, Err("disk full".to_string()));
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        assert!(partials(&dir).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failed_rename_keeps_the_finished_file_and_names_it() {
        let dir = scratch("rename");
        // a folder at the target's path makes the rename fail
        let target = dir.join("a.png");
        std::fs::create_dir(&target).unwrap();
        let err = write_replacing(&target, |tmp| std::fs::write(tmp, b"done").map_err(|e| e.to_string())).unwrap_err();
        let kept = partials(&dir);
        assert_eq!(kept.len(), 1);
        assert!(err.contains(&*kept[0].to_string_lossy()), "{err}");
        assert_eq!(std::fs::read(&kept[0]).unwrap(), b"done");
        // a second try that fails the same way keeps both finished files
        write_replacing(&target, |tmp| std::fs::write(tmp, b"again").map_err(|e| e.to_string())).unwrap_err();
        let both = partials(&dir);
        assert_eq!(both.len(), 2);
        assert!(both.contains(&kept[0]));
        assert_eq!(std::fs::read(&kept[0]).unwrap(), b"done");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_panic_deletes_the_temp_too() {
        let dir = scratch("panic");
        let target = dir.join("a.png");
        let t = target.clone();
        let caught = std::panic::catch_unwind(move || {
            let _: Result<(), String> = write_replacing(&t, |tmp| {
                std::fs::write(tmp, b"half").unwrap();
                panic!("renderer died");
            });
        });
        assert!(caught.is_err());
        assert!(partials(&dir).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn files_at_other_partial_names_are_never_touched() {
        let dir = scratch("theirs");
        let target = dir.join("a.png");
        // the old fixed name: a finished export kept by an earlier version, or the user's file
        let old = dir.join("a.partial.png");
        std::fs::write(&old, b"kept").unwrap();
        let ok: Result<(), String> = write_replacing(&target, |_| Err("cancelled".into()));
        assert!(ok.is_err());
        write_replacing(&target, |tmp| std::fs::write(tmp, b"new").map_err(|e| e.to_string())).unwrap();
        assert_eq!(std::fs::read(&old).unwrap(), b"kept");
        assert_eq!(std::fs::read(&target).unwrap(), b"new");
        assert_eq!(partials(&dir), vec![old]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_name_in_use_is_skipped_not_taken_over() {
        let dir = scratch("taken");
        let target = dir.join("a.mp4");
        let taken = partial_path(&target, 0);
        std::fs::write(&taken, b"someone's").unwrap();
        let next = AtomicU64::new(0);
        let temp = claim_temp_from(&target, &next).unwrap();
        assert_eq!(temp, partial_path(&target, 1));
        assert_eq!(std::fs::read(&taken).unwrap(), b"someone's");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
