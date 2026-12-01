//! The `deepfield` command line both apps share (the Mac through ffi/src/cli.rs): its argument
//! parser, the command table and help, and the shell completion scripts. Where the apps differ
//! (PowerShell, how `install` works, which file formats `render` writes), the text is chosen by
//! `Platform`; what only the app can do (talking to the running app, starting it, encoding
//! video) stays in each app.

pub mod args;
pub mod commands;
pub mod completions;

pub use args::ParsedArgs;
pub use commands::{route, Route};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Platform {
    Mac,
    Windows,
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
