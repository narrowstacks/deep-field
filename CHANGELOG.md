# Changelog

All notable changes to Deep Field. Versions follow [Semantic Versioning](https://semver.org).

## [Unreleased]

- Added: Double-click a `.deepfield` preset file to open it in Deep Field on the Mac, Windows and Linux.
- Added: When you open or import one preset file, Deep Field shows a still image of its look first. Select Apply to use it, or Add to Presets to keep your current look.
- Changed: On Windows and Linux, the Import and Export dialogs show only preset files.
- Added: Earth from the Moon, a new scene. It shows Earth now from a mountain near the south pole of the Moon, with the sunlit or dark gray hills below. During a lunar eclipse, the ground turns red.
- Added: Live Moon, a new scene. It shows the Moon now, close up, with its true phase and libration, the shadows of the craters near the line between day and night, earthshine and lunar eclipses. You can show it as seen from the northern or the southern hemisphere.
- Changed: On Linux, Deep Field limits the wallpaper to 12 frames per second on battery power or when the power-saver profile is on. It keeps a lower rate if you set one.
- Changed: Customize keeps the scene images in its gallery between uses. When you open Customize again, the gallery shows immediately, also on a slow computer.
- Fixed: On KDE Plasma, the wallpaper comes back after Plasma restarts, or after you apply a global theme that resets the desktop layout. Before, you had to turn Show on Desktop off and on.
- Fixed: On KDE Plasma with Qt 6.10, as in Ubuntu 26.04, the wallpaper is not black now.

## [0.5.2] - 2026-12-14

- Changed: On Windows, the wallpaper slows down when other windows cover half or more of a display. Each display adjusts separately.
- Changed: On Windows, Deep Field limits the wallpaper to 12 frames per second on battery power. It keeps a lower rate if you set one.
- Changed: Eclipse uses less CPU time because it calculates the shape of the moon once.
- Fixed: In Live Earth, a thin line of aurora does not show across the equator now. Very low values in the NOAA aurora forecast caused this line.

## [0.5.1] - 2026-12-13

- Fixed: On the Mac, the section tabs at the top of Customize stay in the window when you change sections. Before, the first and last tabs were cut off.

## [0.5.0] - 2026-12-13

Deep Field now runs on Windows and Linux, and the Mac app now draws its scenes with the same Rust core as those versions, so all three look and behave the same.

- Added: Deep Field for Windows 10 and 11, with every scene on every monitor, Customize, presets, the schedule, the lock screen still, phone wallpapers and the same `deepfield` command line as the Mac. Download `DeepField-Windows-x64.exe`, or `DeepField-Windows-arm64.exe` for Arm PCs (it runs natively, not emulated). The installers are signed, and the app updates itself.
- Added: Deep Field for Linux, on x86_64 and arm64: `DeepField-Linux-x86_64.tar.gz` or `DeepField-Linux-arm64.tar.gz`. It runs on X11, and on Wayland where the compositor offers layer-shell (KDE Plasma, Sway, Hyprland, niri, COSMIC and others). GNOME on Wayland uses Xwayland. A notification and the tray tell you when a newer version is out.
- Added: The wallpaper follows the system's reduce motion setting (Reduce motion on a Mac, Animation effects off on Windows, Reduce Animation on GNOME). By default it runs at a quarter speed with no supernovae, flares, lightning or twinkles, and schedule changes dissolve. System > Reduce Motion can show a still instead, or ignore the setting.
- Added: Show Logs, Detailed Logs and Copy Diagnostics in the menu, and `deepfield logs` on the command line, to help you report a problem.
- Added: Install with Homebrew on macOS and Linux: `brew install --cask narrowstacks/deep-field/deep-field`. On Linux, `brew upgrade` gets new versions. On the Mac, the app still updates itself.
- Added: Each release lists the SHA-256 of every download, also in `SHA256SUMS.txt`, so you can check what you downloaded.
- Changed: The app's words are rewritten in Simplified Technical English (ASD-STE100), with shorter sentences and no contractions or idioms, so they are easier to read if English is not your first language. Some menu items have new names: Show Scene on Lock Screen, Detailed Logs and Draw When Windows Cover the Desktop.
- Changed: The frame rate picker offers only rates your displays divide evenly (on a 60 Hz display: 10, 12, 15, 20, 30 and 60 fps), so every frame stays on screen equally long. The default is now 30 fps; a rate you already chose stays as it is.
- Changed: Black Hole, Wormhole (with planets) and Eclipse use about 10% less GPU time per frame.
- Changed: `deepfield set` warns when a number is outside its slider's range and clamps one far outside it. Saved settings with such a value load clamped too.
- Changed: Running the app with `--help` lists the commands, and an unknown option prints an error instead of starting the app.
- Fixed: On the Mac, settings or presets that cannot be read are no longer lost. They are copied to `config.invalid.json` or `presets.invalid.json` in `~/Library/Application Support/DeepField` before your next change replaces them, single unreadable presets are kept as they are, and the menu says so.
- Fixed: On the Mac, one schedule entry that this version cannot read (such as a scene from a newer version) no longer empties the whole schedule. A schedule that cannot be read at all is copied to `schedule.invalid.json`, and the Schedule section says so; settings saved when a Focus began are kept the same way, in `focus-settings.invalid.json`.
- Fixed: Scenes no longer jump every 13 hours 20 minutes. A screen that stays in view for 16 hours dissolves briefly instead.
- Fixed: Dyson Swarm's rings and Rogue Planet's spin no longer turn in visible steps after weeks without a restart.
- Fixed: Comet's Rose colors stay Rose after Deep Field restarts.
- Fixed: Live Earth's past clouds repair themselves after a failed download, fill in a missing satellite when it comes back, and use at most 512 MB of disk.
- Fixed: Schedule: an entry set in the hour skipped when daylight saving starts now runs that much later (2:30 starts at 3:30, not 3:00).
- Fixed: On the Mac, a frame rate the display does not divide evenly now draws that many frames a second (24 fps on a 60 Hz display drew 30 before), and 8 fps, used when the Mac runs hot, is exact too.
- Fixed: `deepfield set` accepts a color that matches one of the old built-in colors, instead of refusing it.
- Fixed: Command line: completion of command names works in zsh, bash and fish, and bash and fish complete `customize --section`.
- Fixed: Command line: JSON output shows numbers short (0.3, not 0.29999999999999999), and `keys` no longer lists the Tidal Disruption cycle, which cannot be set.
- Fixed: Command line: `--preset` and `preset apply` find a saved preset even when a folder has its name or the name has spaces around it, and read `.DEEPFIELD` and `.JSON` files in any case.
- Fixed: Command line: `reset` puts a color back exactly, `render --config` also takes a file, and `render --size` refuses a side above 16384 pixels with a clear message.
- Fixed: Command line: `--demo` refuses a start time that is not a number, and `~name/` in a path no longer means another user's home folder.

## [0.4.10] - 2026-11-25

- Presets: a preset that matches your settings shows as current again after you edit a scene's own image settings and visit other scenes.
- `deepfield render` now shows every event given with `--demo` when the flag is repeated, instead of only the last one.
- The scene gallery's thumbnails no longer show an event started with Show Me soon after launch.
- Lock screen still: the status says why displays couldn't be updated, lists each reason when none could be, and keeps saying a still stays because its original picture is gone. It also no longer shows an event started with Show Me.
- Voice Control: controls answer to the words they show, such as a preset's name, Show Me, Now, Reset, a weekday or a color set's name.
- The update window's release notes no longer show Markdown: links show only their text, and commands are in quotes.

## [0.4.9] - 2026-11-25

- Presets and exported preset files now leave out Live Earth's place (which can be your Mac's location) unless you choose to include it: tick the box when saving or exporting, use Include Live Earth's Place in the Presets menu for presets you already have, or add `--with-place` on the command line. Files exported before this update still contain it.
- Live Earth asks for your Mac's location whenever following it is turned on, including by a preset or the command line.
- Saving a preset suggests an unused name and asks before replacing one, and renaming can't give two presets the same name.
- Welcome guide: the lock screen and login choices now wait for the last button, so Not Now leaves them alone. Opened with Deep Field already on the desktop, it says that changes show there as you make them.
- Welcome guide: turning a look off, or Undo All, goes back to your own settings instead of the defaults.
- Fixed a crash when switching scenes after loading a damaged preset.
- With the animation paused, scheduled switches and `--fade` now cut straight to the new scene instead of leaving the old one up, and pausing partway through a transition ends on the new scene.
- Schedule: editing a rotation (its looks, their order, the interval or shuffle) no longer switches the wallpaper early, and turning a rotation on starts at its first look with a full interval.
- Schedule: a shuffled rotation of two looks now alternates, instead of sometimes showing the same one twice in a row. One that's running when you update may switch once then.
- Phone: the whole preview and its size now fit in short windows, and custom sizes show the size that will be exported.
- Phone: the scene gallery beside the preview goes to one column where two don't fit, so it's no longer cut off on wide screens.
- Live Earth no longer offers the Sky section's settings and Camera Tilt, which do nothing there since it draws the real sky, and `deepfield event supernova` and `comet` now say they can't appear there.
- `deepfield render --demo` with `supernova` or `comet` now gives the same error for Live Earth, instead of rendering without the event.
- Live Earth no longer offers Phone's Subject height or the welcome guide's Busier sky, which did nothing there. Both keep what you set for other scenes.
- Live Earth: a preset, the schedule or the command line turning on Freeze time keeps its own date, instead of switching to now while Customize is open.
- Customize and the welcome guide: moving the window to a display of another shape, or changing its resolution, no longer stretches the preview, and the preview and gallery now follow the display the window is on instead of the one with keyboard focus.
- Schedule: the status line keeps up with switches and edits, and says when a Focus filter or a change by hand is showing something else.
- VoiceOver: sliders read their name and the value shown beside them. In the schedule, weekday buttons read the day's full name and whether it's selected, and each entry's time, look and options menu say which entry they belong to.
- VoiceOver: titles are no longer read twice, the live previews have a name, and buttons, menus and fields say what they act on, such as which event a Show Me button starts, what a Reset button resets, and which schedule entry a weekday belongs to.
- Black Hole Merger's Detection and Eclipse's Composition now list Custom only while the settings match none of their choices, so you can't pick it just to have it snap back.
- Frame rate now offers each connected display's own refresh rate, such as 165 fps, and keeps up as displays are plugged in or unplugged. Saved rates can go up to 1000 fps (it was 120); a slower display runs at its own maximum. Higher rates use more power.
- Pixel size, Frame rate, and the Schedule's Every and Length always show the current value, including one set by a preset, the `deepfield` command or an edited save.
- Live Earth: latitude and longitude stay in range as you enter them (a longitude past 180 goes around, so 200 is -160), and turning off this Mac's location clears its error and any request still running.
- Phone: the preview keeps up with your changes while a Live Photo exports, and a custom size outside 320 to 4096 changes to the size that will be exported when you press Return or leave the field.
- Lock screen still: Set Now no longer stays disabled on "Rendering…" when an update finds no display to set, and the status line says when nothing was updated and why.
- Lock screen still: the status says your picture was restored only when one was, and after updating some displays it also counts any that failed or were disconnected.
- Customize: changing a setting redraws only the gallery thumbnails it affects, and one that failed to draw is tried again at the next change.
- Supernovae and comets now appear in open sky, instead of sometimes behind the planet, star or ground, and Show Me and `deepfield event` say so when none is visible.
- Every scene now keeps its own camera Tilt. Your scenes and presets keep the tilt they have now, and changing it in one scene leaves the others alone, Quasar's background included (it has no Tilt, and always uses the default). On the command line, `tilt` is the current scene's.
- Reset's help now says which settings each scene really shares with others, and resetting puts back only that scene's tilt.
- Schedule: a photon ring changed on Star Meets Black Hole now counts as changed by hand.
- Customize: a long preset name no longer overflows the inspector. The Presets menu now has its own row and shortens names that don't fit. Thanks to @zacharyarney ([#22](https://github.com/narrowstacks/deep-field/pull/22)).

