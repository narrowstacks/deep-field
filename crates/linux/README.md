# Deep Field for Linux

A port of Deep Field to Linux: the same scenes, drawn live behind your windows on every
monitor. Rust and wgpu (Vulkan), with the Metal shaders translated to WGSL. It shares the scene
logic, renderer, command line and Customize window with the Windows port; this folder is the Linux
host (`deepfield-linux`), which implements `deepfield_desktop::host::Host`.

This is an early preview.

## What it needs

- **A Wayland compositor with layer-shell, or an X11 session.**
  - On Wayland the wallpaper is a `zwlr_layer_surface_v1` on the background layer of each output
    (namespace `deepfield`), which KWin (Plasma), Sway, Hyprland, niri, COSMIC, labwc, Wayfire and
    Cinnamon's Muffin keep under every window. It takes no clicks or keyboard focus, and it draws at
    the output's physical pixels through `wp_fractional_scale_v1` and `wp_viewporter`, so the
    dither stays sharp at 125% or 150%.
  - On KDE Plasma (Wayland or X11) a layer surface would cover the desktop's icons and widgets,
    since plasmashell's desktop is a surface on the same layer. So there the wallpaper installs a
    QML Plasma wallpaper plugin (`plasma/`, into `~/.local/share/plasma/wallpapers`) and selects it
    through plasmashell's scripting service. Each display's plugin asks `deepfield-wallpaper` for
    frames on 127.0.0.1 (with a random token), drawn offscreen at the shaded size and scaled up
    with nearest-neighbor filtering. Hiding the wallpaper or quitting selects each desktop's own
    plugin again, and the plugin shows the old picture while Deep Field isn't running. Plasma keeps
    a plugin's QML in memory, so a new version of it shows after plasmashell restarts (or the next
    login). plasmashell draws its desktop at a whole-number scale, so at 125% KWin scales the frame
    down a little.
  - On X11 the wallpaper is a window of type `_NET_WM_WINDOW_TYPE_DESKTOP` on each display, which
    EWMH window managers (Mutter, KWin, Xfwm, Openbox and the like) keep under every other window,
    below the desktop icons' own window.
  - GNOME's Mutter has no layer-shell, so on GNOME Wayland the wallpaper uses Xwayland, where the
    compositor may not keep it behind your other windows; the log says so, and with no X server
    at all it stops with an error.
  - `DEEPFIELD_BACKEND=plasma`, `=wayland` or `=x11` picks one instead of the session.
- **A Vulkan driver**, Mesa's or your GPU maker's. wgpu picks Vulkan on Linux
  (`WGPU_BACKEND` overrides it).
- **x86_64 or arm64**, with **glibc 2.35 or newer**: the release archives are built on Ubuntu
  22.04, so Ubuntu 22.04 and later and distributions of the same age work.
- A StatusNotifierItem tray for the menu: KDE and most panels show it, and GNOME shows it with the
  AppIndicator extension (Ubuntu ships it on).

Which desktops it has been tried on: KDE Plasma 6.6 on Wayland (CachyOS). The code is written
to the layer-shell and EWMH conventions above, but nobody has yet reported a run on the others, so
treat every other desktop as untried until it's listed here. CI builds and lints the Linux host and renders a
frame with Mesa's software Vulkan driver (lavapipe) on Ubuntu, which checks the renderer, not how a
desktop stacks the window.

## Not yet

