//! The log both apps keep for bug reports: `deepfield.log` in the log folder
//! (`config_store::try_log_dir`), one line per message, with the time, level and process.
//!
//! Simple logging (the default) keeps errors, warnings and notable events (`Info`); verbose
//! logging adds `Debug` detail. A message whose level is off costs one atomic load: the macros
//! check it before formatting. The file is capped at `CAP` and rotated once into
//! `deepfield.1.log`, so the log never holds more than twice that. Each call site may log a few
//! lines in a burst and then one a minute, with a count of the skipped ones, so a message
//! repeated every frame can't fill the log.
//!
//! Before writing, a line has the home folder shortened to `~` and any latitude or longitude
//! value hidden (`scrub`); nothing should log a place, and this catches one that slips through.
//!
//! Several processes (the Windows wallpaper and its command line, say) can write the same file:
//! each line is opened, appended and closed on its own, so lines from two processes interleave
//! whole.

use std::collections::HashMap;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Level {
    Error = 1,
    Warn = 2,
    /// a notable event: the app started, the GPU it renders on, a recovery
    Info = 3,
    /// detail for verbose logging
    Debug = 4,
}

impl Level {
    /// From the number the C interface passes (1 error to 4 debug).
    pub fn from_raw(n: i32) -> Option<Level> {
        [Level::Error, Level::Warn, Level::Info, Level::Debug].into_iter().find(|l| *l as i32 == n)
    }

    pub fn tag(self) -> &'static str {
        match self {
            Level::Error => "ERROR",
            Level::Warn => "WARN",
            Level::Info => "INFO",
            Level::Debug => "DEBUG",
        }
    }
}

/// The current log and the one before it.
pub const FILE: &str = "deepfield.log";
pub const OLD_FILE: &str = "deepfield.1.log";
/// Past this many bytes the file is rotated. A day of simple logging is a few kilobytes.
pub const CAP: u64 = 1 << 20;
/// A longer message is cut here (a panic message holding a whole config, say).
const MAX_MESSAGE: usize = 2000;

static MAX_LEVEL: AtomicU8 = AtomicU8::new(Level::Info as u8);

/// Whether messages at `level` are kept: the macros skip formatting the rest.
pub fn enabled(level: Level) -> bool {
    level as u8 <= MAX_LEVEL.load(Ordering::Relaxed)
}

/// Verbose logging keeps `Debug` lines too.
pub fn set_verbose(on: bool) {
    MAX_LEVEL.store(if on { Level::Debug } else { Level::Info } as u8, Ordering::Relaxed);
}

pub fn verbose() -> bool {
    enabled(Level::Debug)
}

/// A few lines in a burst from one call site, then one a minute.
const BURST: f64 = 5.0;
const SECONDS_PER_LINE: f64 = 60.0;
/// Past this many call sites, new ones share one allowance; a bug can only add so many.
const MAX_SITES: usize = 256;

struct Site {
    allowance: f64,
    at: f64,
    skipped: u64,
}

/// Per call site rate limiting, on a clock in seconds passed in (so tests can step it).
#[derive(Default)]
pub struct Limiter {
    sites: HashMap<String, Site>,
}

impl Limiter {
    /// None to skip the line; otherwise how many lines from `key` were skipped since the last one
    /// written, for the line to say so.
    pub fn admit(&mut self, key: &str, now: f64) -> Option<u64> {
        let key = if self.sites.contains_key(key) || self.sites.len() < MAX_SITES { key } else { "(other)" };
        let s = self.sites.entry(key.to_string()).or_insert(Site { allowance: BURST, at: now, skipped: 0 });
        s.allowance = (s.allowance + (now - s.at).max(0.0) / SECONDS_PER_LINE).min(BURST);
        s.at = now;
        if s.allowance >= 1.0 {
            s.allowance -= 1.0;
            Some(std::mem::take(&mut s.skipped))
        } else {
            s.skipped += 1;
            None
        }
    }
}