## [0.4.8] - 2026-11-18

- A `deepfield` command for the terminal: switch scenes and presets, change any setting of the running wallpaper, trigger events, control the schedule, and render stills, videos, time-lapses, GIFs and frame sequences. Install it with `DeepField.app/Contents/MacOS/DeepField install`, and see `deepfield help`.
- Eclipse: the sunlight no longer swells into a lumpy, hard-edged blob as totality nears, and its glare fades off gradually. Baily's beads now appear only in the last moments, and prominences only show once the sun is almost covered.

## [0.4.7] - 2026-11-17

- Five new dither patterns under Image: Bayer 2×2, Blue noise, Halftone dots, Diagonal lines and White noise.
- Color levels in Customize now go up to 32 and 64. The welcome guide's Smooth look uses 64, which you couldn't pick again in Customize after changing it.

## [0.4.6] - 2026-11-16

- Live Earth: a new Aurora speed slider sets how fast the aurora ripples and drifts. It now moves at half its old pace by default.
- Fixed bloom at large radii breaking into rings, stripes and patches around bright edges such as Earth's limb.
- Eclipse: the ground keeps the same craters and boulders at every pixel size, instead of losing most of them at larger sizes.
- Aurora from Orbit: substorms no longer make the curtains race and flicker; they now speed up smoothly. The Activity slider is now called Speed, goes lower, and new setups start at a calmer pace.
- Optionally show Deep Field in the Dock and the app switcher while the Customize window is open, with a full app menu (turn it on under System in Customize). Clicking the Dock icon brings Customize back.
- Copy, paste, undo and the other standard shortcuts now work in Customize's text fields.

