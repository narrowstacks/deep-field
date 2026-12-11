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
| Windows 10 and 11, x64 | `DeepField-<version>-Windows-x64.exe` | Installer, not signed yet |
| Windows on Arm | `DeepField-<version>-Windows-arm64.exe` | Installer, not signed yet, runs natively |
| Linux x86_64 | `DeepField-<version>-Linux-x86_64.tar.gz` | Early preview, X11 only |
| Linux arm64 | `DeepField-<version>-Linux-arm64.tar.gz` | Early preview, X11 only |

The Mac and Windows versions update themselves.

### macOS

Open the DMG and drag Deep Field to Applications. The first time you open it, a short guide lets
you pick a scene and try a few looks; your desktop doesn't change until you choose **Set as
Wallpaper**. After that Deep Field lives in the menu bar.

### Windows

Run the installer. It installs for your account alone, without an administrator prompt, and can
start Deep Field when you sign in. Deep Field lives in the tray instead of the menu bar, and
everything works except Focus filters, Shortcuts and Live Photo exports, which are Mac-only.
[`crates/windows/README.md`](crates/windows/README.md) covers the details.

The installer isn't signed yet, so Windows warns about it. SmartScreen shows "Windows protected
your PC": choose **More info**, then **Run anyway**. On Windows 11 with Smart App Control on
(clean installs of 22H2 and later can have it on), an unsigned installer is blocked outright,
with no **Run anyway**. Until the installer is signed, the choices are to turn Smart App Control
off in Windows Security under App & browser control (on many Windows 11 versions it can't be
turned back on without reinstalling Windows, so weigh that) or to skip the Windows version. The
release lists each download's SHA-256, also as `SHA256SUMS.txt`, so you can check yours with
`Get-FileHash <file>` in PowerShell.

### Linux

This is an early preview for **X11 sessions only**. Desktops that run only on Wayland, such as
Plasma 6.8 and GNOME 49 and later, aren't supported yet; under Xwayland the wallpaper may not
stay behind your windows. It needs a Vulkan driver and glibc 2.35 or newer (Ubuntu 22.04 or
later, or similar), and it doesn't update itself yet.

```bash
tar xzf DeepField-*-Linux-*.tar.gz && cd DeepField-*/
./deepfield-wallpaper     # start it; the tray icon has the menu
./deepfield install       # put the deepfield command on your PATH
./deepfield login on      # start it when you sign in
```

The tray icon shows in KDE and most panels, and in GNOME with the AppIndicator extension.

## Make it yours

Open **Customize…** from the menu bar or tray icon. Pick a scene, then change its shape, motion,
colors and events, the background sky, and the pixel look (pixel size, number of colors, dither
pattern). Save a look you like as a preset, switch presets from the icon, and share them as
`.deepfield` files.

- **Schedule** rotates through your presets and scenes, or switches at set times, with a
  transition of your choice.
- **Phone** exports the current scene as an iPhone wallpaper, and **Use Scene on Lock Screen**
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
Power Mode. It stops entirely when the desktop is covered, when the displays sleep, or when you
switch users. Most scenes take under a millisecond of GPU time per frame.

## Reporting a bug

Choose **Troubleshooting > Copy Diagnostics** in the menu bar or tray menu and paste the result
into an [issue](https://github.com/narrowstacks/deep-field/issues). It holds the version, your
system and GPU, a summary of which settings you changed, and the recent log, but never your
location. `deepfield logs` prints the log from a terminal.

## Building from source and contributing

On a Mac you need Xcode (or its Command Line Tools) and [Rust](https://rustup.rs):

```bash
git clone https://github.com/narrowstacks/deep-field.git && cd deep-field
./build.sh && open build/DeepField.app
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
