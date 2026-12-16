# Deep Field for Windows

A port of Deep Field to Windows 10 and 11: the same scenes, drawn live behind the desktop icons
on every monitor. Rust and wgpu (Direct3D 12), with the Metal shaders translated to WGSL.

This is an early port. All 21 listed scenes run, and their snapshots match the macOS reference
renders in `docs/media/gallery`. Mac-only: the Live Photo half of the phone export, which needs
Apple's frameworks, and Focus filters and Shortcuts actions, which come from App Intents.

Aurora from Orbit and Live Earth read the Earth maps in `Resources\Earth`: from an `Earth`
folder beside the executable, or, for a build in the repo, found by walking up from it. Live
Earth fetches the latest cloud map and aurora forecast in the background while it shows, and a
frozen moment in the past fetches that day's real clouds; all of it is cached in
`%APPDATA%\DeepField\LiveEarth`. Command-line renders never fetch the live maps (they use the
bundled copies, or the cached ones with `--live-earth-cache`), but do wait for a past moment's
clouds.

The downloads trust the bundled web roots plus the certificates Windows trusts, and go through
the proxy in the `HTTPS_PROXY`/`ALL_PROXY` environment variables (minus `NO_PROXY`), else the
fixed proxy in Settings. A proxy configured only by a PAC script or "automatically detect" isn't
read; set `HTTPS_PROXY` for those. SOCKS proxies are not used.

With Use this PC's location on (`homeFromDevice`), the wallpaper asks Windows' location service
for the place to keep in view: at launch, when the option is turned on, and on the Customize
window's Update (`src/location.rs`). It needs Location services, and Let desktop apps access your
location, on in Settings > Privacy & security > Location; Windows 11 24H2 and later ask the first
time. Windows finds a PC from the networks around it through a Microsoft service, so a blocked
connection or DNS filter means no fix. How the last request went is in `location.json`.

## Install

