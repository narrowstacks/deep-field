//! The `deepfield` command: the same commands as the Mac's, parsed, listed and helped by the core
//! (deepfield_core::cli). Commands that change the wallpaper work on the settings files the
//! wallpaper watches, and what only the running process can do (pausing, fading into a change,
//! quitting) goes to it over `control`'s pipe. When it isn't running, changes are saved for its
//! next launch.
//!
//! The developer flags (`--snapshot`, `--benchmark` and the rest, in `capture`) still work as the
//! first argument.

pub mod keys;
pub mod render;
pub mod service;

pub use deepfield_core::cli::ParsedArgs;
use deepfield_core::cli::{route, Platform, Route};

pub fn version() -> &'static str {
    env!("DEEPFIELD_VERSION")
}

/// Runs the command line; returns the exit code.
pub fn run(args: &[String]) -> i32 {
    // the developer flags, as before the commands came
    if args.first().is_some_and(|a| a.starts_with("--") && a != "--help" && a != "--version") {
        return crate::run_dev(args);
    }
    let name = match route(args, Platform::Windows, version(), Some(crate::dev_usage())) {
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
        "install" => install(rest),
        "logs" => logs(rest),
        "lock-screen" => lock_screen(rest),
        _ => service::run(name, rest),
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

/// `deepfield lock-screen restore`: the picture the still replaced, put back. The wallpaper's own
/// worker writes lock-screen.json while it runs, so this waits up to 20 s for one that is quitting
/// (`deepfield quit` stops waiting after 5, and the uninstaller runs this right after it), then
/// refuses. Quitting itself leaves the still, since the setting stays on and the next launch would
/// set it again.
fn lock_screen(args: &[String]) -> Result<(), String> {
    let a = ParsedArgs::new(args, &[], &[])?;
    if a.positional.len() != 1 || a.positional[0] != "restore" {
        return Err("usage: deepfield lock-screen restore".into());
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while crate::app_state::wallpaper_running() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    if crate::app_state::wallpaper_running() {
        return Err("Deep Field is running: turn the lock screen switch off in Customize, which puts your picture \
                    back, or `deepfield quit` first"
            .into());
    }
    println!("{}", crate::lock_screen::restore_now(crate::lock_screen::WinRtLockScreen)?);
    if crate::config_store::ConfigStore::saved().lock_screen_still {
        println!("The lock screen switch is still on, so Deep Field sets the still again when it next starts.");
    }
    Ok(())
}

/// `deepfield install`: the folder this program is in, on the user's PATH.
fn install(args: &[String]) -> Result<(), String> {
    let a = ParsedArgs::new(args, &[], &["--remove"])?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("can't tell which folder this program is in")?.display().to_string();
    if a.has("--remove") {
        if crate::login::set_on_user_path(&dir, false)? {
            println!("Took {dir} off your PATH");
        } else {
            println!("{dir} wasn't on your PATH");
        }
        return Ok(());
    }
    if crate::login::set_on_user_path(&dir, true)? {
        println!("Added {dir} to your PATH; open a new terminal to use `deepfield` there.");
    } else {
        println!("{dir} is already on your PATH.");
    }
    if let Ok(deepfield_desktop::path_list::PathLength::Long(n)) = crate::login::user_path_length() {
        println!("note: your PATH is {n} characters. Past {} the Environment Variables window can't edit it and \
                  some tools cut it short when they save it; past {} Windows drops it altogether.",
                 deepfield_desktop::path_list::PATH_EDITABLE, deepfield_desktop::path_list::PATH_MAX);
    }
    if crate::login::sibling_exe("deepfield-wallpaper.exe").is_none() {
        println!("note: deepfield-wallpaper.exe isn't beside this program, so `deepfield launch` won't find it");
    }
    println!("Shell completion: `deepfield completion --help`");
    Ok(())
}
