//! `deepfield logs`: the recent log, for a bug report (`crate::log`). It reads the file the app
//! writes, so it works whether or not the app is running.

use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use super::{ParsedArgs, Platform};
use crate::config::WallpaperConfig;
use crate::{diagnostics, log};

/// How many lines it prints.
const LINES: usize = 200;

pub fn usage(p: Platform) -> String {
    let menu = match p {
        Platform::Mac => "\nVerbose Logging is in the menu bar menu, under Troubleshooting.",
        Platform::Windows => "\nVerbose Logging is in the tray menu, under Troubleshooting.",
        Platform::Linux => "",
    };
    format!("\
deepfield logs [--verbose] [--follow] [--path] [--with-settings]

Prints the last {LINES} lines of the log, to paste into a bug report. The log keeps errors,
warnings and notable events; while Verbose Logging is on it also keeps detail, which
--verbose shows.{menu}

  --follow         keep printing lines as they're logged
  --path           print where the log file is
  --with-settings  add every setting

The log shows your home folder as ~ and never holds your location; --with-settings leaves out
Live Earth's place too.")
}

pub struct Host<'a> {
    /// the log folder, or why there is none
    pub dir: Result<PathBuf, String>,
    pub home: Option<&'a str>,
    /// the saved settings, for --with-settings
    pub config: &'a dyn Fn() -> Option<WallpaperConfig>,
}

/// Runs the command, writing to `out` and `err`; with --follow it keeps going while `keep_on`
/// says so, checking for new lines every `interval`.
pub fn run(args: &[String], host: &Host, out: &mut dyn Write, err: &mut dyn Write, keep_on: &mut dyn FnMut() -> bool,
           interval: Duration) -> Result<(), String> {
    let a = ParsedArgs::new(args, &[], &["--verbose", "--follow", "--path", "--with-settings"])?;
    if let Some(extra) = a.positional.first() {
        return Err(format!("logs takes no arguments, got \u{201C}{extra}\u{201D}"));
    }
    let dir = host.dir.clone()?;
    let io = |e: std::io::Error| e.to_string();
    if a.has("--path") {
        writeln!(out, "{}", dir.join(log::FILE).display()).map_err(io)?;
        return Ok(());
    }
    let detail = a.has("--verbose");
    let lines = log::recent(&dir, LINES, detail);
    if lines.is_empty() && !dir.join(log::FILE).exists() {
        writeln!(err, "Nothing logged yet ({} doesn't exist).", log::scrub(&dir.join(log::FILE).display().to_string(), host.home))
            .map_err(io)?;
    }
    for l in &lines {
        writeln!(out, "{}", log::scrub(l, host.home)).map_err(io)?;
    }
    if a.has("--with-settings") {
        match (host.config)() {
            Some(c) => writeln!(out, "\nSettings (without Live Earth's place):\n{}", log::scrub(&diagnostics::settings_json(&c), host.home)),
            None => writeln!(err, "The settings couldn't be read."),
        }
        .map_err(io)?;
    }
    if a.has("--follow") {
        let mut f = log::Follower::new(&dir);
        out.flush().map_err(io)?;
        while keep_on() {
            std::thread::sleep(interval);
            for l in f.poll().into_iter().filter(|l| detail || !log::is_detail(l)) {
                writeln!(out, "{}", log::scrub(&l, host.home)).map_err(io)?;
            }
            out.flush().map_err(io)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::log::{Level, Log};

    fn args(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    struct Ran {
        out: String,
        err: String,
        result: Result<(), String>,
    }

    fn run_in(dir: &std::path::Path, list: &[&str], mut keep_on: impl FnMut() -> bool) -> Ran {
        let config = || {
            let mut c = WallpaperConfig::default();
            c.home_latitude = 12.345;
            Some(c)
        };
        let host = Host { dir: Ok(dir.to_path_buf()), home: Some("/Users/alex"), config: &config };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let result = run(&args(list), &host, &mut out, &mut err, &mut keep_on, Duration::from_millis(1));
        Ran { out: String::from_utf8(out).unwrap(), err: String::from_utf8(err).unwrap(), result }
    }

    #[test]
    fn prints_the_log_simple_or_verbose() {
        let dir = std::env::temp_dir().join(format!("deepfield-cli-logs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let r = run_in(&dir, &[], || false);
        assert!(r.out.is_empty() && r.err.starts_with("Nothing logged yet") && r.result.is_ok(), "{}", r.err);

        let mut l = Log::new(Some(dir.clone()), "app", false, None);
        l.write(Level::Info, "a", "started", SystemTime::now(), 0.0).unwrap();
        l.write(Level::Debug, "b", "baked in 3 ms", SystemTime::now(), 0.0).unwrap();
        // written by another process before scrubbing existed, say
        std::fs::OpenOptions::new().append(true).open(dir.join(log::FILE)).unwrap()
            .write_all(b"2026-01-01T00:00:00.000Z WARN  [cli] can't read /Users/alex/a.json\n").unwrap();
        let r = run_in(&dir, &[], || false);
        assert_eq!(r.out.lines().count(), 2, "{}", r.out);
        assert!(r.out.contains("started") && !r.out.contains("baked") && r.out.contains("can't read ~/a.json"));
        let r = run_in(&dir, &["--verbose"], || false);
        assert_eq!(r.out.lines().count(), 3);

        let r = run_in(&dir, &["--path"], || false);
        assert_eq!(r.out.trim_end(), dir.join("deepfield.log").display().to_string());

        let r = run_in(&dir, &["--with-settings"], || false);
        assert!(r.out.contains("Settings (without Live Earth's place):\n{") && r.out.contains("\"bloom\""), "{}", r.out);
        assert!(!r.out.contains("12.345") && !r.out.contains("homeLatitude"));

        // --follow prints what's logged after it starts, until stopped
        let mut polls = 0;
        let r = run_in(&dir, &["--follow"], || {
            polls += 1;
            if polls == 2 {
                let mut l = Log::new(Some(dir.clone()), "app", false, None);
                l.write(Level::Warn, "c", "new line", SystemTime::now(), 0.0).unwrap();
                l.write(Level::Debug, "d", "new detail", SystemTime::now(), 0.0).unwrap();
            }
            polls < 4
        });
        assert!(r.out.ends_with("new line\n") && !r.out.contains("new detail"), "{}", r.out);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bad_arguments_and_no_folder() {
        let dir = std::env::temp_dir();
        assert_eq!(run_in(&dir, &["--nope"], || false).result.unwrap_err(),
                   "unknown option --nope (this command takes --follow, --path, --verbose, --with-settings)");
        assert!(run_in(&dir, &["extra"], || false).result.unwrap_err().starts_with("logs takes no arguments"));
        let none = || None;
        let host = Host { dir: Err("no log folder: HOME isn't set to a folder".into()), home: None, config: &none };
        let r = run(&[], &host, &mut Vec::new(), &mut Vec::new(), &mut || false, Duration::ZERO);
        assert_eq!(r.unwrap_err(), "no log folder: HOME isn't set to a folder");
    }
}