/// Where lines go and how they're written. The process has one, behind `write`; tests make
/// their own.
pub struct Log {
    /// the folder holding `FILE`, or None for stderr only (before `start`)
    pub dir: Option<PathBuf>,
    /// names the process in each line: "app" on the Mac, "wallpaper", "settings"
    pub process: String,
    /// also print each line to stderr as `deepfield: message`, as the code did before the log
    pub echo: bool,
    pub cap: u64,
    /// shortened to `~`
    pub home: Option<String>,
    /// None writes every line (tests)
    pub limiter: Option<Limiter>,
}

impl Log {
    pub fn new(dir: Option<PathBuf>, process: &str, echo: bool, home: Option<String>) -> Log {
        Log { dir, process: process.to_string(), echo, cap: CAP, home, limiter: Some(Limiter::default()) }
    }

    /// Writes one message from call site `key`, at `wall` time, `now` seconds on a monotonic clock.
    pub fn write(&mut self, level: Level, key: &str, message: &str, wall: SystemTime, now: f64) -> io::Result<()> {
        let skipped = match &mut self.limiter {
            Some(l) => match l.admit(key, now) {
                Some(n) => n,
                None => return Ok(()),
            },
            None => 0,
        };
        let mut text = scrub(message, self.home.as_deref()).replace("\r\n", " | ").replace(['\n', '\r'], " | ");
        if text.len() > MAX_MESSAGE {
            let mut end = MAX_MESSAGE;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            text.truncate(end);
            text.push_str("...");
        }
        if skipped > 0 {
            text.push_str(&format!(" ({skipped} more like this not logged)"));
        }
        if self.echo {
            eprintln!("deepfield: {text}");
        }
        let Some(dir) = &self.dir else { return Ok(()) };
        let line = format!("{} {:<5} [{}] {text}\n", timestamp(wall), level.tag(), self.process);
        append(dir, &line, self.cap)
    }
}

/// Appends `line` to `FILE` in `dir`, first moving a file that would pass `cap` to `OLD_FILE`
/// (replacing the one there).
fn append(dir: &Path, line: &str, cap: u64) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let path = dir.join(FILE);
    let len = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    if len > 0 && len + line.len() as u64 > cap {
        // another process may have rotated it a moment ago; then this one's file is new and small
        let _ = fs::rename(&path, dir.join(OLD_FILE));
    }
    let mut f = OpenOptions::new().create(true).append(true).open(&path)?;
    f.write_all(line.as_bytes())
}

/// UTC, to the millisecond: `2026-11-30T14:03:22.123Z`.
pub fn timestamp(t: SystemTime) -> String {
    let ms = t.duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    let (days, ms_of_day) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000));
    let (y, m, d) = crate::schedule::civil_from_days(days);
    let s = ms_of_day / 1000;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z", s / 3600, s / 60 % 60, s % 60, ms_of_day % 1000)
}

/// `text` with the home folder shown as `~` and latitude and longitude values hidden.
pub fn scrub(text: &str, home: Option<&str>) -> String {
    let mut s = text.to_string();
    if let Some(home) = home.map(|h| h.trim_end_matches(['/', '\\'])).filter(|h| h.len() > 1) {
        // Windows paths turn up with either slash
        for h in [home.to_string(), home.replace('\\', "/"), home.replace('/', "\\")] {
            s = replace_path(&s, &h);
        }
    }
    hide_place(&s)
}

/// Each `prefix` that's a whole path component (not `/Users/al` in `/Users/alex`) as `~`.
fn replace_path(text: &str, prefix: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(prefix) {
        let after = &rest[i + prefix.len()..];
        let whole = after.chars().next().is_none_or(|c| !(c.is_alphanumeric() || "_-.".contains(c)));
        out.push_str(&rest[..i]);
        out.push_str(if whole { "~" } else { prefix });
        rest = after;
    }
    out.push_str(rest);
    out
}

/// The names a place is written under: the config's JSON keys and Rust fields, and plain words.
const PLACE_KEYS: [&str; 6] = ["homeLatitude", "homeLongitude", "home_latitude", "home_longitude", "latitude", "longitude"];