## [0.4.5] - 2026-11-16

- New scene: Live Earth. The whole Earth as it is right now, seen from high above a place you choose, which stays in the middle of the view. Sunlight, seasons and the day-night line are real, with city lights on the night side and the sun's glint on the oceans.
- Pick the place by latitude and longitude, or let it follow your Mac's location.
- The Moon is where it really is, in its real phase, and lights the night side by its phase. Eclipses happen when they really do: the Moon's shadow crosses Earth in a solar eclipse, and the Moon turns red in Earth's shadow in a lunar one.
- The stars behind Earth are the real night sky (about 9,000 stars in their own colors, and the Milky Way), turned to where they are at that moment.
- Optional live clouds from weather satellites and NOAA's aurora forecast, updated while the scene shows. The last ones downloaded are kept, so the view still works offline.
- The planets are in the sky too, where they really are and as bright as they really look. Keep them at true size, as points of light, or enlarge them to see their disks, phases, Jupiter's bands and Saturn's rings, and turn on labels to name them.
- Freeze Live Earth on a past date and it shows that day's real clouds, from weather satellite records going back to 1980. They're downloaded once and kept.
- The sun's disk and glare can be hidden while it's night at your place (its light still reaches Earth), and the clock can be frozen at any date and time.

## [0.4.1] - 2026-11-15

