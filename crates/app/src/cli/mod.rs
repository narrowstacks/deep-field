//! The `deepfield` command: the same commands as the Mac's, parsed, listed and helped by the core
//! (deepfield_core::cli). Commands that change the wallpaper work on the settings files the
//! wallpaper watches, and what only the running process can do (pausing, fading into a change,
//! quitting) goes to it over the host's pipe or socket. When it isn't running, changes are saved
//! for its next launch. The platform's own commands (`install`, Windows' `lock-screen`) are the
//! host's.
//!
//! The developer flags (`--snapshot`, `--benchmark` and the rest, in `capture`) still work as the
//! first argument.

pub mod keys;
pub mod render;
pub mod service;

pub use deepfield_core::cli::ParsedArgs;
use deepfield_core::cli::{route, Route};

pub fn version() -> &'static str {
    deepfield_desktop::version()
}

/// Runs the command line; returns the exit code.
pub fn run(args: &[String]) -> i32 {
    // the developer flags, as before the commands came
    if args.first().is_some_and(|a| a.starts_with("--") && a != "--help" && a != "--version") {
        return crate::run_dev(args);
    }
    let host = crate::host();
    let name = match route(args, host.platform(), version(), Some(crate::dev_usage())) {
        Route::Done(o) => {
            print!("{}", o.out);
            eprint!("{}", o.err);
            return o.code;
        }
        Route::Run { name, .. } => name,
    };
    let rest = &args[1..];
    let result = match name {
        "render" => render::run(rest),
        "logs" => logs(rest),
        _ => host.run_command(name, rest).unwrap_or_else(|| service::run(name, rest)),
    };
    match result {
        Ok(()) => 0,
        Err(e) => {
            // empty when the core printed the message itself
            if !e.is_empty() {
                eprintln!("deepfield: {e}");
            }
            1
        }
    }
}

/// `deepfield logs`: the log the wallpaper writes (`deepfield_core::cli::logs`).
fn logs(args: &[String]) -> Result<(), String> {
    let config = || Some(crate::config_store::ConfigStore::saved());
    let home = crate::log::home();
    let host = deepfield_core::cli::logs::Host { dir: crate::config_store::try_log_dir(), home: home.as_deref(), config: &config };
    let (mut out, mut err) = (std::io::stdout(), std::io::stderr());
    deepfield_core::cli::logs::run(args, &host, &mut out, &mut err, &mut || true, std::time::Duration::from_millis(500))
}
