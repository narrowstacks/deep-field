# Developing Deep Field

## Build

You need the Swift toolchain from Xcode or the Command Line Tools (`xcode-select --install`),
Rust ([rustup](https://rustup.rs)) for the core the app shares with the Windows port, and
[just](https://github.com/casey/just) (`brew install just`, `winget install Casey.Just`,
`cargo install just`), which runs the commands below.
`rust-toolchain.toml` names the Rust version; rustup installs it on the first build, and CI and
the release build with the same one.

```bash
git clone https://github.com/narrowstacks/deep-field.git && cd deep-field
just run      # just app (scripts/build-app.sh), then open build/DeepField.app
```

`just` lists every recipe in `justfile` with a line on what it does; each one names the script or
command it runs, and the scripts still run on their own. The ones you'll use most:

| Recipe | Does |
|---|---|
| `just app`, `just run` | Builds `build/DeepField.app` (and opens it) |
| `just swift` | Quick compile: the core, then `swift build -c release` |
| `just port` | Builds the Windows and Linux programs, the Customize window too |
| `just df <flags>` | Runs the dev command line below, on `.build/release` (Mac) or `target/release` |
| `just snapshot <scene> [out] [size] [time]` | Renders one frame from the default settings |
| `just check` | The checks that need no build: generated files, source rules, release notes |
| `just check-shaders`, `just lint`, `just test` | The translator, Clippy and the Rust tests, as CI runs them |
| `just gen`, `just bless` | Rewrites the generated files, and the golden files after an intended change |
| `just benchmark [scene]`, `just ab <flags>` | Times scenes; compares two builds (below) |
| `just parity` | Compares the Mac app with the port (below) |

`scripts/build-app.sh` builds a release binary for this Mac and wraps it into `build/DeepField.app`
(ad-hoc signed). It also extracts the App Intents metadata (`Contents/Resources/Metadata.appintents`)
that makes the Focus filter and Shortcuts actions in `App/FocusFilter.swift` visible to macOS.
Xcode does this step for Xcode projects; SwiftPM doesn't, so `scripts/build-app.sh` compiles with Swift const
values (`Resources/AppIntentsProtocols.json` lists the protocols to gather) and runs
`appintentsmetadataprocessor` itself. A plain `swift build` binary has no Focus filter. `UNIVERSAL=1` adds Intel (`rustup target add x86_64-apple-darwin` first), and `SIGNING_IDENTITY` signs it for distribution.

The app links the Rust core (`crates/core/`, shared with the Windows port) through a small C interface,
`crates/ffi/` (declared in `crates/ffi/include/deepfield_core.h`, wrapped by `Core/Core.swift`).
`scripts/build-core.sh` builds it as a static library in `target/apple`, which `scripts/build-app.sh` runs
first, as `just swift` does before a bare `swift build`. Configs cross as JSON in the saved config's
format, once per change: the core keeps each as a `DFConfig` handle (`CoreConfig`, which caches
the last few), and bakes, frames and the settings' questions about a config take the handle.
Only `DeepFieldKit/Core/` and the `*Core.swift` files call `df_*` functions
(`scripts/check-core-calls.py`, in CI), and each call there goes through `Core/CoreCall.swift`,
which frees and decodes what the core returns and names its failure rule: `required` stops the
app, only for fixed data built in (the catalog, recipes, traits); `optional` logs a call the core
couldn't answer and hands back the fallback the caller names (the value as it was, never a
default saved over the user's data) or nil for it to refuse; `answer` is for a call where NULL is
one of the answers. A call returning a plain value checks it only where the value has a failure
value of its own (-1, NaN); Bools, counts and dates read a panic's failure value as an answer,
and the core's log is its only trace, while a NULL handle or short buffer is checked where it's
used. Bakes and frames come
back as the GPU buffers themselves (`crates/core/src/frame.rs`), in the layouts both sides generate from
`shaders/gpu_layouts.def`, so the Mac and Windows renderers bind the same bytes and add only what
depends on their own GPU resources. `--check-core` hands the config to the core and back, names
any key the two models disagree on, and checks the color presets and event calls through it (CI
runs it).

A panic that leaves an `extern "C"` function aborts the app, so every export's body is one
`guard("df_name", || ...)` call (`crates/ffi/src/guard.rs`): a panic comes back as the call's failure
value (NULL, an empty buffer, -1, NaN, false) and is logged through `df_set_log` to the system
log. A test fails for an export without it. A frame the core fails redraws the last one.

## Code layout

At the top level, `Sources/` is the Swift (the Mac app and the library it shares with future
Apple apps), `crates/` every Rust crate, `shaders/` the Metal both apps draw with and the GPU
buffer layouts, `Resources/` what the apps ship beside the code (the Earth maps every platform
reads, the Mac's entitlements), `scripts/` the build, release, parity and benchmark tools, and
`Design/` the icon and brand sources. `Cargo.toml` (the main Rust workspace), `Package.swift` and
`justfile` stay at the root, so `cargo`, `swift build` and `just` run from there and build into
`target/`, `.build/` and `build/`. In `crates/`: `core` (the scene logic both apps run), `render-wgpu` (the Windows and
Linux renderer), `desktop`, `app`, `windows` and `linux` (the Windows and Linux app), `ffi` (the C
interface the Mac links the core through), and two workspaces of their own, `customize` (the
Customize window on Windows and Linux) and `msl2wgsl` (the Metal to WGSL translator).

The shaders are plain Metal in `shaders/metal`, one file per area. `Rendering/ShaderSource.swift`
joins them in the order `shaders/metal/order.txt` lists and the app compiles them at runtime, so
the build needs no Metal toolchain. `scripts/build-app.sh` copies them into the app's `Resources/Shaders`; a
`swift build` binary finds the repo's copy by walking up from its own path. They're kept out of
SwiftPM targets, since Xcode's build system would compile them with the Metal toolchain. The Windows port
translates the same files to WGSL when it builds (`crates/render-wgpu/wgsl/README.md` lists the Metal the
translator takes).

The Swift is two SwiftPM targets. `Sources/DeepFieldKit` is a library for any Apple platform
(macOS 14, iOS 17, tvOS 17) with no AppKit, Sparkle, ServiceManagement, AppIntents or Photos; CI
builds it for the iOS and tvOS simulators. It names no library path, so it compiles without a
Rust build, and the app that links it brings the core. `Sources/DeepField` is the Mac app (the
`DeepField` executable, which links the core from `target/apple`). Kit symbols the app uses are
`package`, and the App Intents types stay in the app, since saved Focus filters and Shortcuts name
its module. A folder can be in both. The Kit holds `Core/`, `Config/`, `Scenes/`, `Schedule/`,
`Stills/`, `Support/` (`Log`, `Math`, `ResourceLocator`, `RenderFlags`), the renderer in
`Rendering/` and the headless dev checks in `Dev/`; the app keeps the AppKit, SwiftUI, App Intents
and Photos code:

- `App/`: entry point, app delegate and menu bar, the per-screen wallpaper windows, runtime flags.
- `Core/` (Kit): the Swift side of the Rust core's C interface.
- `Config/`: the settings model (`WallpaperConfig`, whose Codable keys are the saved format; its
  stored properties are written by `scripts/generate-config-fields.py` from the core's
  `config_struct!` list in `crates/core/src/config.rs`, so a new config field is added there, with
  its default and doc comment, and the script run, never typed into the Swift by hand;
  `SceneCustomization` holds per-scene image settings and tilts (`tilt` is always the active
  scene's, `sceneTilt` and `sharedTilt` hold the others'); which keys each scene's Reset covers is
  the core's, `crates/core/src/customization.rs`),
  scene kinds and options, star types, palettes and presets, `ConfigStore`, user presets and
  `ConfigKeys` (all Kit; the preset dialogs are the app's). The defaults, the
  palette presets and the star type swatches come from the core (`df_config_default` and its
  neighbors), which tunes the colors in shader light and turns them into picks. Saves load
  through the core's loader (`WallpaperConfig::decode` in `crates/core/src/config.rs`: defaults for
  missing or unreadable keys, old colors and tilts carried over, values clamped). A config held in
  memory crosses as plain JSON, or, when the command line has changed some of its values, through
  `decode_live`, which leaves out the old-color migration so a color equal to an old saved one
  stays as set. Settings by key (the command line's `get`, `set` and `keys`, the per-scene reset)
  go through the settings table, `crates/core/src/settings.rs`, which `config_struct!` builds from the
  config's field list: each key's kind, typed get and set, range, bake and owning scenes, without
  writing the whole config out as JSON. The words the settings show (option titles, scene blurbs
  and notes, the merger detections, air presets, welcome tweaks and transitions) are the core's
  catalog, `crates/core/src/catalog.rs`, which `UICatalog.swift` reads once and the Windows Customize
  window calls directly. The text itself is in the Fluent files under `crates/core/locales/`, which
  the core builds in and looks up by id (`crates/core/src/text.rs`; see `docs/LOCALIZATION.md`).
  So are the sliders (`crates/core/src/sliders.rs`: title, range, value text, help and when each
  shows): a new slider is a spec there, placed by id in each app's layout
  (`SliderRow("id", value:)` on the Mac, `slider!("id", field)` on Windows).
  What happens to a saved document (settings, presets, the schedule, Windows' lock screen
  record) is one rule, `crates/core/src/saved.rs`: one that doesn't read is never saved over until it
  does, or, where the document is opened with `OnInvalid::KeepCopy`, until a save keeps a copy of
  it first (a later, different copy goes beside the first under a timestamped name, never over
  it). An edit goes through `Saved::edit` (or `editable`, or `edit_seen` for a change worked out
  from the value held), which reads the stored version first and refuses as the document says;
  it is written before it changes memory. `SaveError::describe` is the one wording of a failed
  save.
  Windows' files use its `SavedFile`; the Mac's UserDefaults go through
  `Config/SavedCore.swift`, which hands the stored bytes to the core for each decision and keeps
  the copies.
- `Scenes/` (Kit): what the app needs of the scenes outside their frames: event kind ids and the
  core's answers about them (`Events.swift`) and Live Earth's clock. The scene physics, astronomy, camera, planets, star systems and
  events are the Rust core's (`crates/core/src/`); the renderer binds its buffers
  (`Rendering/FrameBuffers.swift`).
- `Rendering/`: `Renderer` (pipelines, bake, frame encoding), `FrameCapture`, the Live Earth maps
  and feeds, and the uniform layouts (all Kit, with `FrameBuffers` and `BoundedDownload`), plus
  `SceneLayerDriver` (Kit), which draws the live wallpaper and preview into a `CAMetalLayer`: bakes,
  transitions, the shader clock, frame pacing. The app's `WallpaperView` hosts it in AppKit
  (occlusion, display link, the preview's 1:1 pan). `GPULayouts.swift` is generated from
  `shaders/gpu_layouts.def` by `shaders/generate_layouts.py` (which also writes the Metal structs
  and the Windows port's `gpu_types.rs`), and `GPUTypes.swift` adds helpers.
- `Schedule/` (Kit): the schedule model, its store, status line and `Scheduler`, which runs it (the
  app adds waking from sleep).
- `Stills/` (Kit): the phone export's and lock screen still's plans from the core, and the phone
  models.
- `UI/`: the SwiftUI Customize window, one file per section, plus the stage, gallery and theme.
- `Mobile/`: the phone wallpaper export (portrait still, Live Photo pair, Photos library).
- `CLI/`: the user-facing `deepfield` command (see below).
- `Dev/`: the dev command line below (snapshot, benchmark, event list, UI capture). The Kit holds
  the benchmark, the tilt check and the uniform recorder; the checks that reach the app's
  command line or Customize window (`--check-core`, `--check-customization`, `--check-schedule`)
  stay in the app.

The Earth and sky maps for Aurora from Orbit and Live Earth (NASA's Black Marble city lights,
Blue Marble surface for January and July, the Moon, the Yale Bright Star Catalog and NASA's Milky
Way map) are prepared into `Resources/Earth` by `Design/Earth/make_earth_maps.py`. `scripts/build-app.sh`
copies that folder into the app, and a `swift build` binary finds it by walking up from its own
path.

Live Earth works out the sun and Moon on the CPU each frame (`crates/core/src/astronomy.rs`: the
almanac's sun and the main terms of Meeus' lunar theory, close enough that eclipses fall where
they really do). Its live clouds and aurora forecast come from the core's feed store
(`FeedStore` in `crates/core/src/live_earth_feeds.rs`), which fetches them through the app's HTTP client
while the scene shows and keeps the last good copy in
`~/Library/Application Support/DeepField/LiveEarth`; until the first download, the copies bundled
in `Resources/Earth` stand in. It hands back the image files, which `Rendering/LiveEarthFeeds.swift`
decodes with ImageIO and uploads, and answers each by its id: a fetched copy replaces the cached
one only once the app has accepted it. Command-line renders never fetch and read the bundled copies, so
they come out the same every time (`--live-earth-cache` reads the downloaded ones instead).

A frozen moment in the past (and a time-lapse from one) shows that day's real clouds: NASA GIBS's 10-minute GOES and Himawari infrared when the
view is North America and the Pacific and the date is within its last ~2.5 months, otherwise
NOAA's GridSat-B1 every 3 hours since 1980 (via NCEI's OPeNDAP server). Each frame is turned into
a cloud cover map, the motion between consecutive frames is found by block matching, and the
shader carries both frames along that motion so clouds drift between frames instead of fading.
The core's cloud history store (`crates/core/src/cloud_history/store.rs`) decides the source,
downloads through the app's HTTP client, caches and retries, and hands back maps and flows to
upload (as the star catalog's map comes from `crates/core/src/star_map.rs`);
`Rendering/HistoricalClouds.swift` gives it URLSession (`Core/CoreFetch.swift`, which both stores
share) and uploads what it hands back. Everything is cached under `.../LiveEarth/history`, checked when read (a damaged file is removed and fetched again) and kept under `CACHE_MAX_BYTES` (512 MB, about 300 frames: two days of GIBS at 10 minutes, or a month of GridSat at 3 hours), the frames used longest ago going first. `--prefetch-history` keeps its whole span even past the cap, but later use of other moments trims it like anything else. A GIBS map made while a satellite didn't answer has a `.partial` note beside it and is fetched again hourly, up to six tries, until it is complete. Command-line renders wait for the downloads;
`--prefetch-history SECONDS --config ...` fetches a whole span first, so parallel renders of a
time-lapse find it cached.

The real planets are reusable by any scene that draws the real sky: `crates/core/src/sky_planets.rs`
works out where they are, how bright and how big (JPL's approximate elements, about 0.1 degree
against Horizons) and turns them into the scene's frame as `SkyPlanetGPU` for fragment buffer 8, and the shader's `skyPlanets()` draws them. Their names go on afterward in
`Renderer.encodeLabels`, a pass over the finished frame, so the text isn't dithered.

An older nebula scene (pillars, dark clouds) is in the code but hidden from the scene list; see
`SceneKind::is_listed` in `crates/core/src/config.rs`. The scene traits there (listed, extra bloom, real
sky, tilt, planets, lensing) reach the Mac as one table, `SceneTraits` in `Core/Core.swift`, and
its scene switch (each scene's own tilt and image settings) is the core's `set_scene` too.

## How it renders

- **Rays are traced once.** The camera never moves, so each pixel's light path never changes. A
  compute pass traces every ray at startup (about 25 ms for the black hole) through
  Schwarzschild spacetime, an Ellis wormhole, or flat space. It stores where each ray hits the
  disk, where it crosses the planets' orbits, and which patch of sky it ends up seeing. A second
  pass measures how much sky each pixel covers and filters detail to match, so heavily lensed
  regions don't shimmer. Each frame only reads those lookups and animates on top of them, and
  lensing of planets, supernovae and comets comes for free.
- **Per-frame tables.** Aurora from Orbit fills a small table of its curtains' structure along
  the oval (everything that depends only on the angle round the pole and on time) in a compute
  pass before it draws, so the ray march reads it instead of evaluating noise at every step.
- **Only the lookups a scene needs.** Each scene allocates just the bake textures it reads, in
  the smallest formats that hold its precision, and reuses them across re-bakes: about 8 MB per
  screen for flat-space scenes, up to about 44 MB for the black hole with planets. Which
  textures, in which formats, with which bake kernel and fragment function, is each scene's
  render recipe in the core (`crates/core/src/render_recipe.rs`), which both renderers read and the
  translator's entry list is tested against. Windows keeps one wider format per texture, since
  WebGPU can't write the 16-bit normalized ones from a compute shader.
- **Low resolution on purpose.** It renders at 1/3 of screen resolution by default, and the
  compositor scales it up with nearest-neighbor filtering, so the GPU shades about 1/9 of the
  pixels.
- **Low frame rate.** 30 fps by default (Customize offers only rates the displays' refresh rates divide evenly), capped at 12 in Low Power Mode and at 8 under thermal
  pressure. The saved rate can be up to 1000, and a slower display runs at its own maximum
  (`Config/FrameRate.swift`).
- **Stops when nobody can see it.** The display link pauses when the wallpaper window is fully
  covered (`NSWindow.occlusionState`), when the displays sleep, and when you switch users.
- **Events are scheduled on the CPU** from a seeded hash per time slot, so there is no
  simulation state.
- **A short clock that never visibly jumps.** The shaders' clock (`FrameParams.time`) has to
  stay short for a float to keep millisecond steps, and most of what moves on it isn't periodic.
  The desktop's screens count it from one base (`DesktopClock` in `crates/core/src/scene_params.rs`,
  `CoreClock` on the Mac), which the core moves only when nobody sees the jump: as the desktop
  shows again after a minute or more with every screen out of sight, or after the displays
  slept, the session was locked or another user had it; and as a new scene or transition starts
  (the outgoing look keeps its own). A look seen for 16 h without one wraps on screen, and for two minutes
  the scene is drawn at both clocks and cross-faded. So each scene's fragment only loops over
  the clock's passes, and its body, `<name>Scene(FRAME_ARGS, float T)`, reads the time as `T`,
  never `F.time`. A value the CPU works out from the clock and the shader mixes with `T` follows
  it, with its value before a forced wrap in a spare slot (Black Hole Merger, Quasar).
- **Image controls** (exposure, contrast, saturation, highlight rolloff, black point, vignette
  and bloom) work on the scene's light before it's tone mapped and dithered, so the result stays
  dithered on the wallpaper, the lock screen still and phone exports alike. Bloom is a bright
  pass and blur at a quarter of the shaded size; at 0 those passes don't run.
- **Picked colors.** A picked color is what that part shows where it's typically lit:
  `crates/core/src/palette.rs` runs the tone map, saturation and gamma backwards from the pick, at
  each element's measured typical brightness. The background sky's colors and the galaxy's dust
  stay tints.

### Galaxy rotation and dark matter

Each star orbits at its own angular speed, ω(r) = v(r) / r, taken from a rotation curve. With a
dark matter halo (the default), v(r) rises and then stays flat out to the edge, as observed in
real galaxies. With visible mass only, v(r) peaks near the center and falls off like v ∝ 1/√r,
so the outer disk lags.

Spiral arms and bars are density waves that rotate at one pattern speed while stars drift
through them, so the arms don't wind up. Across an arm you see the order density-wave theory
predicts: dust lane on the inside edge, then pink star-forming regions, then young blue stars.
Dwarf irregulars turn almost like a solid body, matching their rising rotation curves.

### Phone Live Photos

The plan (the portrait config, sizes, the still's moment, the loop's timing) and the loop's
dissolve come from the core (`crates/core/src/phone.rs`, through `Stills/StillCore.swift`); rendering and
encoding are the Mac's. A Live Photo export is a 3-second loop with events off and planets and
star orbits held still, at 2x the wallpaper's speed by default. The pulsar's loop is a whole number of turns; elsewhere
the last second dissolves, cell by cell along a Bayer threshold, into the frames before the
start, so it loops without a jump. It's saved as a HEIC still plus a HEVC QuickTime movie that
share a content identifier (the still's Apple maker note key 17, the movie's
`com.apple.quicktime.content.identifier`, and a `still-image-time` metadata track at the middle
frame).

### Schedule and transitions

The core (`crates/core/src/schedule.rs`, through `Schedule/ScheduleCore.swift` with the Mac's calendar for
time zones and daylight saving) works out which entry is due from the clock alone (rotation
counts intervals from a saved anchor; timed entries look back a week for the latest start) and
whether to switch to it (`schedule::evaluate`, `df_schedule_evaluate`): once per slot, so a
relaunch or a change made by hand doesn't repeat a switch. `Schedule/Scheduler.swift` keeps the
timer, keeps the last switch in UserDefaults (`scheduleLastSlot`, `scheduleLastLook`) and makes the
switch. Nothing switches while a Focus filter is on. A switch goes through
`ConfigStore.transition(to:seconds:style:)`: each wallpaper view keeps the outgoing bake, draws
both looks into offscreen targets, and mixes them in `transitionFragment`. Every style dithers its
mix back onto the levels, and a pixel that isn't moving or mixing keeps its exact color, so a
transition starts and ends on the exact frames.

### Lock screen still

Deep Field keeps a still of the current scene as each screen's desktop picture. It re-renders
when the scene's look or your displays change, leaves alone a screen whose picture you've changed
since, and puts your original pictures back when you turn the option off. Which config and
moment the still shows, how finely it's shaded, and which changes need a new one come from the core
(`crates/core/src/still.rs`); `App/LockScreenStill.swift` renders it and manages the desktop pictures.

## The `deepfield` command

`CLI/` holds the command users run (`deepfield help` lists it). It's the app's own executable:
`main.swift` hands over to `CLI.runIfRequested()` when the process was started as `deepfield` (the
link `deepfield install` makes) or its first argument is a command name, and the app never starts.
Started through the link, it re-executes the real path so `Bundle.main` and the defaults domain
are the app's.

The argument parser, the command table and help text, and the completion scripts are the core's
(`crates/core/src/cli/`, shared with the Windows command, the Mac calling it through `crates/ffi/src/cli.rs`):
`CLI.run` asks it first, and it prints help, the version, a completion script or an unknown
command's message itself, or names the command for the app to run. Text that differs between the
platforms (PowerShell, `install`, the formats `render` writes) is chosen there by `Platform`
(`Mac`, `Windows` or `Linux`).
The verbs that read or change the wallpaper (all of them but `launch`, `render`, `install` and
`logs`) are the core's too (`crates/core/src/cli/service.rs`): their arguments, checks and every message.
What only the app knows or can do (its live status and schedule, showing or saving a change,
starting an event, pausing, the login item, opening Customize, quitting) it supplies through the
`App` trait, which the Mac implements in `CLIService.swift` (requests crossing as JSON through a
callback) and Windows and Linux in `crates/app/src/cli/service.rs`, which asks the platform's host
(`deepfield_desktop::host::Host`) for the rest. `render`'s arguments become a plan in the core
(`crates/core/src/cli/render.rs`); `RenderCommand` renders and encodes it. Golden files in
`crates/core/src/cli/golden/` pin every help text and completion script per platform.

Commands that read or change state (`CLIService`) are sent as JSON to the running app over a
`CFMessagePort` (`CLIServer`, started at launch) and run on its main thread, so changes show at
once and `--fade` can use the schedule's transitions. When nothing answers, the same code runs
in the command's own process on the saved settings, and commands that need the live wallpaper
(pause, event) fail. `ConfigKeys` maps `KEY=VALUE` onto the saved format through the core
(`crates/core/src/keys.rs`, which the Windows command shares): values are parsed as the type the key
already holds (hex for colors), read by the lenient loader without the saved settings'
migrations, and a value it rejects is an error. `scene` goes through the scene switch, so a
scene's own image settings come with it. `render` runs offscreen in the command's process (`RenderCommand`) and writes stills
through ImageIO, videos through AVFoundation, GIFs and PNG sequences; Live Earth's clock follows
the scene's in videos, so `--speed` time-lapses its day.

Try it from a build without installing: `build/DeepField.app/Contents/MacOS/DeepField status`
(a command as the first argument works too). Testing `set` and friends changes your real
settings, so `defaults export com.narrowstacks.DeepField backup.plist` first.

## Logging

Both apps write one log for bug reports, kept by the core (`crates/core/src/log.rs`): `deepfield.log`
in `config_store::try_log_dir()` (`~/Library/Logs/DeepField`, `%LOCALAPPDATA%\DeepField\Logs`,
`$XDG_STATE_HOME/deepfield`), rotated once into `deepfield.1.log` at 1 MB. Rust code logs with
`log_error!`, `log_warn!`, `log_info!` (a notable event, kept in the simple log) and `log_debug!`
(Detailed Logs only); Swift with `Log.error`, `.warning`, `.event` and `.detail`
(`Support/Log.swift`, through `df_log`). A level that's off costs one atomic load. Each call site
writes a burst of five lines and then one a minute, with a count of those skipped, so a message
repeated every frame can't flood the file. Only the apps start the file (`log::start`,
`Log.start()`); the command line and dev flags print to stderr as before.

Every line goes through `log::scrub`, which shows the home folder as `~` and hides a number after
`latitude`, `longitude` or Live Earth's place keys, but don't rely on it: never log a place or a
whole config. `crates/core/src/diagnostics.rs` makes Copy Diagnostics' text, its settings summary naming
the changed settings without their values. The core's panics go to the log too: through the C
interface's guard on the Mac (`crates/ffi/src/guard.rs`), and through the panic hook in `crates/app/src/lib.rs`
on Windows and Linux, where a panic nothing catches also puts the desktop picture back (Windows)
and shows a message with the log's path.

## Dev command line

`just df <flags>` runs any of these on the right binary, with `DYLD_FRAMEWORK_PATH` set for the
Mac's.

```bash
.build/release/DeepField --snapshot out.png --time 444 [--size 3440x1440] [--scene wormhole] \
    [--preset Synthwave] [--config '{"galaxyType": "barred", "darkMatter": false}'] [--no-events] \
    [--demo 1:440]                                            # force event kind 1 to start at t=440 s
# --preset takes a palette preset (Synthwave) or a color preset of the chosen scene
# (--scene gasGiant --preset Neptune); see crates/core/src/color_presets.rs.
.build/release/DeepField --benchmark [--scene galaxy] [--size 3440x1440] [--frames 120] [--warmup 10] [--bench-out runs.json]
.build/release/DeepField --list-events 60 --scene wormhole   # when events fire (seed 1)
.build/release/DeepField --mobile-export outdir [--device 17-pro-max|1179x2556] [--live] [--smooth] \
    [--phone-pixel 4] [--zoom 1.2] [--shift 0.05] [--speed 2] [--scene comet] [--defaults]
.build/release/DeepField --check-live still.HEIC movie.MOV   # pairing metadata, loads as a Live Photo?
build/DeepField.app/Contents/MacOS/DeepField --customize   # open the Customize window at launch
.build/release/DeepField --fetch-live-earth                 # download Live Earth's clouds and aurora forecast now
.build/release/DeepField --snapshot out.png --scene liveEarth --earth-timelapse 7200 --time 6 \
    --config '{"earthFreezeTime": true, "earthFrozenTime": 1794787200}'   # 12 hours after the frozen moment
build/DeepField.app/Contents/MacOS/DeepField --check-picker outdir -captureTab 0   # drive the color wells, check the preview follows
build/DeepField.app/Contents/MacOS/DeepField --capture-ui out.png -captureTab N -captureScene name [--defaults]   # image of the window (N: 0 Scene, 1 Sky, 2 Image, 3 System, 4 Phone, 5 Schedule)
defaults write com.narrowstacks.DeepField debug -bool true     # log bake times, fps, pause/resume
.build/release/DeepField --preset-roundtrip out.deepfield [--scene ...] [--config ...]   # write a preset file, read it back, compare
.build/release/DeepField --preset-check file.deepfield         # load a preset file the way Import does
.build/release/DeepField --check-customization                 # per-scene reset, tilt and image settings, on plain configs
.build/release/DeepField --check-schedule                      # the schedule's calendar through DST, running it, and the status line on this app's configs
.build/release/DeepField --snapshot out.png --defaults --scene galaxy --transition-from ringedPlanet:0.5:blackHole
    # halfway through a schedule transition (dissolve, crossfade, pan, driftAway, warp, blackHole)
build/DeepField.app/Contents/MacOS/DeepField --welcome          # show the first-launch guide
build/DeepField.app/Contents/MacOS/DeepField --capture-welcome out.png -welcomeStep N [--defaults]   # image of guide step N (0 to 3)
```

A `.deepfield` preset is JSON: `{"format": "deep-field-preset", "version": 1, "name": ..., "config": {...}}`,
where `config` holds the same keys as the saved settings. It's read with the same lenient decoder,
so missing or unknown keys fall back to defaults.

`--defaults` starts from the default settings instead of your saved ones (for `--capture-ui`
too, which never saves or touches desktop pictures). `--mobile-export` always writes the
portrait still as `<name>.png`; with `--live` it also writes the Live Photo pair, prints its
pairing metadata, checks that PhotoKit loads it as a Live Photo (without touching the library),
and writes `<name> preview.mp4`, the loop played three times.

### Parity with the Windows port

Both apps draw from the one Rust core (`crates/core/`), but the Mac reaches it through its Swift config
model and its own Metal renderer, so `scripts/parity/compare.py` checks that the two apps hand the
GPU the same thing. It renders every listed scene at a few times with
both (`--snapshot X.png --uniforms X.json`; `--uniforms` also writes every buffer the frame bound,
as floats, recorded by `Dev/UniformTap.swift` and `crates/render-wgpu/src/uniform_tap.rs`) and reports each
field that differs by name, and frames that differ in more than 1% of pixels. Build both first:

```bash
just swift port
just parity [--scenes galaxy,pulsar] [--times 10,300] [--out dir]   # scripts/parity/compare.py
```

CI runs it on every pull request. A difference that's meant to be there goes in
`scripts/parity/known.json` with its reason.

Snapshots are deterministic, so comparing `md5` of a set of them before and after a change shows
whether the output moved. Scene events keep firing with `--no-events` (that flag only turns off
the shared sky events), so check `--list-events` when you want a calm frame. Event kind ids for
`--demo` are listed in `crates/core/src/events.rs` (and `--list-events` prints them).

`--benchmark` renders every listed scene (or just `--scene`, hidden ones included) offscreen at
3440x1440 and the configured pixel size. Per scene it prints the GPU time of a bake (ray trace
plus sky pass, mean of 3 after a warm-up), the mean and max GPU time per frame over 120 frames
starting at t = 300 s (`--time`) after 10 dropped ones (`--warmup`), and the CPU time spent
encoding each frame. `--bench-out FILE.json` also writes every timed frame, for the script below.

### Comparing performance

One `--benchmark` run can't tell whether a change made a scene faster. Another app on the GPU, a
clock change or a cold start moves a run by more than most shader edits do: a Windows session once
measured an Eclipse baseline while the GPU ran 2 to 3 ms slow per frame, and reported a 15% speed-up
for a change that was really 2% slower. `scripts/bench/ab.py` compares a baseline (A) with a
candidate (B) in a way that survives that:

- It runs A and B in turns, each in a fresh process, alternating which goes first (AB, BA, AB...),
  after one untimed run of each, so a slow patch on the GPU hits both alike.
- Each run drops `--warmup` frames (30 by default) and times `--frames` more (120); the run counts
  as their median GPU time. On wgpu, `--metric wall` measures wall time with the GPU drained.
  On the Mac, `--metric wall` measures CPU encoding time, and `--metric state` isolates the CPU
  work to build the scene buffers. Each state sample averages 20 calls at one scene time.
  Both Mac builds must write `state_ms` to compare that metric.
- Each round pairs an A run with the B run beside it. The verdict comes from the rounds' B/A
  changes: their median, with a 95% interval that assumes nothing about the noise (the sign
  test's, which needs at least 6 rounds; 10 is the default). B counts as faster or slower only when
  the whole interval clears `--min-effect` (1% by default); an interval that excludes no change but
  reaches inside 1% says "likely", and one that includes no change says the difference is noise.
- It prints how far A's own runs spread, so a test taken while the GPU was busy says so.
- `--pixels` also renders both sides at a few sizes and times (`--pixel-sizes`, `--pixel-times`)
  and every value of the settings that pick shader paths (Eclipse's four worlds; `--vary KEY=V1,V2`
  for others) and reports any frame that differs, so an optimization can show it changed nothing.
  It exits with 3 when a frame differs.

For a change to the shaders alone, one build can run both versions: build with the `dev-shaders`
feature (it translates the Metal named by `DEEPFIELD_METAL` at startup; the Mac app reads that
folder's `metal/` too), and `--base REF` runs A with the shaders at that git ref and B with the
working tree's:

```bash
cargo build --release --features dev-shaders -p deepfield     # Windows: crates\windows\scripts\dev.ps1 -DevShaders
scripts/bench/ab.py --base main --scene eclipse --size 3840x2160 --pixels
swift build -c release && scripts/bench/ab.py --base main --scene eclipse --size 3440x1440   # the Mac's (sets DYLD_FRAMEWORK_PATH itself)
```

For a change anywhere else (the core, the renderer), build the baseline in a worktree and pass both
binaries; a Mac binary there reads its worktree's shaders:

```bash
git worktree add ../deep-field-base main
(cd ../deep-field-base && cargo build --release -p deepfield)
scripts/bench/ab.py --a ../deep-field-base/target/release/deepfield --b target/release/deepfield --scene eclipse
```

With nothing to compare (no `--b`, `--b-shaders` or `--base`), A and B are the same build, which
measures the noise floor: the verdict should be no difference, and the interval shows how small a
change this machine can see. Close other GPU work first (browsers, video, games), keep a laptop on
power, and give a small change more `--rounds`. `--json OUT` writes every number, `--keep DIR` the
runs and frames. CI runs the script end to end on both apps, and its tests
(`python3 -m unittest scripts/bench/test_ab.py`), but a shared runner's timings decide nothing.

## Releasing

The version lives in `VERSION`, and each release has a section in `CHANGELOG.md`. User-facing
notes go under `## [Unreleased]` as changes land. To ship:

1. Set `VERSION` (for example `0.2.0`) and rename `Unreleased` to `## [0.2.0] - <date>` (CI
   checks a section exists for `VERSION`). Commit and push `main`.
2. Push an annotated tag: `git tag -a v0.2.0 -m "Deep Field 0.2.0" && git push origin v0.2.0`.

The [Release workflow](../.github/workflows/release.yml) then builds a universal app on a
GitHub-hosted macOS runner, signs it with the Developer ID certificate, packages and notarizes the
DMG, signs a Sparkle appcast, and publishes both to a GitHub release. Installed copies pick up
the new version from `releases/latest/download/appcast.xml`. A tag with a suffix
(`v0.2.0-beta.1`) becomes a prerelease, which the update feed skips. The GitHub release shows the
version's `CHANGELOG.md` section as Markdown; the update window shows it as plain text, with links
reduced to their text and code spans quoted (`scripts/release/plain-notes.sh`).

For a full release, the workflow then pushes an empty `[deploy]` commit to
narrowstacks/deep-field-website so the website rebuilds with it. If that step fails, push
`chore: ship Deep Field 0.2.0 [deploy]` there by hand.

Running the workflow by hand (Actions > Release > Run workflow, or `gh workflow run release.yml
--ref BRANCH`) is a dry run of all of it: the signed and notarized DMG, both Windows installers,
both Linux archives and the two appcasts, kept as workflow artifacts. It makes no release and
leaves the website alone.

[CI](../.github/workflows/ci.yml) builds every push and pull request on GitHub-hosted runners.

Secrets the release needs: `APPLE_DEVELOPER_ID_P12_B64` and `APPLE_DEVELOPER_ID_P12_PASSWORD`
(the Developer ID Application certificate), `APPLE_NOTARY_API_KEY_B64`, `APPLE_NOTARY_API_KEY_ID`
and `APPLE_NOTARY_API_ISSUER_ID` (an App Store Connect API key for notarization), and
`SPARKLE_ED_PRIVATE_KEY` (the update signing key; its public half is `SUPublicEDKey` in `scripts/build-app.sh`),
and `WEBSITE_DEPLOY_TOKEN` (pushes the website's deploy commit).

## App icon, logo and media

The icon lives in `Design/Icons/AppIcon.png`, and `scripts/build-app.sh` turns it into `AppIcon.icns`. The
scripts that generated it and the other candidate icons are in `Design/Icons/` (see its README).

The wordmark, banner and every image and loop in the README and `docs/gallery.md` are rendered by the app itself and
regenerated with one command (needs Python 3 with numpy and Pillow, and ffmpeg):

```bash
just media
```

See [`Design/Brand/README.md`](../Design/Brand/README.md) for what it makes and
[`site-assets/README.md`](site-assets/README.md) for the website kit (heroes, social cards,
favicons, gallery, MP4 loops, copy). Longer, higher quality videos belong on a release as
attachments rather than in the repo.
