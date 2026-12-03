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

/// The record's line while a frame we drew may be behind the desktop icons (one was presented
/// and the desktop picture hasn't been set again since), so whoever finds the record knows
/// whether the desktop picture needs setting again.
pub const SHOWING: &str = "showing on the desktop";
/// The line that says no frame is left there. The last of the two lines in the record counts, so
/// the crash handler can add the state at the moment of the crash after what the loop wrote.
pub const NOT_SHOWING: &str = "nothing left on the desktop";

/// The crash helper's notes (`deepfield-wallpaper --restore-desktop-after`). The first two mean it
/// saw to the desktop picture, so the next launch leaves it alone.
pub const HELPER_RESTORED: &str = "the crash helper set the desktop picture again";
pub const HELPER_LEFT_ALONE: &str = "the crash helper left the desktop picture alone: the wallpaper wasn't showing";
pub const HELPER_COULDNT_WAIT: &str =
    "the crash helper couldn't wait for the crashed run; the desktop picture was left alone";

/// How the crash handler's line starts (`crash_line`). Only a record with one is a crash worth
/// telling the user about; power loss or `taskkill /F` leave a record without it, which the log
/// reports and the tray doesn't.
pub const CRASHED: &str = "crashed with exception ";

/// The line the tray's thread adds when Quit found the wallpaper's loop stuck and it ended the
/// process itself.
pub const HUNG_QUIT: &str = "quit from the tray while the wallpaper's loop was stuck";

/// What the last run's record says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastRun {
    /// Its lines, joined with "; ", for the log.
    pub text: String,
    /// A frame was left on the desktop when it ended, so it may still be behind the icons.
    pub showing: bool,
    /// The crash helper has already seen to the desktop picture.
    pub helper_done: bool,
    /// The crash handler recorded an exception (`CRASHED`): a crash, not power loss or a kill.
    pub crashed: bool,
}

impl LastRun {
    /// Whether the next launch must set the desktop picture again: a frame was left behind and
    /// the crash helper didn't already deal with it (restoring twice re-sets the background and
    /// moves a slideshow on).
    pub fn needs_restore(&self) -> bool {
        self.showing && !self.helper_done
    }
}

/// The record at `path`, if there is one.
pub fn read(path: &Path) -> Option<LastRun> {
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let showing = lines.iter().rev().find(|l| **l == SHOWING || **l == NOT_SHOWING).is_some_and(|l| *l == SHOWING);
    let helper_done = lines.iter().any(|l| *l == HELPER_RESTORED || *l == HELPER_LEFT_ALONE);
    let crashed = lines.iter().any(|l| l.starts_with(CRASHED));
    let text = if lines.is_empty() { "no details".to_string() } else { lines.join("; ") };
    Some(LastRun { text, showing, helper_done, crashed })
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

    /// Whether a frame may be behind the desktop icons now; the record follows it.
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
    line.push(CRASHED.as_bytes());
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
            helper_done: false,
            crashed: true,
        }));
        assert!(last.unwrap().needs_restore());
        // one turned off before it ended
        running.showing(true);
        running.showing(false);
        std::mem::forget(running);
        let (running, last) = Running::begin(path.clone(), "run 4");
        assert_eq!(last, Some(LastRun { text: "run 3".into(), showing: false, helper_done: false, crashed: false }));
        drop(running);
        let (running, last) = Running::begin(path.clone(), "run 5");
        assert_eq!(last, None);
        drop(running);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn last_of(name: &str, lines: &[&str]) -> LastRun {
        let dir = std::env::temp_dir().join(format!("deepfield-unclean-{name}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(FILE);
        std::fs::write(&path, lines.join("\n")).unwrap();
        let last = read(&path).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        last
    }

    #[test]
    fn the_last_state_line_counts_and_the_helpers_note_settles_the_restore() {
        // the crash handler's state, written after the loop's, wins either way
        assert!(!last_of("a", &["run", SHOWING, "crashed", NOT_SHOWING]).showing);
        assert!(last_of("b", &["run", NOT_SHOWING, "crashed", SHOWING]).needs_restore());
        // the helper already set the picture again, or found nothing to do
        assert!(!last_of("c", &["run", SHOWING, "crashed", HELPER_RESTORED]).needs_restore());
        assert!(!last_of("d", &["run", SHOWING, HELPER_LEFT_ALONE]).needs_restore());
        // a helper that couldn't wait leaves it to the launch
        assert!(last_of("e", &["run", SHOWING, HELPER_COULDNT_WAIT]).needs_restore());
    }

    #[test]
    fn only_an_exception_line_makes_it_a_crash() {
        // power loss, `taskkill /F`, or the tray ending a stuck run: the record without one
        assert!(!last_of("f", &["run", SHOWING]).crashed);
        assert!(!last_of("g", &["run", HUNG_QUIT, SHOWING]).crashed);
        let mut out = [0u8; 64];
        let n = crash_line(0xC000_0005, &[], 0x10, 0, &mut out);
        let crash = String::from_utf8(out[..n].to_vec()).unwrap();
        assert!(last_of("h", &["run", SHOWING, crash.trim(), SHOWING]).crashed);
    }
}
