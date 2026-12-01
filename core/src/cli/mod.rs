//! The `deepfield` command line both apps share (the Mac through ffi/src/cli.rs): its argument
//! parser, the command table and help, and the shell completion scripts. Where the apps differ
//! (PowerShell, how `install` works, which file formats `render` writes), the text is chosen by
//! `Platform`; what only the app can do (talking to the running app, starting it, encoding
//! video) stays in each app.

pub mod args;
pub mod commands;
pub mod completions;
pub mod logs;
pub mod render;
pub mod service;

use std::path::{Path, PathBuf};

pub use args::ParsedArgs;
pub use commands::{route, Route};

/// A path from the command line, relative to the folder it was run in, with `~` for the home
/// folder. The Mac's follows Foundation's path rules (repeated and trailing slashes dropped), so
/// the paths it prints stay as they were; Windows also takes `~\`; Linux takes `/` only and
/// leaves the path as given.
pub fn resolve(path: &str, cwd: &Path, home: &Path, p: Platform) -> PathBuf {
    let seps: &[char] = if p == Platform::Windows { &['/', '\\'] } else { &['/'] };
    let expanded = match path.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(seps) => home.join(rest.trim_start_matches(seps)),
        _ => PathBuf::from(path),
    };
    let joined = if expanded.is_absolute() { expanded } else { cwd.join(expanded) };
    if p != Platform::Mac {
        return joined;
    }
    let text = joined.to_string_lossy();
    let mut tidy = String::with_capacity(text.len());
    for c in text.chars() {
        if !(c == '/' && tidy.ends_with('/')) {
            tidy.push(c);
        }
    }
    if tidy.len() > 1 && tidy.ends_with('/') {
        tidy.pop();
    }
    PathBuf::from(tidy)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Platform {
    Mac,
    Windows,
    /// Plain Unix paths, as on the Mac but without Foundation's path tidying. The Linux app isn't
    /// built yet, so its help says what's unsupported; the formats are those the planned
    /// `image` crate (stills) and system `ffmpeg` (video) can write.
    Linux,
}

/// What a command prints and its exit status.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Output {
    pub out: String,
    pub err: String,
    pub code: i32,
}

impl Output {
    pub fn print(&mut self, s: &str) {
        self.out += s;
        self.out.push('\n');
    }

    pub fn warn(&mut self, s: &str) {
        self.err += s;
        self.err.push('\n');
    }

    /// An error message, with the command's name in front, and exit status 1.
    pub fn fail(&mut self, s: &str) {
        self.err += &format!("deepfield: {s}\n");
        self.code = 1;
    }

    /// `r`'s error, if it has one, as `fail` prints it.
    pub fn result(mut self, r: Result<(), String>) -> Output {
        if let Err(e) = r {
            self.fail(&e);
        }
        self
    }
}
