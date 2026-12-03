//! A record that the wallpaper is running, written to the settings folder at launch and removed
//! when it quits. One still there at the next launch means that run ended without quitting: a
//! hard crash (an access violation in a driver, a stack overflow, an abort), the process killed,
//! or the PC losing power. A record left by a crash, rather than written in the crash handler,
//! also covers the failures no handler sees (an abort ends the process without running one). The
//! Windows crash handler adds the exception to it when it can (`crash_line`).

use std::path::{Path, PathBuf};

const FILE: &str = "unclean-exit";

pub fn path() -> PathBuf {
    deepfield_core::config_store::dir().join(FILE)
}

/// The record's line while the wallpaper shows on the desktop (Show on Desktop on), so whoever
/// finds the record knows whether a last frame may be left behind the icons.
const SHOWING: &str = "showing on the desktop";

/// What the last run's record says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastRun {
    /// Its lines, joined with "; ", for the log.
    pub text: String,
    /// The wallpaper was showing on the desktop when it ended, so its last frame may still be.
    pub showing: bool,
}

/// The record at `path`, if there is one.
pub fn read(path: &Path) -> Option<LastRun> {
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let showing = lines.contains(&SHOWING);
    let text = if lines.is_empty() { "no details".to_string() } else { lines.join("; ") };
    Some(LastRun { text, showing })
}

/// Adds `line` to the record at `path` if there is one (the crash helper's note). Never makes
/// one, which a run that has quit since would then report as a crash.
pub fn append(path: &Path, line: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(path) {
        let _ = writeln!(f, "{line}");
    }
}

/// This run's record, removed when dropped: on a quit, an error that ends the run, and a panic
/// that unwinds out of it (the crash message has told the user then). Not by a hard crash.
pub struct Running {
    path: PathBuf,
    about: String,
    showing: bool,
}

impl Running {
    /// Writes this run's record (`about` says which run it is) at `path`, and returns what the
    /// last run's said if it didn't quit cleanly.
    pub fn begin(path: PathBuf, about: &str) -> (Running, Option<LastRun>) {
        let last = read(&path);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let running = Running { path, about: about.to_string(), showing: false };
        if let Err(e) = running.write() {
            log_warn!("couldn't record that Deep Field is running ({e}); a crash won't be noticed at the next launch");
        }
        (running, last)
    }

    /// Whether the wallpaper shows on the desktop now; the record follows it.
    pub fn showing(&mut self, on: bool) {
        if on != self.showing {
            self.showing = on;
            if let Err(e) = self.write() {
                log_warn!("couldn't update the running record: {e}");
            }
        }
    }

    fn write(&self) -> std::io::Result<()> {
        let showing = if self.showing { format!("{SHOWING}\n") } else { String::new() };
        std::fs::write(&self.path, format!("{}\n{showing}", self.about))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        end(&self.path);
    }
}

/// A clean end, also where the process may be ended before `Running` drops (the session ending).
pub fn end(path: &Path) {
    let _ = std::fs::remove_file(path);
}

/// Bytes written into a fixed buffer, cut off when it is full. A crash handler can't count on the
/// heap, so the line is put together here, on the stack.
struct Line<'a> {
    out: &'a mut [u8],
    len: usize,
}

impl Line<'_> {
    fn push(&mut self, bytes: &[u8]) {
        for &b in bytes {
            if self.len < self.out.len() {
                self.out[self.len] = b;
                self.len += 1;
            }
        }
    }

    fn hex(&mut self, v: u64, min_digits: u32) {
        self.push(b"0x");
        let digits = (64 - v.leading_zeros()).div_ceil(4).max(min_digits);
        for i in (0..digits).rev() {
            self.push(&[b"0123456789ABCDEF"[(v >> (i * 4)) as usize & 0xF]]);
        }
    }
}

/// The record's line for a crash, written into `out` without the heap: the exception's code and
/// where it happened, as the module's file name and the offset in it when `module` (its path, as
/// UTF-16) is known, else the address. Returns the bytes written.
pub fn crash_line(code: u32, module: &[u16], address: usize, offset: usize, out: &mut [u8]) -> usize {
    let mut line = Line { out, len: 0 };
    line.push(b"crashed with exception ");
    line.hex(code as u64, 8);
    let name = module.rsplit(|&c| c == b'\\' as u16 || c == b'/' as u16).next().unwrap_or(&[]);
    if name.is_empty() {
        line.push(b" at ");
        line.hex(address as u64, 1);
    } else {
        line.push(b" in ");
        for c in char::decode_utf16(name.iter().copied()) {
            let mut utf8 = [0u8; 4];
            line.push(c.unwrap_or(char::REPLACEMENT_CHARACTER).encode_utf8(&mut utf8).as_bytes());
        }
        line.push(b"+");
        line.hex(offset as u64, 1);
    }
    line.push(b"\n");
    line.len
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(code: u32, module: &str, address: usize, offset: usize) -> String {
        let wide: Vec<u16> = module.encode_utf16().collect();
        let mut out = [0u8; 128];
        let n = crash_line(code, &wide, address, offset, &mut out);
        String::from_utf8(out[..n].to_vec()).unwrap()
    }

    #[test]
    fn a_crash_line_names_the_module_and_offset() {
        assert_eq!(line(0xC000_0005, r"C:\Windows\System32\DriverStore\nvwgf2umx.dll", 0x7FF8_1234_5678, 0x1A2B),
                   "crashed with exception 0xC0000005 in nvwgf2umx.dll+0x1A2B\n");
        assert_eq!(line(0xC000_00FD, "", 0x7FF8_1234_5678, 0), "crashed with exception 0xC00000FD at 0x7FF812345678\n");
    }

    #[test]
    fn a_crash_line_is_cut_to_the_buffer() {
        let mut out = [0u8; 10];
        assert_eq!(crash_line(5, &[], 0, 0, &mut out), 10);
        assert_eq!(&out, b"crashed wi");
    }

    #[test]
    fn a_record_left_behind_is_reported_once_and_a_clean_end_leaves_none() {
        let dir = std::env::temp_dir().join(format!("deepfield-unclean-{}", std::process::id()));
        let path = dir.join(FILE);
        let _ = std::fs::remove_dir_all(&dir);
        // a first run, and a clean quit; the helper's note makes no record after it
        let (running, last) = Running::begin(path.clone(), "run 1");
        assert_eq!(last, None);
        assert!(path.exists());
        drop(running);
        assert!(!path.exists());
        append(&path, "a late note");
        assert!(!path.exists());
        // a run that crashed while showing (the record isn't removed), with the handler's line added
        let (mut running, _) = Running::begin(path.clone(), "run 2");
        running.showing(true);
        std::mem::forget(running);
        let mut out = [0u8; 64];
        let n = crash_line(0xC000_0005, &[], 0x10, 0, &mut out);
        let mut text = std::fs::read(&path).unwrap();
        text.extend_from_slice(&out[..n]);
        std::fs::write(&path, text).unwrap();
        append(&path, "helper ran");
        let (mut running, last) = Running::begin(path.clone(), "run 3");
        assert_eq!(last, Some(LastRun {
            text: "run 2; showing on the desktop; crashed with exception 0xC0000005 at 0x10; helper ran".into(),
            showing: true,
        }));
        // one turned off before it ended
        running.showing(true);
        running.showing(false);
        std::mem::forget(running);
        let (running, last) = Running::begin(path.clone(), "run 4");
        assert_eq!(last, Some(LastRun { text: "run 3".into(), showing: false }));
        drop(running);
        let (running, last) = Running::begin(path.clone(), "run 5");
        assert_eq!(last, None);
        drop(running);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
