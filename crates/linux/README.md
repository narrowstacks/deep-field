# Deep Field for Linux

A port of Deep Field to Linux: the same scenes, drawn live behind the desktop icons on every
monitor. Rust and wgpu (Vulkan), with the Metal shaders translated to WGSL. It shares the scene
logic, renderer, command line and Customize window with the Windows port; this folder is the Linux
host (`deepfield-linux`), which implements `deepfield_desktop::host::Host`.

This is an early preview.

## What it needs

- **An X11 session.** The wallpaper is a window of type `_NET_WM_WINDOW_TYPE_DESKTOP` on each
  display, which EWMH window managers (Mutter, KWin, Xfwm, Openbox and the like) keep under every
  other window, below the desktop icons' own window. On a Wayland session there is no such window
  type a client can use. Under Xwayland the wallpaper may run, but the compositor may not keep it
  behind your other windows; the log says so, and with no X server at all it stops with an error.
  Plasma 6.8 and GNOME 49 and later are Wayland only, so on them you need an older release of that desktop, or
  another desktop for now.
- **A Vulkan driver**, Mesa's or your GPU maker's. wgpu picks Vulkan on Linux
  (`WGPU_BACKEND` overrides it).
- **x86_64 or arm64**, with **glibc 2.35 or newer**: the release archives are built on Ubuntu
  22.04, so Ubuntu 22.04 and later and distributions of the same age work.
- A StatusNotifierItem tray for the menu: KDE and most panels show it, and GNOME shows it with the
  AppIndicator extension (Ubuntu ships it on).

Which desktops it has been tried on: the code is written to the EWMH conventions above and to
GNOME, KDE, Xfce and the other X11 desktops, but nobody has yet reported a run on each, so treat
every desktop as untried until it's listed here. CI builds and lints the Linux host and renders a
frame with Mesa's software Vulkan driver (lavapipe) on Ubuntu, which checks the renderer, not how a
desktop stacks the window.

## Not yet

- **Wayland**: a layer-shell wallpaper for KDE, Sway, Hyprland, niri, COSMIC and Cinnamon
  ([#286](https://github.com/narrowstacks/deep-field/issues/286)), a Shell extension for GNOME
  ([#261](https://github.com/narrowstacks/deep-field/issues/261)), a periodic still on GNOME
  Wayland until then ([#287](https://github.com/narrowstacks/deep-field/issues/287)), and the
  overall plan ([#130](https://github.com/narrowstacks/deep-field/issues/130)).
- **Updating itself**: there is no updater, so download the new archive. The tray says when one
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
(`src/visibility.rs`). The tray's Troubleshooting menu has Draw When Windows Cover the Desktop, and
`DEEPFIELD_IGNORE_OCCLUSION=1` does the same.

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
Customize window), the `Earth` maps Aurora from Orbit and Live Earth read, the license and a short
`README.txt`. `deepfield launch` starts the wallpaper from a terminal and returns, and
`deepfield customize` opens the Customize window; starting `deepfield-wallpaper` again while it
runs opens the Customize window instead, and the tray menu has Customize too.

`deepfield install` makes `~/.local/bin/deepfield` a symbolic link to the program (`--dir` picks
another folder, `--remove` takes the link out). Most distributions put `~/.local/bin` on the PATH
once it exists, after you log in again.

`deepfield login on` writes `$XDG_CONFIG_HOME/autostart/deepfield.desktop` (`~/.config/autostart`
by default) pointing at `deepfield-wallpaper`'s current path; `deepfield login off` removes it, and
the Customize window's System section has the same switch. Move the folder and you run
`deepfield login on` again.

To uninstall, run `deepfield login off` and `deepfield install --remove`, quit the wallpaper from
the tray (or `deepfield quit`), and delete the folder. Your settings stay in the folders below.

Saving videos and the JPEG, TIFF and BMP stills uses `ffmpeg`, and the Customize window's Save
dialog uses `zenity` or `kdialog`, when they're installed (`deepfield render` writes PNG, JPEG,
TIFF and BMP stills, H.264 or HEVC MP4 and animated GIFs; HEIC and QuickTime are Mac-only).
Error dialogs use `zenity`, `kdialog` or `xmessage`.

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

The Customize window has its own Cargo workspace, so building one never rebuilds the other. A
program looks for its siblings beside itself, and while developing falls back to the other
workspace's folder of the same profile. `scripts/release/linux.sh` builds all three with the `dist`
profile and packs the archive, as the Release workflow does on `ubuntu-22.04` and
`ubuntu-22.04-arm`.

`deepfield --snapshot out.png --defaults --scene galaxy` and the other developer flags work as
on the other platforms (`deepfield help dev`); without a GPU, Mesa's `mesa-vulkan-drivers` gives a
software one.

## How it fits together

- `src/x11.rs`: the X connection, the displays (RandR) and one desktop-type window per display, and
  the window list the occlusion check reads. `src/screens.rs` makes and recovers the windows.
- `src/wallpaper.rs`: the loop, which waits on the X connection and a wake socket with the next
  frame's time as the timeout. What a tray click, a request or a settings file changing does is
  `deepfield_desktop::wallpaper_loop`'s; pacing, transitions and the pause policy are
  `deepfield_desktop`'s too.
- `src/tray.rs`: the StatusNotifierItem (`ksni`); `src/control.rs`: the Unix socket the command line
  and the Customize window reach the wallpaper through.
- `src/visibility.rs`, `src/lock_screen.rs`, `src/schedule.rs` (the system time zone and clock
  format), `src/ffmpeg.rs`, and `src/host.rs`, which ties them to `Host`.
