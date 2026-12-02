//! Saving an export (a still or a movie) without risking the file it replaces: the new file is
//! written under a temporary name next to the target and renamed over it only once it is
//! complete, so a failed or abandoned export leaves the old file as it was.

use std::path::{Path, PathBuf};

/// The temporary name an export to `target` is written under: `wall.mp4` becomes
/// `wall.partial.mp4`, in the same folder (so the rename stays on one volume and is atomic). The
/// extension stays because Media Foundation picks the container from it.
pub fn partial_path(target: &Path) -> PathBuf {
    let stem = target.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let name = match target.extension() {
        Some(ext) => format!("{stem}.partial.{}", ext.to_string_lossy()),
        None => format!("{stem}.partial"),
    };
    target.with_file_name(name)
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

/// Runs `write` with a temporary path next to `target`, and renames its file over `target` when
/// `write` succeeds. When it fails (or panics) the temporary file is deleted and `target` is
/// untouched. A temporary file left by an earlier crash is cleared first.
pub fn write_replacing<T>(target: &Path, write: impl FnOnce(&Path) -> Result<T, String>) -> Result<T, String> {
    let temp = partial_path(target);
    discard(&temp);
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
        assert_eq!(partial_path(Path::new("/a/b/wall.mp4")), Path::new("/a/b/wall.partial.mp4"));
        assert_eq!(partial_path(Path::new("wall.tar.png")), Path::new("wall.tar.partial.png"));
        assert_eq!(partial_path(Path::new("/a/wall")), Path::new("/a/wall.partial"));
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
        assert!(!partial_path(&target).exists());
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
        assert!(!partial_path(&target).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failed_rename_keeps_the_finished_file_and_names_it() {
        let dir = scratch("rename");
        // a folder at the target's path makes the rename fail
        let target = dir.join("a.png");
        std::fs::create_dir(&target).unwrap();
        let err = write_replacing(&target, |tmp| std::fs::write(tmp, b"done").map_err(|e| e.to_string())).unwrap_err();
        assert!(err.contains("a.partial.png"), "{err}");
        assert_eq!(std::fs::read(partial_path(&target)).unwrap(), b"done");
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
        assert!(!partial_path(&target).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
