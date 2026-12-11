//! The commands, their help, and the first step of running one: what both apps print before a
//! command reaches its own code (the overview, `--help`, `version`, `help`, `completion`, and the
//! message for an unknown command).

use super::{completions, Output, ParsedArgs, Platform};

pub struct Command {
    pub name: &'static str,
    pub summary: &'static str,
    pub usage: String,
    /// On the Mac, runs in the app when it's running; otherwise in the command's own process.
    pub service: bool,
}

/// Every command, in the order the overview lists them.
pub fn commands(p: Platform) -> Vec<Command> {
    let mac = p == Platform::Mac;
    let linux = p == Platform::Linux;
    let c = |name, summary, usage: &str, service| Command { name, summary, usage: usage.to_string(), service };
    let mut list = vec![
        c("status", "What's showing, and whether Deep Field is running", "deepfield status [--json]", true),
        c("scene", "Show the current scene, or switch to one", "\
deepfield scene [NAME|random] [KEY=VALUE...] [--preset NAME] [--fade SECONDS] [--style STYLE]

Switches the wallpaper to a scene with the settings it had last, plus any changes given.
NAME is an id or title from `deepfield scenes` (\"ringedPlanet\", \"ringed planet\").
  deepfield scene galaxy galaxyType=barred darkMatter=false
  deepfield scene random --fade 4 --style warp", true),
        c("scenes", "List the scenes (* marks the current one)", "deepfield scenes [--names|--json]", true),
        c("get", "Print settings", &format!("\
deepfield get [KEY...] [--json]

With no keys, prints every setting as JSON. One key prints just its value (colors as hex),
so it works in scripts: {}", if p != Platform::Windows { "bloom=$(deepfield get bloom)" } else { "$bloom = deepfield get bloom" }), true),
        c("set", "Change settings of the current wallpaper", "\
deepfield set KEY=VALUE... [--preset NAME] [--fade SECONDS] [--style STYLE]

Keys are the saved settings' names; `deepfield keys` lists the current scene's and
`deepfield keys --all` every one. Numbers, true/false (or on/off), hex colors and choices:
  deepfield set bloom=0.6 pixelSize=4 dither=blueNoise
  deepfield set palette.core=#ffd27a diskSpeed=1.5
tilt is the current scene's own; with scene=NAME in the same command, before or after it, the
new scene's. A number outside its slider's range in the Customize window is kept with a
warning, up to each setting's own limits; past them it is clamped, and the warning gives the
range it takes.", true),
        c("keys", "List settings with their values and types", "\
deepfield keys [--scene NAME] [--all] [--names] [--json]

Without --all: the scene's own settings plus the image settings.", true),
        c("reset", "Put settings back to their defaults", "\
deepfield reset [KEY...] [--scene NAME] [--all] [--fade SECONDS]

No arguments resets the current scene's own settings (like Customize's Reset); KEYs reset
just those; --all resets everything but frame rate and lock screen settings.", true),
        c("presets", "List saved, scene color and palette presets", "deepfield presets [--scene NAME] [--names|--json]", true),
        c("preset", "Apply, save, delete, rename, export or import presets", "\
deepfield preset apply NAME|FILE.deepfield [KEY=VALUE...] [--fade SECONDS] [--style STYLE]
deepfield preset save NAME [--with-place]
deepfield preset delete NAME
deepfield preset rename OLD NEW
deepfield preset export [NAME] FILE.deepfield [--with-place]    (the current settings without NAME)
deepfield preset import FILE.deepfield...

apply also takes a palette preset (\"Synthwave\") or one of the scene's color presets.
--with-place includes Live Earth's latitude and longitude, left out otherwise.", true),
        c("events", "List events you can trigger", "deepfield events [--all] [--names|--json]", true),
        c("event", "Trigger an event now", "\
deepfield event NAME|ID
  deepfield event supernova", true),
        c("on", "Show the scene on the desktop", "deepfield on", true),
        c("off", "Hide it, leaving your own desktop picture", "deepfield off", true),
        c("toggle", "Switch between on and off", "deepfield toggle", true),
        c("pause", "Pause the animation", "deepfield pause", true),
        c("resume", "Resume the animation", "deepfield resume", true),
        c("schedule", "Schedule status, on, off, or skip to the next entry", "deepfield schedule [status|on|off|next] [--json]", true),
        // Windows calls them startup apps, and starts rather than launches them
        c("login", if mac { "Launch at login: status, on or off" } else { "Start at login: status, on or off" },
          "deepfield login [status|on|off]", true),
        c("customize", "Open the Customize window", "deepfield customize [--section scene|sky|image|system|phone|schedule]", true),
        c("render", "Render an image, video, time-lapse, GIF or frames", &render_usage(p), false),
        c("launch", "Start Deep Field", "deepfield launch [--customize]", false),
        c("quit", "Quit Deep Field", "deepfield quit", true),
        if mac {
            c("install", "Link `deepfield` into a folder on your PATH", "\
deepfield install [--dir FOLDER] [--force]

Links /usr/local/bin/deepfield (or /opt/homebrew/bin, or ~/.local/bin, the first one you
can write to) to this copy of the app. Run it again if you move the app.", false)
        } else if linux {
            c("install", "Put `deepfield` on your PATH", "\
deepfield install [--dir FOLDER] [--remove]

Links ~/.local/bin/deepfield (or FOLDER/deepfield) to this copy, so terminals find `deepfield`
once that folder is on your PATH, as most distributions put it. Run it again if you move this
copy; --remove takes the link away.", false)
        } else {
            c("install", "Put `deepfield` on your PATH", "\
deepfield install [--remove]

Adds the folder this copy is in to your user PATH, so new terminals find `deepfield`. Run it
again if you move the folder; --remove takes it off. The installer does this for you.", false)
        },
        c("logs", "Print the log, for a bug report", &super::logs::usage(p), false),
        c("completion", "Print a shell completion script", &completions::usage(p), false),
        c("version", "Print the version", "deepfield version", false),
        c("help", "Help for a command", if mac { "deepfield help [COMMAND]" } else { "deepfield help [COMMAND|dev]" }, false),
    ];
    // Windows has a lock screen picture of its own, which the wallpaper replaces when asked
    if p == Platform::Windows {
        let at = list.iter().position(|c| c.name == "quit").map_or(list.len(), |i| i + 1);
        list.insert(at, c("lock-screen", "Put back the lock screen picture the still replaced", "\
deepfield lock-screen restore

Puts back the picture Deep Field replaced with its still, as turning the switch off does, for
when Deep Field isn't running (the uninstaller runs it). Quit Deep Field first. A picture from
Windows spotlight comes back as a fixed picture; turn spotlight on again in Settings.", false));
    }
    list
}

pub fn is_command(name: &str) -> bool {
    commands(Platform::Mac).iter().any(|c| c.name == name)
}

/// `deepfield render`'s help. Each platform writes the formats its own frameworks can.
pub fn render_usage(p: Platform) -> String {
    let mac = p == Platform::Mac;
    let win = p == Platform::Windows;
    format!("\
deepfield render [image|video|timelapse] OUT [KEY=VALUE...] [options]

{formats}
Starts from the current wallpaper's settings; KEY=VALUE changes them for this render only.

Look:
  --scene NAME          a scene other than the current one
  --preset NAME|FILE    a saved preset, palette, scene color preset or .deepfield file
  --defaults            start from the default settings instead of yours
  --config JSON|FILE    settings as a JSON object, or a file holding one
  --smooth              full color at full resolution, without the pixel look
  --no-events           no supernovae or comets in the sky (scene events still happen)
  --demo NAME:SECONDS   start an event at that scene time (repeatable, comma-separated)
Frame:
  --size WIDTHxHEIGHT   output size (default: your main display's pixels)
  --scale N             multiply the size (0.5 for half size)
  --time SECONDS        scene time of a still, or where a video starts (default: a good moment)
Motion:
  --duration SECONDS    video length (default 10)
  --fps N               frames per second (default: the wallpaper's, 24)
  --speed N             scene seconds per video second (default 1; timelapse: 60)
  --loop[=SECONDS]      blend the last second (or SECONDS) into the start, for a seamless loop
  {codec}
  --bitrate MBPS        video bit rate
Output:
  --open                open the result when it's done
  --quiet               no progress

Examples:
  deepfield render shot.png
  deepfield render image galaxy.{still} --scene galaxy --size 5120x2880 galaxyType=barred
  deepfield render video loop.mp4 --duration 8 --loop
  deepfield render timelapse earth.mp4 --scene liveEarth --speed 3600 --duration 12
  deepfield render frames{sep} --duration 2 --fps 12
Live Earth's day runs at --speed too, so --speed 3600 shows an hour a second.",
        formats = if mac {
            "The extension of OUT picks the format: .png .jpg .heic .tiff for a still, .mp4 .mov for
video, .gif for an animated GIF, and a folder (ending in /) for numbered PNG frames."
        } else if win {
            "The extension of OUT picks the format: .png .jpg .tiff .bmp for a still, .mp4 for video, .gif
for an animated GIF, and a folder (ending in \\ or /) for numbered PNG frames."
        } else {
            "The extension of OUT picks the format: .png .jpg .tiff .bmp for a still, .mp4 for video, .gif
for an animated GIF, and a folder (ending in /) for numbered PNG frames."
        },
        codec = if mac {
            "--codec h264|hevc|prores   default h264 for .mp4, hevc for .mov"
        } else if win {
            "--codec h264|hevc     default h264 (hevc needs Windows' HEVC Video Extensions)"
        } else {
            "--codec h264|hevc     default h264 (needs ffmpeg with the encoder)"
        },
        still = if mac { "heic" } else { "jpg" },
        sep = if win { "\\" } else { "/" },
    )
}

/// The command list, for `deepfield` alone and `deepfield help`.
pub fn overview(p: Platform, version: &str) -> String {
    let list = commands(p);
    let w = list.iter().map(|c| c.name.len()).max().unwrap_or(0);
    let lines: Vec<String> = list.iter().map(|c| format!("  {:<w$}{}", c.name, c.summary, w = w + 2)).collect();
    format!(
        "Deep Field {version}: animated space wallpapers from the command line.

Usage: deepfield COMMAND [ARGS]

{}

`deepfield help COMMAND` (or COMMAND --help) explains one. {}
",
        lines.join("\n"),
        if p == Platform::Mac {
            "Changes go to the running app and\nshow at once; when it isn't running they're saved for its next launch."
        } else {
            "Changes go to the running wallpaper\nand show at once; when it isn't running they're saved for its next launch."
        }
    )
}

fn help_text(c: &Command) -> String {
    format!("{}.\n\n{}\n", c.summary, c.usage)
}

/// What the first step did with the arguments.
#[derive(Debug, PartialEq, Eq)]
pub enum Route {
    /// Printed already (help, the version, a completion script, an unknown command).
    Done(Output),
    /// The app runs this command.
    Run { name: &'static str, service: bool },
}

/// The overview for no arguments or `--help`, the version, a command's `--help`, `help`,
/// `completion`, and the message for an unknown command; any other command goes back to the app.
/// `dev` is the platform's developer flags' help, for `help dev`.
pub fn route(args: &[String], p: Platform, version: &str, dev: Option<&str>) -> Route {
    let mut o = Output::default();
    let Some(name) = args.first() else {
        o.out = overview(p, version);
        return Route::Done(o);
    };
    match name.as_str() {
        "-h" | "--help" => {
            o.out = overview(p, version);
            return Route::Done(o);
        }
        "-v" | "--version" => {
            o.print(version);
            return Route::Done(o);
        }
        _ => {}
    }
    let list = commands(p);
    let Some(command) = list.iter().find(|c| c.name == name) else {
        let prefix: String = name.chars().take(2).collect();
        let near: Vec<&str> = list.iter().map(|c| c.name).filter(|c| c.starts_with(&prefix)).collect();
        o.warn(&format!("deepfield: unknown command \u{201C}{name}\u{201D}{}",
                        if near.is_empty() { String::new() } else { format!(" (did you mean {}?)", near.join(", ")) }));
        o.warn("Run `deepfield help` for the list.");
        o.code = 2;
        return Route::Done(o);
    };
    if args.iter().any(|a| a == "--help" || a == "-h") {
        o.out = help_text(command);
        return Route::Done(o);
    }
    let rest = &args[1..];
    match command.name {
        "version" => o.print(version),
        "help" => {
            let r = help(rest, p, version, dev, &mut o.out);
            o = o.result(r);
        }
        "completion" => return Route::Done(completions::run(rest, p)),
        name => return Route::Run { name, service: command.service },
    }
    Route::Done(o)
}

fn help(args: &[String], p: Platform, version: &str, dev: Option<&str>, out: &mut String) -> Result<(), String> {
    let a = ParsedArgs::new(args, &[], &["--commands"])?;
    let list = commands(p);
    if let Some(topic) = a.positional.first() {
        if let (Some(dev), "dev") = (dev, topic.as_str()) {
            *out = dev.to_string();
            return Ok(());
        }
        let c = list.iter().find(|c| c.name == topic).ok_or(format!("no command {topic}"))?;
        *out = help_text(c);
    } else if a.has("--commands") {
        for c in &list {
            *out += &format!("{}:{}\n", c.name, c.summary);
        }
    } else {
        *out = overview(p, version);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    fn done(r: Route) -> Output {
        match r {
            Route::Done(o) => o,
            Route::Run { name, .. } => panic!("ran {name}"),
        }
    }

    #[test]
    fn routes() {
        for p in [Platform::Mac, Platform::Windows, Platform::Linux] {
            let o = done(route(&args(&["help", "--commands"]), p, "1.0", None));
            assert!(o.out.starts_with("status:What's showing") && o.code == 0, "{o:?}");
            assert_eq!(o.out.lines().count(), commands(p).len());
            let o = done(route(&args(&["sce"]), p, "1.0", None));
            assert_eq!(o.code, 2);
            assert!(o.err.contains("(did you mean scene, scenes, schedule?)"));
            assert_eq!(done(route(&args(&["-v"]), p, "1.0", None)).out, "1.0\n");
            let set = commands(p).into_iter().find(|c| c.name == "set").unwrap();
            assert_eq!(done(route(&args(&["set", "x", "-h"]), p, "1.0", None)).out, help_text(&set));
            assert_eq!(route(&args(&["set", "bloom=1"]), p, "1.0", None), Route::Run { name: "set", service: true });
            assert_eq!(route(&args(&["render", "a.png"]), p, "1.0", None), Route::Run { name: "render", service: false });
            let o = done(route(&args(&["help", "nosuch"]), p, "1.0", None));
            assert_eq!((o.err.as_str(), o.code), ("deepfield: no command nosuch\n", 1));
        }
        assert_eq!(done(route(&args(&["help", "dev"]), Platform::Windows, "1.0", Some("dev flags\n"))).out, "dev flags\n");
        assert_eq!(done(route(&args(&["help", "dev"]), Platform::Mac, "1.0", None)).code, 1);
    }

    #[test]
    fn overview_lines_up() {
        let o = overview(Platform::Mac, "2.0");
        assert!(o.starts_with("Deep Field 2.0: animated space wallpapers"));
        assert!(o.contains("\n  status      What's showing"));
        assert!(o.ends_with("saved for its next launch.\n"));
    }

    /// Every help text, the overview and every completion script, against the expected files in
    /// `golden/`, so an edit to a shared template can't change one platform's output unseen.
    /// `DEEPFIELD_BLESS=1 cargo test -p deepfield-core golden` rewrites them after a deliberate change.
    #[test]
    fn golden_output() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/cli/golden");
        let bless = std::env::var_os("DEEPFIELD_BLESS").is_some();
        let mut checked = 0;
        for (p, name) in [(Platform::Mac, "mac"), (Platform::Windows, "windows"), (Platform::Linux, "linux")] {
            let mut files: Vec<(String, String)> = commands(p).iter().map(|c| (format!("help-{}.txt", c.name), help_text(c))).collect();
            files.push(("overview.txt".into(), overview(p, "VERSION")));
            for shell in ["zsh", "bash", "fish", "powershell"] {
                if let Some(s) = crate::cli::completions::script(shell, p) {
                    files.push((format!("completion-{shell}.txt"), s + "\n"));
                }
            }
            for (file, text) in files {
                let path = dir.join(name).join(&file);
                if bless {
                    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                    std::fs::write(&path, &text).unwrap();
                }
                let expected = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("no {}", path.display()));
                assert!(text == expected, "{name}/{file} differs from its golden file");
                checked += 1;
            }
        }
        // lock-screen is Windows' alone
        assert_eq!(checked, 3 * (27 + 1) + 1 + 3 + 4 + 3);
    }
}