/// A number after one of `PLACE_KEYS` (`"homeLatitude": 51.5`, `latitude=51.5`) as `hidden`.
fn hide_place(text: &str) -> String {
    let mut s = text.to_string();
    for key in PLACE_KEYS {
        let mut from = 0;
        while let Some(i) = s[from..].find(key).map(|i| i + from) {
            let mut j = i + key.len();
            let b = s.as_bytes();
            // a closing quote, then `:` or `=`, with spaces around
            if b.get(j) == Some(&b'"') {
                j += 1;
            }
            while b.get(j) == Some(&b' ') {
                j += 1;
            }
            if matches!(b.get(j), Some(b':') | Some(b'=')) {
                j += 1;
                while b.get(j) == Some(&b' ') {
                    j += 1;
                }
                let start = j;
                while b.get(j).is_some_and(|c| c.is_ascii_digit() || b"+-.eE".contains(c)) {
                    j += 1;
                }
                if s[start..j].bytes().any(|c| c.is_ascii_digit()) {
                    s.replace_range(start..j, "hidden");
                    j = start + "hidden".len();
                }
            }
            from = j.max(i + 1);
        }
    }
    s
}

fn home_from_env() -> Option<String> {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var(name).ok().filter(|h| !h.is_empty())
}

fn global() -> &'static Mutex<Log> {
    static LOG: OnceLock<Mutex<Log>> = OnceLock::new();
    LOG.get_or_init(|| Mutex::new(Log::new(None, "deepfield", true, home_from_env())))
}

/// Seconds since the first line, for the rate limit.
fn clock() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