Each release has `DeepField-<version>-Windows-x64.exe` and, for Windows on Arm, `-Windows-arm64.exe`; either installs for your account alone (no administrator
prompt) into `%LOCALAPPDATA%\Programs\Deep Field`, adds a Start menu entry, and can start Deep
Field when you sign in and put `deepfield` on your PATH. Installed copies update themselves with
[WinSparkle](https://winsparkle.org): it checks once a day (it asks first), and the tray menu has
Check for Updates. Uninstall from Settings > Apps; your settings in `%APPDATA%\DeepField` stay.

## Build and run

You need Rust (stable, MSVC toolchain), and [just](https://github.com/casey/just)
(`winget install Casey.Just`) for the shortcuts in the repo's `justfile`.

```powershell
just run                                 # the same as: crates\windows\scripts\dev.ps1 -Run
crates\windows\scripts\dev.ps1 -Run      # build everything, restart the wallpaper (-DebugBuild, -Test too)
```

The repo has two Cargo workspaces, and building one never rebuilds the other: `Cargo.toml` at the
repo root holds this crate, the scene logic (`crates/core/`), the renderer (`crates/render-wgpu/`) and the
desktop shell's platform-free half (`crates/desktop/`), and builds into the root's `target` folder; the
Customize window (below) is `crates/customize`, with a `target` folder of its own. `dev.ps1` builds
both with the same profile (release, or debug with `-DebugBuild`), prints each program's path and
timestamp, and fails if either build does. To build just the root workspace:

```powershell
cargo build --release
.\target\release\deepfield.exe launch
```

That builds two programs: `deepfield.exe`, the command line (a console program), and
`deepfield-wallpaper.exe`, the wallpaper itself (a windowed program, so starting it at login opens
no console). `deepfield launch` starts the wallpaper and returns once it answers; `deepfield` with
no arguments lists the commands. For a build to hand out, use `cargo build --profile dist` (thin
LTO; plain release builds skip it to stay quick).

The same workspace also builds on macOS, without the wallpaper, tray, commands or other Win32
calls: `cargo build --release` and `cargo test --workspace --lib` there give the scene logic, the
renderer (Metal) and the developer flags, so
`./target/release/deepfield --snapshot out.png --defaults --scene galaxy` on a Mac renders the
same frame as the Mac app's `--snapshot`. On Linux it also builds the X11 host (`crates/linux/`): the
wallpaper in a desktop-type window per display under the desktop icons, a StatusNotifierItem tray
icon, the control socket in `$XDG_RUNTIME_DIR/DeepField`, an XDG autostart entry for `deepfield
login`, ffmpeg for `render`'s video and still formats past PNG, and the same command line as here.
CI builds and lints it on Linux for every pull request.

A tray icon appears in the notification area: take the scene off the desktop and put it back
(Show on Desktop), pause, pick a scene, preset or pixel size, turn the schedule on or skip ahead,
use the scene on the lock screen, reopen the welcome guide, open the settings file, or quit.
Starting it again while it runs opens the Customize window. Settings live in
`%APPDATA%\DeepField\config.json`, with the same keys as the macOS app's saved config, so a
config exported from a Mac reads here. Edits to the file show up within a second.

The wallpaper draws only what someone can see, like the Mac's: each display stops while windows
cover all of it (checked five times a second by subtracting the opaque windows above the desktop
from the display, since Windows has no occlusion state for a window behind the icons), and every
display stops while the displays sleep, the session is locked, or another user has the console
(`src/visibility.rs`). It drops to 12 fps with battery saver on. `DEEPFIELD_IGNORE_OCCLUSION=1`
keeps it drawing under windows, and `DEEPFIELD_TRACE=1` prints each stop and start.

The wallpaper and the Customize preview ask for the low-power GPU (the integrated one on a
laptop with two), so the discrete GPU can stay asleep; snapshots, renders and the benchmark ask
for the fast one. `DEEPFIELD_GPU=high` or `low` overrides that for any process, and the log
names the adapter chosen. Windows' own per-app GPU choice (Settings > System > Display >
Graphics) has no effect, because wgpu picks the adapter, so `DEEPFIELD_GPU` is the override.

## Customize window

`deepfield-settings.exe` is the Customize window, after the macOS one: a live preview of the
current look with the scene gallery under it, and Scene, Sky, Image, System, Phone and Schedule
sections beside it. It's built with [GPUI](https://www.gpui.rs) through
[gpui-kit](https://github.com/longbridge/gpui-kit), in its own crate so GPUI's dependencies stay
out of the wallpaper's build:

```powershell
cd crates/customize
cargo build --release
.\target\release\deepfield-settings.exe
```

It changes `%APPDATA%\DeepField\config.json` and picks up changes made there by the tray menu,
the command line or by hand. While the wallpaper runs, the window sends it the settings it changed
over the command line's pipe, and the wallpaper applies them and saves, so it is the only writer
and two changes made at once both stay; otherwise the window reads the file again, applies its
changes on top and saves (written whole and renamed into place, so nobody reads half a file).
The preview renders with the same library as the wallpaper, on a thread of its own. Only one
copy runs; opening it again brings the window forward. Ctrl+1 to Ctrl+6 pick a section and
Ctrl+[ and Ctrl+] step through the scenes. Everything it asks of Windows goes through
`crates/customize/src/platform.rs`, which calls the host (`deepfield::host()`, here `deepfield-windows`);
on Linux the same calls reach `deepfield-linux`.

The tray menu's Customize item starts `deepfield-settings.exe` from the wallpaper's own folder,
falling back to `crates\customize\target\<profile>` of the same profile while developing (a debug
wallpaper never opens a release Customize window; when that copy is older than the wallpaper, the
log says so, and `dev.ps1` rebuilds both). The installer puts
`deepfield.exe`, `deepfield-wallpaper.exe` and `deepfield-settings.exe` side by side. The
System section's start-at-login switch adds a `Deep Field` value under
`HKCU\Software\Microsoft\Windows\CurrentVersion\Run` pointing at `deepfield-wallpaper.exe`
(found the same way).

The Presets menu under the section picker saves the current look under a name, applies, renames
and deletes presets, and imports and exports `.deepfield` files, the same files the Mac app reads
and writes. Presets live in `%APPDATA%\DeepField\presets.json` (the Mac's own list format), and
the tray menu lists them too; its Save, Import and Export open this window with that dialog
showing (asked through a `customize-request` file in the same folder).

The Schedule section rotates through presets and scenes, or switches at set times on chosen
days, each switch moving into the next with one of the Mac's transitions. It's kept in
`%APPDATA%\DeepField\schedule.json`, in the Mac's format; the wallpaper runs it (the tray menu
can turn it on and skip ahead) and records each switch in `schedule-state.json` for the status
line.

Show Me buttons (beside Supernovae and Comets, and under each scene's Events) start an event
now, in the preview and the running wallpaper at once: the start goes through `demo.json` as
wall-clock time, since the two programs keep their own clocks. A supernova or comet that would
be hidden behind the scene, or lost in a bright sky, says so instead, as on the Mac.

The first launch opens the welcome guide in this window instead, as on the Mac: pick a scene, try
a few looks, then Set as Wallpaper. The desktop stays as it was until then (Not Now leaves it
alone; Show on Desktop, in Customize's System section or the tray menu, turns it on later, and
Customize keeps a line with a Set as Wallpaper button at the top while it's off). The guide's
choice and whether it has been seen are kept in `%APPDATA%\DeepField\app-state.json`, the Windows
stand-in for the Mac's defaults, which the wallpaper reads. A first launch is one with none of the
settings files there yet. The guide counts as seen once one of its last buttons is clicked: closed
with the X, it opens again the next time Deep Field starts, while the desktop is still off. The
tray's Welcome Guide item opens it again, and `deepfield-settings --welcome` opens it directly,
in the open window if there is one. A `customize-request` more than 15 seconds old when the
window starts is left by a start that failed, and ignored.

The System section's Lock screen switch keeps a still of the scene as the Windows lock screen
picture (dithered like the wallpaper, or smooth), re-rendered a few seconds after the look
changes. The Mac does this through the desktop picture, which its lock screen shows; Windows has
a lock screen picture of its own, set through WinRT's `LockScreen`, one for every display, at the
primary display's size. The wallpaper does the work and keeps a copy of the picture it replaced
in `%APPDATA%\DeepField\Lock Screen`, which goes back when the switch is turned off, or on
uninstall (the uninstaller runs `deepfield lock-screen restore` after quitting the wallpaper).
Quitting leaves the still, since the switch stays on and the next launch would set it again. A
picture chosen in Windows' settings meanwhile is left alone until Set Now. Its status for this
window is in `lock-screen.json`.

Setting a picture turns Windows spotlight off, and there is no supported way for an app to turn
it back on, so the spotlight picture showing when the still replaced it comes back as a fixed
picture; turn spotlight on again in Settings > Personalization > Lock screen. The wallpaper notes
whether spotlight was on (the `RotatingLockScreenEnabled` value under
`HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager`, only read, since
Microsoft doesn't document it), and when it seems to have been, the restore's status suggests
turning it back on.

The still is recognized by its bytes as Windows hands them back. If Windows hands back different
ones later, the still looks like a picture of the user's: turning the switch off then leaves it
showing, and Set Now keeps it as the one to put back. The earlier copy is never deleted in either
case; it is moved aside in the same folder as `original-<seconds since 1970>.<ext>`. Only a
moved-aside copy whose bytes another moved-aside copy holds is ever deleted.

Narrator and Voice Access see every control by name, role and value, after the Mac's
VoiceOver labels. GPUI reports an element to UI Automation only when it has an id and a role,
so custom-drawn controls set both, and text goes through `controls::readable`. The keyboard
reaches every control too: Tab stops at each one, with an accent ring while it has the focus,
and Space or Enter presses it. A segmented picker, the color presets and the scene gallery are
one Tab stop each, the picked item, and the arrow keys pick within them; a stepper's arrow keys
step it. Gaps left in gpui-component: its popup menus and color pickers don't answer Invoke or
Expand (Enter on the focused control works), sliders report the bare number without its unit,
and status changes aren't announced as they happen.

The Phone section recomposes the scene in portrait for an iPhone (each model's screen size, or a
custom one), with its own zoom and subject height, previewed on the stage with the Lock Screen
clock over it. Save Still writes the PNG, and Save Loop a 3-second H.264 MP4 whose end dissolves
into its start (cell by cell along the dither pattern, so every cell keeps a palette color),
written with Media Foundation and the GPU's video encoder when there is one. The Mac pairs that
loop with the still as a Live Photo; the HEIC, the QuickTime pairing metadata and Add to Photos
need Apple's frameworks, so they stay Mac-only.

## Command line

`deepfield` has the Mac's commands: `status`, `scene`, `scenes`, `get`, `set`, `keys`, `reset`,
`presets`, `preset`, `events`, `event`, `on`, `off`, `toggle`, `pause`, `resume`, `schedule`,
`login`, `customize`, `render`, `launch`, `quit`, `install`, `completion`, `version` and `help`,
plus `lock-screen restore`, Windows' own, which puts back the lock screen picture the still
replaced. `deepfield help COMMAND` explains each.

```
deepfield scene galaxy galaxyType=barred --fade 4 --style warp
deepfield set bloom=0.6 palette.core=#ffd27a
deepfield render video loop.mp4 --duration 8 --loop
deepfield completion powershell >> $PROFILE
```

The commands work on the settings files, which the wallpaper and the Customize window watch. What
only the running wallpaper knows or can do goes to it through a named pipe (`src/control.rs`):
whether it's paused, its current settings, a change shown with a transition (`--fade`), and
quitting. Only its owner can open the pipe, and its messages and framing (`crates/desktop/src/control.rs`)
know nothing of pipes, so another transport can carry them. A settings change is
sent to it as the keys that changed, so it shows at once, lands on whatever changed meanwhile, and
the wallpaper is the one that saves it; when it isn't running, the command reads the file again,
applies its change on top and saves it for the next launch, as on the Mac. `render` writes PNG,
JPEG, TIFF and BMP stills (through WIC), H.264 or HEVC MP4 (Media Foundation), animated GIFs and
PNG sequences; HEIC, QuickTime and ProRes need Apple's frameworks. `install` puts the program's
folder on your user PATH (`--remove` takes it off), and `completion` prints PowerShell, bash, zsh
or fish completion.

The developer flags are still there as the first argument (`deepfield help dev` lists them):

```
deepfield --snapshot out.png --defaults --scene blackHole --size 1720x720 --time 300
deepfield --benchmark --defaults --scene gasGiant --size 3840x2160
deepfield --mobile-export outdir --device 17-pro-max --live --defaults --scene comet
deepfield --list-scenes
deepfield --check-shaders
```

`--snapshot` takes `--config FILE`, `--preset NAME|FILE`, `--no-events` and `--demo NAME:START` (repeatable, or comma-separated) like the macOS dev
command line. Snapshots are deterministic (events use seed 1), so they can be compared with the
Mac's. `--lock-screen` (or `--lock-screen-smooth`) renders the lock screen still as it would be
set, at `--size`. `--transition-from SCENE:PROGRESS[:STYLE]` renders a frame that far (0 to 1) into a
schedule transition from SCENE to the configured look (styles: dissolve, crossfade, pan,
driftAway, warp, blackHole, random; dissolve by default), with seed 1 like the Mac's.
`--mobile-export OUTDIR` writes the Phone section's still as `<name>.png` (`--device` takes a
model key or `WIDTHxHEIGHT`; `--smooth`, `--phone-pixel N`, `--zoom`, `--shift` and `--speed` as
on the Mac); `--live` adds the loop as `<name>.mp4` and `<name> preview.mp4`, the loop three
times. `cargo test --lib -- --ignored movie` writes a loop and decodes it back to check it.
`--benchmark` reports GPU time per frame from timestamp queries; keep it under about 2 ms. To tell
whether a change made a scene faster or slower, compare it with `scripts/bench/ab.py` (interleaved
runs and a noise check; see "Comparing performance" in `docs/DEVELOPMENT.md`), not two single runs.
In a build made with `crates\windows\scripts\dev.ps1 -DevShaders` (the `dev-shaders` feature, left out of
releases), `DEEPFIELD_METAL=shaders` translates the Metal shaders at startup instead of using the
copy built in, and `DEEPFIELD_SHADERS=render-wgpu\wgsl` reads the bindings from that folder (both
from the repo root), so shader edits show up without a rebuild. `DEEPFIELD_TRACE=1` prints startup progress, and
`WGPU_BACKEND=vulkan` picks Vulkan instead of Direct3D 12 (at the time of writing NVIDIA's Vulkan
driver crashed building a pipeline here).

Shaders compile with DXC when `dxcompiler.dll` and `dxil.dll` sit beside the program or in a
Windows SDK (`C:\Program Files (x86)\Windows Kits\10\bin\<version>\x64`), and with the much
slower FXC otherwise (Eclipse alone takes about 10 seconds), so the installer ships
both DLLs. Each scene's pipeline still takes about half a second to translate, so the wallpaper
and the Customize window compile every scene in parallel at startup (`Renderer::warm`), the
current one first: all of them are ready in about two seconds.

## How it fits together

Four crates in one Cargo workspace (`Cargo.toml` at the repo root), so the parts with no Windows
code can be shared with a Linux port:

- `crates/core/` (`deepfield-core`): the scene logic, with no platform or GPU code. The
  config, presets and schedule, events and sky cover, astronomy, and each scene's per-frame
  parameters, as the buffers the shaders read.
- `crates/render-wgpu/` (`deepfield-render`): the wgpu renderer, the translated shaders,
  offscreen captures, the Earth maps and Live Earth's feeds, and the platform-free halves of the
  lock screen still and the phone export.
- `crates/desktop/` (`deepfield-desktop`): the desktop shell without the platform, for
  Windows and the Linux port to share: the command line's requests to the running wallpaper and
  their framing over any transport, the frame loop's pieces (each display's pane over its view,
  transitions, pacing and the pause policy), what the wallpaper's loop does about a tray click, a
  request, a settings file changing or the schedule (`wallpaper_loop`, tested without a window),
  the lock screen still's state (behind a `LockScreenImage` the platform supplies), the tray menu's items and actions, the
  `render` command's frames and encoders (behind an `Mp4Writer`), the location provider,
  finding the app's programs and editing a PATH, and `host::Host`: everything the command line and
  the Customize window ask of the platform, in one trait.
- `crates/app/` (`deepfield`): the platform-free app, which builds `deepfield.exe` and
  `deepfield-wallpaper.exe`: the command line, the developer flags, the phone export's movie,
  logging and panic setup, and the programs' entry points, each calling into the host. It
  re-exports the core and renderer's modules, so `deepfield::config` reads as before.
- `crates/windows/src/` (`deepfield-windows`, this folder): the Windows host, `Windows`, which implements
  `Host` and nothing else the app calls: the wallpaper windows and their loop, drawing the tray
  menu, login item, the location service, updater, the named pipe, and the Win32 and WinRT halves
  of the schedule's calendar, the lock screen picture, still formats (WIC) and the MP4 writer
  (Media Foundation). `crates/linux/` is the Linux host beside it.
- `crates/customize/` (`deepfield-settings`): the Customize window, below. It builds on
  `crates/app/`, and reaches Windows only through the host.

Run `cargo test --workspace` to test them all.

- `crates/render-wgpu/src/renderer.rs` follows `Rendering/Renderer.swift`: the one-time ray bake and sky
  pass (compute), the scene's fragment pass, bloom, and a present pass that scales the frame up
  with nearest-neighbor filtering (DWM would smooth a stretched swap chain).
- The shaders are the Mac's Metal, translated to WGSL by `crates/msl2wgsl/` when
  `crates/render-wgpu/build.rs` runs, so they're written once for both apps. `crates/render-wgpu/wgsl/` holds
  each module's bindings; its README covers the modules, the translation and the Metal it doesn't
  take. Bake
  lookups that Metal packs into 16-bit normalized textures are float textures here, since WebGPU
  can't write those formats from a compute shader.
- `crates/core/src/config.rs`, `camera.rs`, `planets.rs`, `star_system.rs`, `events.rs`, `palette.rs`
  and `scene_params.rs` are the scene model both apps run (the Mac reaches it through `crates/ffi/`).
- `crates/windows/src/wallpaper.rs` hosts a child window per monitor behind the icons. Explorer splits off a
  WorkerW window when Progman gets message 0x052C; before Windows 11 24H2 that WorkerW is
  top-level and the wallpaper is parented to it, and from 24H2 on it's a child of Progman and
  the wallpaper goes into Progman just below the icon view.

## Porting a scene

1. Add the scene's fragment entry point to the `frame` module in `MODULES`
   (`crates/msl2wgsl/src/lib.rs`); its Metal translates on the next build (see
   `crates/render-wgpu/wgsl/README.md`).
2. Its builder is in `crates/core/src/scenes/<scene>.rs`, which the Mac uses too (the dispatch in
   `crates/core/src/scene_params.rs` calls it).
3. Check its fragment entry in `Renderer::fragment_name`.
4. Render a snapshot at the gallery's moment and settings (the `SCENES` list in
   `Design/Brand/media.py`; `--size 960x600`, pixel size 3) and compare it with
   `docs/media/gallery/<scene>.png`.

## Packaging and releases

`pwsh crates\windows\scripts\package.ps1` builds the three programs with the dist profile and stages
them in `crates\windows\dist\stage` with the DXC DLLs and WinSparkle (each a pinned release, checked
against its SHA-256; wgpu needs DXC 1.8.2502 or newer), the Earth maps, the license and an
icon made from `Design\Icons\AppIcon.png`. It renders every scene with the staged
`deepfield.exe` and that DXC (`check-scenes.ps1`, in both formats a scene can draw to), failing
on any error (the Windows workflow does the same with FXC). It renders the installer's artwork
with the staged `deepfield.exe`: the Black Hole scene behind every page, at each size Inno Setup picks between by
DPI so the dither pixels stay sharp, and the app icon for its corner. It then builds
`crates\windows\dist\DeepField-<version>-Windows-x64.exe` with
[Inno Setup](https://jrsoftware.org/isinfo.php) from `installer\DeepField.iss`, in its dark style
with the scene dimmed into navy so the white text reads over it. It needs Inno Setup 7
(`winget install JRSoftware.InnoSetup`).

`-Arch arm64` makes `DeepField-<version>-Windows-arm64.exe` instead. It cross-compiles on an x64
machine (with the MSVC ARM64 build tools and `rustup target add aarch64-pc-windows-msvc`), takes
the arm64 DXC DLLs and WinSparkle, and renders the artwork and checks the version with a quick
`deepfield.exe` built for the machine itself, since the arm64 programs can't run there. That copy
renders every scene with the same DXC release's DLLs for the machine. The
release builds both; WinSparkle's feed lists the two installers, marked `windows-x64` and
`windows-arm64`, and each copy takes the one for its own architecture.

Signing: with `WINDOWS_SIGN_PFX_B64` and `WINDOWS_SIGN_PFX_PASSWORD` (a code signing
certificate) or the `AZURE_SIGNING_*` and `AZURE_*` variables (Azure Artifact Signing; the top of
the script lists them) set, the script signs the three programs and the setup with signtool.
Without them it warns and leaves them unsigned, and SmartScreen warns whoever runs the setup.

The Release workflow builds the installer on a GitHub-hosted Windows runner alongside the Mac
build, with those secrets when they're set. A job on the Mac runner then signs it for WinSparkle
with the same EdDSA key and `sign_update` as the Mac's appcast
(`scripts/release/appcast-windows.sh`), and adds the installer and
`appcast-windows.xml` to the release. The app reads
`releases/latest/download/appcast-windows.xml` and checks the signature with the Mac's public
key (`src/updater.rs`). WinSparkle asks the wallpaper to quit, then runs the setup silently,
which starts the new version when it's done. A Windows failure doesn't hold up the Mac release.

To rehearse an update without a special build, install the release candidate's setup, then point
that copy at a test feed: set `DEEPFIELD_APPCAST_URL` in the terminal that starts it, or the
string value `AppcastURL` under `HKCU\Software\DeepField` (what a copy started at sign-in
reads; the variable wins if both are set). Serve an appcast that offers a higher version
(`scripts/release/appcast-windows.sh` makes one) over http(s), then choose Check for Updates.
The log says when an override is in use, and a value that isn't an http(s) URL is ignored with a
log line. The feed is still checked against the same EdDSA key, so sign the test installer with
`sign_update`. Delete the override afterwards to go back to the release feed.

To try all of that before a tag, run the Release workflow by hand (`gh workflow run release.yml
--ref BRANCH`): it builds the installer and signs its appcast for that branch's `VERSION`, and
keeps both as the run's artifacts (`windows-installer`, `windows-appcast`) without making a
release or building the Mac app. CI builds and tests both crates on every pull request.
