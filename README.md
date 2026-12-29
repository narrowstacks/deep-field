<p align="center">
  <img src="docs/media/banner.png" alt="Deep Field: animated space wallpapers" width="100%">
</p>

<p align="center">
  <b>Black holes, galaxies, auroras and ringed planets, moving on your desktop as dithered pixel art.</b><br>
  For macOS, Windows and Linux. It pauses whenever you can't see it.
</p>

<p align="center">
  <img src="docs/media/loops/black-hole.gif" alt="The black hole scene: a lensed accretion disk turning" width="100%">
</p>

Each scene starts from real physics, like the way a black hole bends light or a
galaxy's arms turn, and is drawn with big pixels, a handful of colors and ordered dithering.
Every so often something happens, like a comet drifting past or a supernova going off in the
background. **[See every scene in the gallery](docs/gallery.md).**

## Download

Every [release](https://github.com/narrowstacks/deep-field/releases/latest) has a download for
each platform:

| Platform | File | Notes |
| --- | --- | --- |
| macOS 14 or later | `DeepField.dmg` | Universal (Apple silicon and Intel), signed and notarized |
| Windows 10 and 11, x64 | `DeepField-<version>-Windows-x64.exe` | Signed installer |
| Windows on Arm | `DeepField-<version>-Windows-arm64.exe` | Signed installer, runs natively |
| Linux x86_64 | `DeepField-<version>-Linux-x86_64.tar.gz` | Early preview, Wayland (not GNOME) and X11 |
| Linux arm64 | `DeepField-<version>-Linux-arm64.tar.gz` | Early preview, Wayland (not GNOME) and X11 |

The Mac and Windows versions update themselves.

### Homebrew

On macOS and Linux you can also install Deep Field with [Homebrew](https://brew.sh):

```bash
brew install --cask narrowstacks/deep-field/deep-field
```

That also puts the `deepfield` command on your PATH. On Linux, it adds Deep Field to your app
launcher, and `brew upgrade` is how you get new versions. On the Mac, Deep Field keeps updating
itself as before, and `brew upgrade --greedy` updates it too.

### macOS

Open the DMG and drag Deep Field to Applications. The first time you open it, a short guide lets
you pick a scene and try a few looks; your desktop doesn't change until you choose **Set as
Wallpaper**. After that Deep Field lives in the menu bar.

### Windows

Run the installer. It installs for your account alone, without an administrator prompt, and can
start Deep Field when you sign in. Deep Field lives in the tray instead of the menu bar, and
everything works except Focus filters, Shortcuts and Live Photo exports, which are Mac-only.
[`crates/windows/README.md`](crates/windows/README.md) covers the details.

Each release lists the SHA-256 of every download, also as `SHA256SUMS.txt`, so you can check
yours with `Get-FileHash <file>` in PowerShell.

### Linux

This is an early preview. It runs on Wayland desktops whose compositor offers the layer-shell
protocol (KDE Plasma, Sway, Hyprland, niri, COSMIC and others) and on X11. GNOME on Wayland isn't
supported yet: there it falls back to Xwayland, where the wallpaper may not stay behind your
windows. On Plasma it installs a Plasma wallpaper plugin, so your icons and widgets stay on top. It needs a Vulkan driver and
glibc 2.35 or newer (Ubuntu 22.04 or later, or similar). It doesn't update itself yet, so
[Homebrew](#homebrew) is the easiest way to keep it up to date; it tells you when a new version is out.

```bash
tar xzf DeepField-*-Linux-*.tar.gz && cd DeepField-*/
./deepfield-wallpaper     # start it; the tray icon has the menu
./deepfield install       # put the deepfield command on your PATH
./deepfield login on      # start it when you sign in
```

The tray icon shows in KDE and most panels, and in GNOME with the AppIndicator extension.
[`crates/linux/README.md`](crates/linux/README.md) covers what's supported, what isn't yet, where
the settings and log live, and how to build from source.

## Make it yours

Open **Customize…** from the menu bar or tray icon. Pick a scene, then change its shape, motion,
colors and events, the background sky, and the pixel look (pixel size, number of colors, dither
pattern). Save a look you like as a preset, switch presets from the icon, and share them as
`.deepfield` files.

- **Schedule** rotates through your presets and scenes, or switches at set times, with a
  transition of your choice.
- **Phone** exports the current scene as an iPhone wallpaper, and **Show Scene on Lock Screen**
  puts a still of it on the lock screen.
- **Focus filters and Shortcuts** (Mac) switch presets or scenes when a Focus turns on, or from
  any automation.
- **The `deepfield` command** does all of this from a terminal, and renders stills, videos and
  time-lapses:

```bash
deepfield scene galaxy --fade 4 --style warp
deepfield set bloom=0.6 dither=blueNoise
deepfield render shot.png --size 5120x2880
```

`deepfield help` lists every command. On the Mac, link it onto your PATH once with
`/Applications/DeepField.app/Contents/MacOS/DeepField install`.

## Light on your battery

Deep Field draws at a third of your screen's resolution at 24 frames a second, and less in Low
Power Mode, or on battery power on Windows and Linux. It stops entirely when the desktop is
covered, when the displays sleep, or when you switch users. Most scenes take under a millisecond
of GPU time per frame.

## Reporting a bug

Choose **Troubleshooting > Copy Diagnostics** in the menu bar or tray menu and paste the result
into an [issue](https://github.com/narrowstacks/deep-field/issues). It holds the version, your
system and GPU, a summary of which settings you changed, and the recent log, but never your
location. `deepfield logs` prints the log from a terminal.

## Building from source and contributing

On a Mac you need Xcode (or its Command Line Tools), [Rust](https://rustup.rs) and
[just](https://github.com/casey/just) (`brew install just`):

```bash
git clone https://github.com/narrowstacks/deep-field.git && cd deep-field
just run      # build build/DeepField.app and open it; `just` lists the other commands
```

[`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md) covers the code layout, how rendering works and the
dev command line, and [`crates/windows/README.md`](crates/windows/README.md) the Windows build. [`CONTRIBUTING.md`](CONTRIBUTING.md) says what a pull request needs.
Before your first pull request is merged, you'll be asked to sign the
[Contributor License Agreement](CLA.md), which lets the maintainer keep Deep Field open source
while also using contributions in other editions of the app, such as versions for iPhone and
Apple TV.

## License

Deep Field is free software under the [GNU General Public License v3.0](LICENSE). You can use,
change and share it, and anything you distribute that's built from it must be under the same
license, with its source. The license doesn't cover the name Deep Field, so please give forks
their own name.