- **GNOME on Wayland**: a Shell extension
  ([#261](https://github.com/narrowstacks/deep-field/issues/261)), and a periodic still until
  then ([#287](https://github.com/narrowstacks/deep-field/issues/287)).
- **Updating itself**: there is no updater, so download the new archive, or install with
  Homebrew (`brew install --cask narrowstacks/deep-field/deep-field`) and run `brew upgrade`. A
  Homebrew copy's notification says to run `brew upgrade`, and its login entry names Homebrew's
  link in its `bin` folder, which stays across upgrades. The tray says when one
  is out: once a day (and from **Check for Updates...**) the wallpaper reads the newest stable
  release's `appcast.xml`, and a newer version shows a notification and a **Version x.y.z is
  available...** item that opens its release page. **Check for Updates Automatically** in the
  tray menu turns the daily check off (kept as `checkForUpdates` in `app-state.json`). A failed
  check, offline say, is only logged and tried again an hour later.
- **Mac-only features**: the Live Photo half of the phone export (the loop saves as an MP4 and the
  still as a PNG), and Focus filters and Shortcuts actions.
- **The lock screen still on most desktops.** Show Scene on Lock Screen sets the `picture-uri` of
  `org.gnome.desktop.screensaver` through `gsettings`, which GNOME's lock screen shows, blurred,
  behind the clock; the original goes back when the switch is turned off. Other desktops have no
  setting a program can write, so there the still is made but not shown
  ([#285](https://github.com/narrowstacks/deep-field/issues/285) covers Cinnamon, MATE and Plasma).
  Unlike Windows, there is no `deepfield lock-screen` command.
- **Pausing while locked on every desktop.** The wallpaper stops drawing while the screen is
  locked, following the first screensaver service that answers on the session bus (GNOME's,
  Cinnamon's, MATE's, then the freedesktop one), and also logind's `LockedHint` for the session,
  which most lockers set (light-locker, xfce4-screensaver, KDE's). A locker that does neither keeps
  the wallpaper drawing under it.

It also stops drawing a display while windows cover all of it, as the Mac and Windows do
(`src/visibility.rs`). On Wayland a client cannot see other windows, so a display counts as covered
when the compositor stops answering its frame callbacks, which Sway, Hyprland, niri and the other
wlroots compositors do for a surface nobody sees. KWin answers anyway, so on Plasma the wallpaper
loads a small KWin script (`src/kwin_occlusion.js`) that sends it the windows on the current
desktop over D-Bus, and cuts them out of each display as on X11. The tray's Troubleshooting menu has Draw When Windows Cover the Desktop, and
`DEEPFIELD_IGNORE_OCCLUSION=1` does the same.

On battery power, or with the power-saver profile on, it draws at 12 fps or less (`src/power.rs`). It
listens on the system bus to UPower's `OnBattery` and to the `ActiveProfile` of
power-profiles-daemon (or tuned-ppd), so without those services it keeps the frame rate you chose.
The live wallpaper asks for the integrated GPU, and `DEEPFIELD_GPU=high` picks the discrete one.

## Install

Each release has `DeepField-<version>-Linux-x86_64.tar.gz` and `-Linux-arm64.tar.gz`. Nothing is
installed system-wide: unpack the archive anywhere you like and keep its files together, since each
program finds the others beside it.

```bash
tar xzf DeepField-*-Linux-*.tar.gz && cd DeepField-*/
./deepfield-wallpaper     # start it; the tray icon has the menu
./deepfield install       # link the deepfield command into ~/.local/bin
./deepfield login on      # start the wallpaper when you sign in
```

The archive holds `deepfield` (the command line), `deepfield-wallpaper`, `deepfield-settings` (the
Customize window), the `Earth` maps Aurora from Orbit and Live Earth read, the license, a short
`README.txt`, and a desktop entry and icon (from `assets/`). The Homebrew cask installs those two
under `~/.local/share`, with `Exec` set to Homebrew's `bin`, so Deep Field is in the app launcher;
an unpacked archive does not install them. `deepfield launch` starts the wallpaper from a terminal
and returns, and `deepfield customize` opens the Customize window; starting `deepfield-wallpaper`
again while it runs opens the Customize window instead, and the tray menu has Customize too.

`deepfield install` makes `~/.local/bin/deepfield` a symbolic link to the program (`--dir` picks
another folder, `--remove` takes the link out). Most distributions put `~/.local/bin` on the PATH
once it exists, after you log in again.

`deepfield login on` writes `$XDG_CONFIG_HOME/autostart/deepfield.desktop` (`~/.config/autostart`
by default) pointing at `deepfield-wallpaper`'s current path; `deepfield login off` removes it, and
the Customize window's System section has the same switch. Move the folder and you run
`deepfield login on` again.

To uninstall, run `deepfield login off` and `deepfield install --remove`, quit the wallpaper from
the tray (or `deepfield quit`), and delete the folder. Your settings stay in the folders below.

Each time the wallpaper starts, it registers `.deepfield` presets as a file type for you
(`application/x-deepfield-preset`): `$XDG_DATA_HOME/mime/packages/deepfield.xml` and a hidden
`$XDG_DATA_HOME/applications/deepfield-settings.desktop` (`~/.local/share` by default), so a
double-click in the file manager opens the preset in Customize. To uninstall, delete those two
files too.

Saving videos and the JPEG, TIFF and BMP stills uses `ffmpeg`, and the Customize window's Open
and Save dialogs use `zenity` or `kdialog`, when they're installed (`deepfield render` writes PNG,
JPEG, TIFF and BMP stills, H.264 or HEVC MP4 and animated GIFs; HEIC and QuickTime are Mac-only).
Without either, presets are imported and exported through the desktop portal's dialog, which
shows every file. Error dialogs use `zenity`, `kdialog` or `xmessage`.

## Where things are

| What | Where |
| --- | --- |
| Settings, presets, schedule | `$XDG_CONFIG_HOME/deepfield`, else `~/.config/deepfield` (`config.json`, `presets.json`, `schedule.json` and the rest; the same formats as the Mac and Windows) |
| Live Earth's downloaded maps | `$XDG_CACHE_HOME/deepfield/LiveEarth`, else `~/.cache/deepfield/LiveEarth` |
| The log | `$XDG_STATE_HOME/deepfield/deepfield.log` (and `deepfield.1.log`, the one before), else `~/.local/state/deepfield` |
| The control socket and lock files | `$XDG_RUNTIME_DIR/DeepField`, else a folder of yours under `/tmp` |

`deepfield logs` prints the log, and the tray's Troubleshooting menu opens the log folder and turns
on Detailed Logs. A relative path in an `XDG_*` variable is ignored, as the XDG spec says.

## Build from source

You need Rust (stable, through [rustup](https://rustup.rs)) and, for the Customize window, the
libraries GPUI links; the release workflow installs them like this on Ubuntu:

```bash
sudo apt-get install libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev
```

The wallpaper and command line need only `libxcb1-dev` (the Linux CI job installs just that). Then:

```bash
cargo build --release                         # deepfield and deepfield-wallpaper, in target/release
(cd crates/customize && cargo build --release) # deepfield-settings, in crates/customize/target/release
./target/release/deepfield-wallpaper
```

With [just](https://github.com/casey/just), `just run` does all three and `just package` builds the
release archive.

The Customize window has its own Cargo workspace, so building one never rebuilds the other. A
program looks for its siblings beside itself, and while developing falls back to the other
workspace's folder of the same profile. `scripts/release/linux.sh` builds all three with the `dist`
profile and packs the archive, as the Release workflow does on `ubuntu-22.04` and
`ubuntu-22.04-arm`.

`deepfield --snapshot out.png --defaults --scene galaxy` and the other developer flags work as
on the other platforms (`deepfield help dev`); without a GPU, Mesa's `mesa-vulkan-drivers` gives a
software one.

## How it fits together

- `src/backend.rs` picks Wayland or X11 at start; `src/screens.rs` makes and recovers a surface per
  display through it.
- `src/plasma.rs`: the Plasma plugin's package, its frame server and selecting it; `src/kwin.rs`:
  the KWin window script.
- `src/wayland.rs`: the compositor connection (sctk), the outputs, one layer surface per output with
  its fractional scale and viewport, and the frame callbacks the occlusion check reads.
- `src/x11.rs`: the X connection, the displays (RandR) and one desktop-type window per display, and
  the window list the occlusion check reads.
- `src/wallpaper.rs`: the loop, which waits on the display server's connection and a wake socket with the next
  frame's time as the timeout. What a tray click, a request or a settings file changing does is
  `deepfield_desktop::wallpaper_loop`'s; pacing, transitions and the pause policy are
  `deepfield_desktop`'s too.
- `src/tray.rs`: the StatusNotifierItem (`ksni`); `src/control.rs`: the Unix socket the command line
  and the Customize window reach the wallpaper through.
- `src/visibility.rs`, `src/power.rs`, `src/lock_screen.rs`, `src/schedule.rs` (the system time
  zone and clock format), `src/ffmpeg.rs`, and `src/host.rs`, which ties them to `Host`.