- Change scenes on a schedule: rotate through your presets and scenes every few minutes to once a day (in order or shuffled), or switch at set times on the days you choose. Set it up in the new Schedule section of Customize, and turn it on or skip ahead from the menu bar.
- Each scheduled switch has a transition: Dissolve, Crossfade, Pan, Drift Away (the old scene's objects float off into the distance), Warp, Black Hole (a black hole sweeps across, bending one scene into the next), or Random.
- Aurora from Orbit now shows the real Earth at night: actual city lights, coastlines and snow, turning slowly beneath you from Europe across North America and Asia.
- The tops of the aurora curtains now fade softly into space instead of breaking up into a sharp, grainy edge.
- Aurora from Orbit uses about a quarter of the GPU time it did, with the same look.

## [0.4.0] - 2026-11-15

- New scene: Black Hole Merger. Two black holes spiral together, bending the starlight behind them into arcs and rings, and merge into one larger hole that rings down in a last burst of gravitational waves.
- Load a real detection (GW150914, GW170814, GW190412, GW190521, GW190814, GW231123 or GW250114) to use its masses, spins and viewing angle, or set mass ratio, spin and precession yourself.
- Choose the black holes' size: stellar pairs in empty space or inside a quasar's gas disk (where the remnant sets off a flare), intermediate ones inside a dense star cluster, or supermassive ones in a gas disk, with streams feeding each hole and jets that change direction after the merger.
- A distant galaxy behind the pair is bent into a ring that breaks into arcs as the holes move.
- Options for an eccentric orbit that dives in and whirls round with a burst of waves at each pass, a recoil kick that sends the remnant drifting off, and a hierarchical chain where each remnant takes on the next companion.
- Turn on Strain trace to see the waves drawn along the bottom as a detector records them: the rising chirp, the merger and the ringdown.
- New EHT color look, after the Event Horizon Telescope's images.
- The shadows stretch toward each other and join through a neck, and the new hole starts as a spinning peanut that rounds out. Ringdown slow motion slows the merger so you can watch it, and Speed sets how fast the whole scene runs.
- Each scene has a Reset button that puts its settings and colors back to their defaults.
- Give a scene its own image settings (exposure, bloom, pixel size and the rest) with Separate settings for this scene in the Image section. Other scenes keep the shared ones.
- Star field in the Sky section rearranges the background sky. Type a seed to get the same sky back, or press Randomize.
- Twinkling stars now have brightness and speed controls.
- Focus filters: in System Settings > Focus, have a Focus switch Deep Field to one of your presets or a scene, and switch back when it ends.
- Shortcuts actions to apply a preset or set the scene.
- Fixed: on macOS 14 and 15 the wallpaper showed only on the Space where Deep Field started. It now shows on every Space.
- Protoplanetary Disk: with low flaring, the star no longer shows dark speckles.
- Eclipse: a planet placed in front of the sun now blocks its light and glare, and the corona comes out around it.
- Eclipse: the ground looks more natural on every world. Craters no longer overlap, big craters are shallower, and boulders lie scattered around them. Rock has broad swells and lighter and darker regions, ice has softer frost glints, dunes are gentler and patchier, and basalt has ropy folds.
- Dragging Tilt (and the galaxy's viewing angle) now turns the view smoothly. Before, the scene drifted up or down, then jumped to the new angle.

## [0.3.0] - 2026-11-15

- Every scene with its own colors now has one-click color presets, shown as swatches like the black hole's. Choosing a black hole palette no longer changes the galaxy scene's colors.
- Making the Customize window bigger now makes the preview bigger too, with more scenes per row in the gallery. The preview costs no more to draw at a larger size.
- At 1:1 preview scale, drag the preview to look around the whole screen.

## [0.2.1] - 2026-11-15

- The scene gallery in the Customize window scrolls, so every scene can be reached. Before, the last few were cut off with no way to get to them.
- The Customize window can be resized. Make it taller to see more scenes at once, or wider for more room for settings. It remembers its size and position.

## [0.2.0] - 2026-11-15

- Ten new scenes: Planetary Nebula, Ringed Planet, Aurora from Orbit, Gas Giant Storms, Protoplanetary Disk, Neutron Star Merger, Dyson Swarm, Rogue Planet, Eclipse and Quasar, each with its own settings, colors and occasional events.
- Eclipse lets you choose the world you stand on and the planet in the sky, give it an atmosphere, and hold the eclipse at totality to watch the corona and eruptions.
- A welcome guide on first launch: pick a scene and try a few looks on a large preview. Your desktop only changes when you choose Set as Wallpaper.
- Presets: save your customizations, switch between them from the menu bar, and share them as `.deepfield` files.
- Show on Desktop in the menu bar turns the wallpaper off and on without quitting.
- A light bloom is on by default, and twinkling stars no longer throw large square glows when bloom is on.

## [0.1.0] - 2026-11-15

First release.

- Animated, pixel-dithered space wallpapers for macOS 14 and later, rendered on the GPU and paused whenever the desktop is covered, the display sleeps, or the screen is locked.
- Nine scenes: Black Hole (a lensed accretion disk), Star Meets Black Hole, Wormhole, Binary Stars, Trinary Stars, Galaxy (spiral, barred, elliptical, ring and irregular, with or without a dark matter halo), Pulsar, Comet and Star Close-up.
- Rare events in the background sky: twinkles, supernovae with light echoes, passing comets, and per-scene events like coronal mass ejections, comet outbursts and wormhole flares.
- Planets that orbit slowly and bend around the black hole and wormhole.
- A Customize window with a live preview: per-scene settings and colors, palettes, sky and event frequency, bloom, exposure and contrast, pixel size, color levels and dither pattern.
- A matching still for the lock and login screens.
- Phone wallpaper export: a portrait still or a Live Photo, sized for current iPhones.
- Automatic updates.