thread_local! {
    /// Set while this thread writes a line, so a panic inside the writer, logged by a panic
    /// hook, doesn't wait on the lock it holds.
    static WRITING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Starts writing the log file in the platform's log folder (`config_store::try_log_dir`) as
/// `process`, `echo` keeping the stderr lines too. Until this runs, messages only go to stderr,
/// so the command line and developer flags don't add to someone's log. Returns the file.
pub fn start(process: &str, echo: bool) -> Result<PathBuf, String> {
    start_in(crate::config_store::try_log_dir()?, process, echo)
}

/// `start` with the folder given.
pub fn start_in(dir: PathBuf, process: &str, echo: bool) -> Result<PathBuf, String> {
    fs::create_dir_all(&dir).map_err(|e| format!("can't make the log folder {}: {e}", dir.display()))?;
    let mut log = global().lock().unwrap_or_else(|e| e.into_inner());
    log.dir = Some(dir.clone());
    log.process = process.to_string();
    log.echo = echo;
    Ok(dir.join(FILE))
}

/// The file being written, once `start` has run.
pub fn path() -> Option<PathBuf> {
    global().lock().unwrap_or_else(|e| e.into_inner()).dir.as_ref().map(|d| d.join(FILE))
}

/// The home folder as lines show it (for others to scrub their text the same way).
pub fn home() -> Option<String> {
    global().lock().unwrap_or_else(|e| e.into_inner()).home.clone()
}

/// Writes a message from call site `key` if its level is on. The macros (`log_warn!` and the
/// rest) call this with their file and line as the key.
pub fn write(level: Level, key: &str, args: fmt::Arguments) {
    if !enabled(level) {
        return;
    }
    let message = match args.as_str() {
        Some(s) => s.to_string(),
        None => args.to_string(),
    };
    write_str(level, key, &message);
}

/// `write` for text already made.
pub fn write_str(level: Level, key: &str, message: &str) {
    if !enabled(level) || WRITING.with(|w| w.replace(true)) {
        return;
    }
    {
        let mut log = global().lock().unwrap_or_else(|e| e.into_inner());
        // a failed write (a full disk, a folder taken away) has nowhere better to be reported
        let _ = log.write(level, key, message, SystemTime::now(), clock());
    }
    WRITING.with(|w| w.set(false));
}

#[macro_export]
macro_rules! log_at {
    ($level:expr, $($arg:tt)+) => {{
        let level = $level;
        if $crate::log::enabled(level) {
            $crate::log::write(level, concat!(file!(), ":", line!()), format_args!($($arg)+));
        }
    }};
}

/// Something failed that the user would notice.
#[macro_export]
macro_rules! log_error {
    ($($arg:tt)+) => { $crate::log_at!($crate::log::Level::Error, $($arg)+) };
}

/// Something went wrong and was worked around.
#[macro_export]
macro_rules! log_warn {
    ($($arg:tt)+) => { $crate::log_at!($crate::log::Level::Warn, $($arg)+) };
}

/// A notable event, kept in the simple log.
#[macro_export]
macro_rules! log_info {
    ($($arg:tt)+) => { $crate::log_at!($crate::log::Level::Info, $($arg)+) };
}

/// Detail, kept only with verbose logging on.
#[macro_export]
macro_rules! log_debug {
    ($($arg:tt)+) => { $crate::log_at!($crate::log::Level::Debug, $($arg)+) };
}

/// Whether a line of the file is verbose detail, which the simple view leaves out.
pub fn is_detail(line: &str) -> bool {
    line.split_whitespace().nth(1) == Some(Level::Debug.tag())
}

/// The last `max` lines of the log in `dir` (the rotated file first), without `Debug` lines
/// unless `detail`. Empty when nothing has been logged.
pub fn recent(dir: &Path, max: usize, detail: bool) -> Vec<String> {
    let mut lines = Vec::new();
    for name in [OLD_FILE, FILE] {
        if let Ok(bytes) = fs::read(dir.join(name)) {
            let text = String::from_utf8_lossy(&bytes);
            lines.extend(text.lines().filter(|l| detail || !is_detail(l)).map(str::to_string));
        }
    }
    let skip = lines.len().saturating_sub(max);
    lines.split_off(skip)
}

/// Reads lines added to the log after it was made, across a rotation (`deepfield logs --follow`).
pub struct Follower {
    dir: PathBuf,
    at: u64,
    /// the file's first line, which changes when it's rotated
    head: Option<String>,
    partial: String,
}

fn first_line(path: &Path) -> Option<String> {
    let mut buf = [0u8; 256];
    let n = fs::File::open(path).and_then(|mut f| f.read(&mut buf)).ok()?;
    let text = String::from_utf8_lossy(&buf[..n]);
    text.find('\n').map(|i| text[..i].to_string())
}

/// The bytes of `path` from `at` on.
fn read_from(path: &Path, at: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    if let Ok(mut f) = fs::File::open(path) {
        if f.seek(SeekFrom::Start(at)).is_ok() {
            let _ = f.read_to_end(&mut bytes);
        }
    }
    bytes
}

impl Follower {
    /// From the file's current end.
    pub fn new(dir: &Path) -> Follower {
        let path = dir.join(FILE);
        let at = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        Follower { dir: dir.to_path_buf(), at, head: first_line(&path), partial: String::new() }
    }

    /// The whole lines added since the last call. When the file was rotated meanwhile, the rest
    /// of the old one comes first, then the new one from its start.
    pub fn poll(&mut self) -> Vec<String> {
        let path = self.dir.join(FILE);
        let head = first_line(&path);
        let mut bytes = Vec::new();
        if self.head.is_some() && head != self.head {
            bytes = read_from(&self.dir.join(OLD_FILE), self.at);
            self.at = 0;
        }
        self.head = head;
        let new = read_from(&path, self.at);
        self.at += new.len() as u64;
        bytes.extend(new);
        self.partial.push_str(&String::from_utf8_lossy(&bytes));
        let Some(end) = self.partial.rfind('\n') else { return Vec::new() };
        let done: String = self.partial.drain(..=end).collect();
        done.lines().map(str::to_string).collect()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("deepfield-log-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    #[test]
    fn lines_have_the_time_level_and_process() {
        let dir = temp("format");
        let mut log = Log::new(Some(dir.clone()), "wallpaper", false, None);
        log.write(Level::Warn, "a", "two\nlines", at(1_764_511_402), 0.0).unwrap();
        let text = fs::read_to_string(dir.join(FILE)).unwrap();
        assert_eq!(text, "2025-11-30T14:03:22.000Z WARN  [wallpaper] two | lines\n");
        assert_eq!(timestamp(UNIX_EPOCH + Duration::from_millis(86_400_000 * 366 + 61_005)), "1971-01-02T00:01:01.005Z");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_file_rotates_once_at_its_cap() {
        let dir = temp("rotate");
        let mut log = Log::new(Some(dir.clone()), "t", false, None);
        log.cap = 1000;
        log.limiter = None;
        for i in 0..200 {
            log.write(Level::Info, "a", &format!("line {i:03}"), at(0), 0.0).unwrap();
        }
        let size = |n: &str| fs::metadata(dir.join(n)).unwrap().len();
        assert!(size(FILE) <= 1000 && size(OLD_FILE) <= 1000, "{} {}", size(FILE), size(OLD_FILE));
        let mut names: Vec<_> = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        assert_eq!(names, [OLD_FILE, FILE], "only the two files");
        // the newest lines survive, in order, across both files
        let lines = recent(&dir, 1000, true);
        assert!(lines.last().unwrap().ends_with("line 199"));
        let numbers: Vec<u32> = lines.iter().map(|l| l.rsplit(' ').next().unwrap().parse().unwrap()).collect();
        assert!(numbers.windows(2).all(|w| w[1] == w[0] + 1), "{numbers:?}");
        assert_eq!(recent(&dir, 3, true).len(), 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn levels_filter_what_is_kept_and_shown() {
        // the global level, set and put back here only
        set_verbose(false);
        assert!(enabled(Level::Error) && enabled(Level::Warn) && enabled(Level::Info) && !enabled(Level::Debug));
        let mut formatted = false;
        log_debug!("{}", {
            formatted = true;
            1
        });
        assert!(!formatted, "a message whose level is off isn't formatted");
        set_verbose(true);
        assert!(enabled(Level::Debug) && verbose());
        set_verbose(false);
        assert_eq!(Level::from_raw(2), Some(Level::Warn));
        assert_eq!(Level::from_raw(9), None);

        let dir = temp("levels");
        let mut log = Log::new(Some(dir.clone()), "t", false, None);
        log.write(Level::Info, "a", "started", at(0), 0.0).unwrap();
        log.write(Level::Debug, "b", "baked in 3 ms", at(0), 0.0).unwrap();
        log.write(Level::Error, "c", "failed", at(0), 0.0).unwrap();
        let simple = recent(&dir, 10, false);
        assert_eq!(simple.len(), 2);
        assert!(simple.iter().all(|l| !l.contains("baked")));
        assert_eq!(recent(&dir, 10, true).len(), 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn home_folders_and_places_are_scrubbed() {
        let home = Some("/Users/alex");
        assert_eq!(scrub("saved /Users/alex/Pictures/a.png", home), "saved ~/Pictures/a.png");
        assert_eq!(scrub("/Users/alexandra/x and /Users/alex", home), "/Users/alexandra/x and ~");
        let win = Some("C:\\Users\\Alex");
        assert_eq!(scrub("C:\\Users\\Alex\\AppData\\Local and C:/Users/Alex/x", win), "~\\AppData\\Local and ~/x");
        assert_eq!(scrub(r#"{"homeLatitude":51.5,"homeLongitude": -0.12,"bloom":1}"#, None),
                   r#"{"homeLatitude":hidden,"homeLongitude": hidden,"bloom":1}"#);
        assert_eq!(scrub("home_latitude: -33.9, home_longitude: 151.2", None), "home_latitude: hidden, home_longitude: hidden");
        assert_eq!(scrub("latitude=1e1 longitude", None), "latitude=hidden longitude");
        assert_eq!(scrub("homeFromDevice: true", None), "homeFromDevice: true");

        let dir = temp("scrub");
        let mut log = Log::new(Some(dir.clone()), "t", false, home.map(String::from));
        log.write(Level::Warn, "a", "can't read /Users/alex/x.json (latitude 5)", at(0), 0.0).unwrap();
        assert!(fs::read_to_string(dir.join(FILE)).unwrap().ends_with("can't read ~/x.json (latitude 5)\n"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_repeating_message_is_rate_limited_and_counted() {
        let mut l = Limiter::default();
        let first: Vec<_> = (0..20).map(|_| l.admit("frame", 0.0)).collect();
        assert_eq!(first.iter().filter(|a| a.is_some()).count(), 5, "a burst of five");
        assert_eq!(l.admit("frame", 30.0), None, "half a minute isn't enough");
        assert_eq!(l.admit("frame", 60.0), Some(16), "a minute later: one, with the 16 skipped");
        assert_eq!(l.admit("other site", 60.0), Some(0), "each site has its own allowance");
        // the allowance refills only up to the burst
        let n = (0..20).filter(|_| l.admit("frame", 100_000.0).is_some()).count();
        assert_eq!(n, 5);
        // new sites past the limit share one allowance
        let mut l = Limiter::default();
        for i in 0..MAX_SITES {
            l.admit(&format!("site {i}"), 0.0);
        }
        let extra = (0..10).filter(|i| l.admit(&format!("new {i}"), 0.0).is_some()).count();
        assert_eq!(extra, 5);

        let dir = temp("limit");
        let mut log = Log::new(Some(dir.clone()), "t", false, None);
        for i in 0..100 {
            log.write(Level::Warn, "frame", "GPU error", at(0), i as f64 * 0.01).unwrap();
        }
        log.write(Level::Warn, "frame", "GPU error", at(0), 61.0).unwrap();
        let lines = recent(&dir, 100, true);
        assert_eq!(lines.len(), 6);
        assert!(lines[5].ends_with("GPU error (95 more like this not logged)"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn long_messages_are_cut() {
        let dir = temp("long");
        let mut log = Log::new(Some(dir.clone()), "t", false, None);
        log.write(Level::Error, "a", &"é".repeat(5000), at(0), 0.0).unwrap();
        let line = fs::read_to_string(dir.join(FILE)).unwrap();
        assert!(line.len() < MAX_MESSAGE + 100 && line.ends_with("...\n"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn threads_and_processes_write_whole_lines() {
        let dir = temp("threads");
        // two writers on one file, as two processes would be
        let logs: Vec<_> = (0..2)
            .map(|p| {
                let mut log = Log::new(Some(dir.clone()), &format!("p{p}"), false, None);
                log.limiter = None;
                log.cap = 8000;
                std::sync::Arc::new(Mutex::new(log))
            })
            .collect();
        let threads: Vec<_> = (0..8)
            .map(|t| {
                let log = logs[t % 2].clone();
                std::thread::spawn(move || {
                    for i in 0..100 {
                        log.lock().unwrap().write(Level::Info, "a", &format!("thread {t} line {i}"), at(0), 0.0).unwrap();
                    }
                })
            })
            .collect();
        threads.into_iter().for_each(|t| t.join().unwrap());
        let lines = recent(&dir, 10_000, true);
        assert!(!lines.is_empty());
        for l in &lines {
            let words: Vec<&str> = l.split_whitespace().collect();
            assert!(words.len() == 7 && words[3] == "thread" && words[5] == "line", "{l}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn following_reads_new_lines_across_a_rotation() {
        let dir = temp("follow");
        let mut log = Log::new(Some(dir.clone()), "t", false, None);
        log.limiter = None;
        log.cap = 600;
        log.write(Level::Info, "a", "before", at(0), 0.0).unwrap();
        let mut f = Follower::new(&dir);
        assert!(f.poll().is_empty(), "starts at the end");
        log.write(Level::Info, "a", "one", at(0), 0.0).unwrap();
        // half a line isn't read yet
        OpenOptions::new().append(true).open(dir.join(FILE)).unwrap().write_all(b"partial").unwrap();
        let got = f.poll();
        assert_eq!(got.len(), 1);
        assert!(got[0].ends_with("one"));
        OpenOptions::new().append(true).open(dir.join(FILE)).unwrap().write_all(b" end\n").unwrap();
        assert_eq!(f.poll(), ["partial end"]);
        for i in 0..10 {
            log.write(Level::Info, "a", &format!("after rotation {i}"), at(0), 0.0).unwrap();
        }
        assert!(fs::metadata(dir.join(OLD_FILE)).is_ok(), "rotated once");
        // every line since the last look, though the first went to the rotated file meanwhile
        let got = f.poll();
        assert_eq!(got.len(), 10, "{got:?}");
        assert!(got.iter().enumerate().all(|(i, l)| l.ends_with(&format!("after rotation {i}"))), "{got:?}");
        let _ = fs::remove_dir_all(&dir);
    }
}
