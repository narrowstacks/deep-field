//! The `deepfield` command (CLI/CLI.swift): the same commands as the Mac's. Commands that change
//! the wallpaper work on the settings files the wallpaper watches, and what only the running
//! process can do (pausing, fading into a change, quitting) goes to it over `control`'s pipe.
//! When it isn't running, changes are saved for its next launch.
//!
//! The developer flags (`--snapshot`, `--benchmark` and the rest, in `capture`) still work as the
//! first argument.

pub mod completions;
pub mod keys;
pub mod render;
pub mod service;

use std::collections::{HashMap, HashSet};

pub struct Command {
    pub name: &'static str,
    pub summary: &'static str,
    pub usage: &'static str,
}

pub const COMMANDS: &[Command] = &[
    Command { name: "status", summary: "What's showing, and whether Deep Field is running", usage: "deepfield status [--json]" },
    Command { name: "scene", summary: "Show the current scene, or switch to one", usage: "\
deepfield scene [NAME|random] [KEY=VALUE...] [--preset NAME] [--fade SECONDS] [--style STYLE]

Switches the wallpaper to a scene with the settings it had last, plus any changes given.
NAME is an id or title from `deepfield scenes` (\"ringedPlanet\", \"ringed planet\").
  deepfield scene galaxy galaxyType=barred darkMatter=false
  deepfield scene random --fade 4 --style warp" },
    Command { name: "scenes", summary: "List the scenes (* marks the current one)", usage: "deepfield scenes [--names|--json]" },
    Command { name: "get", summary: "Print settings", usage: "\
deepfield get [KEY...] [--json]

With no keys, prints every setting as JSON. One key prints just its value (colors as hex),
so it works in scripts: $bloom = deepfield get bloom" },
    Command { name: "set", summary: "Change settings of the current wallpaper", usage: "\
deepfield set KEY=VALUE... [--preset NAME] [--fade SECONDS] [--style STYLE]

Keys are the saved settings' names; `deepfield keys` lists the current scene's and
`deepfield keys --all` every one. Numbers, true/false (or on/off), hex colors and choices:
  deepfield set bloom=0.6 pixelSize=4 dither=blueNoise
  deepfield set palette.core=#ffd27a diskSpeed=1.5
tilt is the current scene's own; with scene=NAME in the same command, before or after it, the
new scene's." },
    Command { name: "keys", summary: "List settings with their values and types", usage: "\
deepfield keys [--scene NAME] [--all] [--names] [--json]

Without --all: the scene's own settings plus the image settings." },
    Command { name: "reset", summary: "Put settings back to their defaults", usage: "\
deepfield reset [KEY...] [--scene NAME] [--all] [--fade SECONDS]

No arguments resets the current scene's own settings (like Customize's Reset); KEYs reset
just those; --all resets everything but frame rate and lock screen settings." },
    Command { name: "presets", summary: "List saved, scene color and palette presets", usage: "deepfield presets [--scene NAME] [--names|--json]" },
    Command { name: "preset", summary: "Apply, save, delete, rename, export or import presets", usage: "\
deepfield preset apply NAME|FILE.deepfield [KEY=VALUE...] [--fade SECONDS] [--style STYLE]
deepfield preset save NAME [--with-place]
deepfield preset delete NAME
deepfield preset rename OLD NEW
deepfield preset export [NAME] FILE.deepfield [--with-place]    (the current settings without NAME)
deepfield preset import FILE.deepfield...

apply also takes a palette preset (\"Synthwave\") or one of the scene's color presets.
--with-place includes Live Earth's latitude and longitude, left out otherwise." },
    Command { name: "events", summary: "List events you can trigger", usage: "deepfield events [--all] [--names|--json]" },
    Command { name: "event", summary: "Trigger an event now", usage: "\
deepfield event NAME|ID
  deepfield event supernova" },
    Command { name: "on", summary: "Show the scene on the desktop", usage: "deepfield on" },
    Command { name: "off", summary: "Hide it, leaving your own desktop picture", usage: "deepfield off" },
    Command { name: "toggle", summary: "Switch between on and off", usage: "deepfield toggle" },
    Command { name: "pause", summary: "Pause the animation", usage: "deepfield pause" },
    Command { name: "resume", summary: "Resume the animation", usage: "deepfield resume" },
    Command { name: "schedule", summary: "Schedule status, on, off, or skip to the next entry", usage: "deepfield schedule [status|on|off|next] [--json]" },
    Command { name: "login", summary: "Start at login: status, on or off", usage: "deepfield login [status|on|off]" },
    Command { name: "customize", summary: "Open the Customize window", usage: "deepfield customize [--section scene|sky|image|system|phone|schedule]" },
    Command { name: "render", summary: "Render an image, video, time-lapse, GIF or frames", usage: render::USAGE },
    Command { name: "launch", summary: "Start Deep Field", usage: "deepfield launch [--customize]" },
    Command { name: "quit", summary: "Quit Deep Field", usage: "deepfield quit" },
    Command { name: "install", summary: "Put `deepfield` on your PATH", usage: "\
deepfield install [--remove]

Adds the folder this copy is in to your user PATH, so new terminals find `deepfield`. Run it
again if you move the folder; --remove takes it off. The installer does this for you." },
    Command { name: "completion", summary: "Print a shell completion script", usage: "\
deepfield completion powershell|bash|zsh|fish

  PowerShell: deepfield completion powershell >> $PROFILE   (then open a new terminal)
  bash:       deepfield completion bash > ~/.local/share/bash-completion/completions/deepfield
  zsh:        deepfield completion zsh > ~/.zfunc/_deepfield   (with ~/.zfunc on fpath)
  fish:       deepfield completion fish > ~/.config/fish/completions/deepfield.fish" },
    Command { name: "version", summary: "Print the version", usage: "deepfield version" },
    Command { name: "help", summary: "Help for a command", usage: "deepfield help [COMMAND|dev]" },
];

pub fn version() -> &'static str {
    env!("DEEPFIELD_VERSION")
}

pub fn overview() -> String {
    let w = COMMANDS.iter().map(|c| c.name.len()).max().unwrap_or(0);
    let list: Vec<String> = COMMANDS.iter().map(|c| format!("  {:<w$}{}", c.name, c.summary, w = w + 2)).collect();
    format!(
        "Deep Field {}: animated space wallpapers from the command line.

Usage: deepfield COMMAND [ARGS]

{}

`deepfield help COMMAND` (or COMMAND --help) explains one. Changes go to the running wallpaper
and show at once; when it isn't running they're saved for its next launch.
",
        version(),
        list.join("\n")
    )
}

/// Runs the command line; returns the exit code.
pub fn run(args: &[String]) -> i32 {
    let Some(name) = args.first() else {
        print!("{}", overview());
        return 0;
    };
    match name.as_str() {
        "-h" | "--help" => {
            print!("{}", overview());
            return 0;
        }
        "-v" | "--version" => {
            println!("{}", version());
            return 0;
        }
        // the developer flags, as before the commands came
        n if n.starts_with("--") => return crate::run_dev(args),
        _ => {}
    }
    let Some(command) = COMMANDS.iter().find(|c| c.name == name) else {
        let prefix: String = name.chars().take(2).collect();
        let near: Vec<&str> = COMMANDS.iter().map(|c| c.name).filter(|c| c.starts_with(&prefix)).collect();
        eprintln!("deepfield: unknown command \u{201C}{name}\u{201D}{}",
                  if near.is_empty() { String::new() } else { format!(" (did you mean {}?)", near.join(", ")) });
        eprintln!("Run `deepfield help` for the list.");
        return 2;
    };
    if args.iter().skip(1).any(|a| a == "--help" || a == "-h") {
        println!("{}.\n\n{}", command.summary, command.usage);
        return 0;
    }
    let rest = &args[1..];
    let result = match command.name {
        "render" => render::run(rest),
        "version" => {
            println!("{}", version());
            Ok(())
        }
        "help" => help(rest),
        "completion" => completions::run(rest),
        "install" => install(rest),
        _ => service::run(command.name, rest),
    };
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("deepfield: {e}");
            1
        }
    }
}

fn help(args: &[String]) -> Result<(), String> {
    let a = ParsedArgs::new(args, &[], &["--commands"])?;
    if let Some(topic) = a.positional.first() {
        if topic == "dev" {
            print!("{}", crate::dev_usage());
            return Ok(());
        }
        let c = COMMANDS.iter().find(|c| c.name == topic).ok_or(format!("no command {topic}"))?;
        println!("{}.\n\n{}", c.summary, c.usage);
    } else if a.has("--commands") {
        for c in COMMANDS {
            println!("{}:{}", c.name, c.summary);
        }
    } else {
        print!("{}", overview());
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
    if crate::login::sibling_exe("deepfield-wallpaper.exe").is_none() {
        println!("note: deepfield-wallpaper.exe isn't beside this program, so `deepfield launch` won't find it");
    }
    println!("Shell completion: `deepfield completion --help`");
    Ok(())
}

/// Options for one command: `--name value` (or `--name=value`) for those in `values`, bare flags
/// for those in `flags`, and everything else positional. An option given more than once keeps its
/// last value in `options`, and every value in order in `all`.
#[derive(Debug, Default)]
pub struct ParsedArgs {
    pub positional: Vec<String>,
    options: HashMap<String, String>,
    all: HashMap<String, Vec<String>>,
    flags: HashSet<String>,
}

impl ParsedArgs {
    pub fn new(args: &[String], values: &[&str], flags: &[&str]) -> Result<ParsedArgs, String> {
        let mut p = ParsedArgs::default();
        let mut i = 0;
        while i < args.len() {
            let a = &args[i];
            if a == "--" {
                p.positional.extend(args[i + 1..].iter().cloned());
                break;
            }
            if a.starts_with("--") {
                let (name, inline) = match a.split_once('=') {
                    Some((n, v)) => (n.to_string(), Some(v.to_string())),
                    None => (a.clone(), None),
                };
                if values.contains(&name.as_str()) {
                    let value = match inline {
                        Some(v) => v,
                        None => {
                            i += 1;
                            args.get(i).cloned().ok_or(format!("{name} needs a value"))?
                        }
                    };
                    p.options.insert(name.clone(), value.clone());
                    p.all.entry(name).or_default().push(value);
                } else if flags.contains(&name.as_str()) {
                    // a flag can carry an optional value as --flag=value (render's --loop=2)
                    if let Some(v) = inline {
                        p.options.insert(name.clone(), v);
                    }
                    p.flags.insert(name);
                } else {
                    let mut known: Vec<&str> = values.iter().chain(flags).copied().collect();
                    known.sort();
                    return Err(format!("unknown option {name}{}",
                                       if known.is_empty() { String::new() } else { format!(" (this command takes {})", known.join(", ")) }));
                }
            } else {
                p.positional.push(a.clone());
            }
            i += 1;
        }
        Ok(p)
    }

    pub fn has(&self, flag: &str) -> bool {
        self.flags.contains(flag)
    }

    pub fn value(&self, option: &str) -> Option<&str> {
        self.options.get(option).map(String::as_str)
    }

    /// Every value given for a repeatable option, in order.
    pub fn values(&self, option: &str) -> Vec<String> {
        self.all.get(option).cloned().unwrap_or_default()
    }

    pub fn double(&self, option: &str) -> Result<Option<f64>, String> {
        match self.options.get(option) {
            None => Ok(None),
            Some(s) => match s.trim().parse::<f64>() {
                Ok(x) if x.is_finite() => Ok(Some(x)),
                _ => Err(format!("{option} takes a number, got \u{201C}{s}\u{201D}")),
            },
        }
    }

    pub fn int(&self, option: &str) -> Result<Option<i64>, String> {
        match self.options.get(option) {
            None => Ok(None),
            Some(s) => s.trim().parse::<i64>().map(Some).map_err(|_| format!("{option} takes a whole number, got \u{201C}{s}\u{201D}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn options_flags_and_positionals() {
        let a = ParsedArgs::new(&args(&["out.mp4", "--fps", "12", "--loop=2", "--demo=a:1", "--demo", "b:2", "bloom=1", "--defaults"]),
                                &["--fps", "--demo"], &["--loop", "--defaults"]).unwrap();
        assert_eq!(a.positional, args(&["out.mp4", "bloom=1"]));
        assert_eq!(a.int("--fps").unwrap(), Some(12));
        assert_eq!(a.double("--loop").unwrap(), Some(2.0));
        assert!(a.has("--loop") && a.has("--defaults"));
        assert_eq!(a.values("--demo"), args(&["a:1", "b:2"]));
        assert!(ParsedArgs::new(&args(&["--nope"]), &[], &[]).unwrap_err().contains("unknown option"));
        assert!(ParsedArgs::new(&args(&["--fps"]), &["--fps"], &[]).is_err());
    }

    #[test]
    fn every_command_is_dispatched() {
        // a command without a case would fall through to the service's "unknown command"
        for c in COMMANDS {
            assert!(!c.usage.is_empty() && !c.summary.is_empty(), "{}", c.name);
        }
    }
}
