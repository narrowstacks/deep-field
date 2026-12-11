# Localization

The words Deep Field shows are moving out of the code into [Fluent](https://projectfluent.org)
files, one folder per language under `crates/core/locales/`. English (`en`) is the source text;
every other language translates it and falls back to it for any message it doesn't have yet.

The Rust core builds the files in (`include_str!` in `crates/core/src/text.rs`) and is the only
thing that reads them. The Windows and Linux apps call it directly, and the Mac gets the same
words through the C interface (the catalog JSON `UICatalog.swift` reads, and `df_text` for one
message at a time), so a string is written once for every platform.

## What's moved so far

| File | What it holds | Read by |
|---|---|---|
| `options.ftl` | Menu choices (`option-<setting>-<saved value>`), eclipse air compositions, the welcome guide's looks (`tweak-<id>`) | `catalog.rs`, `config.rs`, `scenes/eclipse.rs`, `tweaks.rs` |
| `scenes.ftl` | Scene names with their blurb, details and shared-settings note; the notes under a scene's controls; the merger detections; Live Earth's Time footer | `config.rs`, `catalog.rs` |
| `sliders.ftl` | Slider titles and help (`slider-<id>`), and how a slider's value reads (`value-*`) | `sliders.rs` |
| `schedule.ftl` | Schedule modes, transitions, interval and length names | `schedule.rs`, `transition.rs`, `catalog.rs` |
| `controls.ftl` | Switch, menu and color labels with their help (`control-<saved key>`), for the settings both Customize windows show; also in the catalog JSON as `controls` | `catalog.rs` (`control_title`, `control_attr`), the Windows and Linux Customize window's `toggle!`, `pick!`, `freq!` and `color!` |
| `customize.ftl` | The Windows and Linux Customize window's own words: section names (`section-*`), group titles, buttons, footers, dialogs and flashes (`customize-*`), the Schedule section (`schedule-*`), the preset menu and its dialogs (`preset-*`), the Phone section (`phone-*`), the welcome guide (`welcome-*`), Show Me buttons' event names (`event-*`) and weekday names for when the system has none (`day-*`) | `crates/customize` |
| `colors.ftl` | Named color looks (`color-<scene>-<name>`, `color-palette-<name>`). The English name stays the key the command line's `--preset` and the Mac's apply call match; `ColorPreset::title` and `palette_title` give the name a person reads, also in the C interface's JSON as `title` | `color_presets.rs`, the Customize window's swatches |
| `notes.ftl` | The Schedule section's status line and its "Tomorrow" times, and why a Show Me event can't show now | `schedule.rs`, `system_calendar.rs`, `sky_cover.rs`, the Windows calendar |
| `mac.ftl` | The Mac app's own words: its menus, the Customize window's SwiftUI views and alerts, the lock screen still's status, the phone export and the saved-settings notes (`mac-*`). The Mac also reuses ids from the other files where the English is the same | `Sources` (Swift's `tr`) |
| `hosts.ftl` | The Windows and Linux apps' own messages: the crash dialog, programs not found, location, movie export and ffmpeg errors, the lock screen setting, X11 and GPU hints, Linux's Open Release Page button (`host-*`, `host-windows-*`, `host-linux-*`) | `crates/windows`, `crates/linux` |
| `desktop.ftl` | The Windows and Linux tray menu, the tray icon's tooltip notes, Linux's update notifications, the lock screen still's status | `crates/desktop` (`tray_menu.rs`, `supervise.rs`, `frame_loop.rs`, `update_check.rs`, `lock_screen.rs`), the hosts |

Still in code: the names of background workers in the tooltip's bug note ("the lock screen
still"), the "busy" answer the control connection sends, and the hosts' low-level reasons that
only reach the log or wrap a system message (a registry or pipe failure, say). The Windows and
Linux diagnostics Copy Diagnostics writes stay English, as on the Mac. The Customize window's
titles (`CUSTOMIZE_TITLES` in `crates/desktop/src/host.rs`) stay English on purpose for now: the
tray finds the window by its title from another process, so a translated title needs both
processes to agree on the language first. The command line's output and messages
(`crates/desktop/src/control.rs`, `crates/app/src/cli`) are out of scope, like the dev flags.

On the Mac, the app menu's "Deep Field", the diagnostics Copy Diagnostics writes, log lines and
the dev and command line output stay English, like the command line elsewhere.

App Intents text in `Sources/DeepField/App/FocusFilter.swift` stays as literals: Apple's build
step reads it from the compiled code, not at run time. Localizing it means an Xcode String
Catalog for those strings alone, when a second language arrives.

## Ids

A message id names what the text is for, not what it says, so a rewrite of the words never
changes an id. Ids are built from names the code already has:

- `option-<setting>-<raw value>`: the raw value is the saved config's, so it never changes.
- `scene-<kind>` with attributes `.blurb`, `.details` and `.shared-note`.
- `slider-<id>` with `.help`; a dot in a slider id (`wormhole.photonRing`) is a dash.
- `control-<saved key>` with `.help`, and an attribute for a label a scene shows instead (`control-palette-ring.wormhole = Rim`). A palette color is `control-palette-<name>`. The Customize window's macros take the Rust field and the core finds its saved key.
- `tweak-<id>` with `.detail`; `transition-<style>` with `.help`.

Optional text (a slider's help, a scene's details) is simply left out of the file where there is
none; the code asks `text::optional`.

## Using a message in Rust

```rust
use deepfield_core::{text::text, tr};

text("scene-pulsar")                          // a message with no arguments, as &'static str
text("slider-bloom.help")                     // an attribute
tr!("value-km", value = &format!("{km:.0}"))  // with arguments, as a String
tr!("interval-hours", count = 2.0)            // a number argument, which can pick a plural form
```

`text` keeps each answer for the life of the process, so functions such as `SceneKind::title()`
still return `&'static str`. Numbers that need a fixed number of decimals are written in Rust and
passed as strings; whole counts are passed as numbers so a translation can choose plural forms.

## Rules for the files

- Write the English in ASD-STE100 Simplified Technical English, as `docs/writing-ui-text.md` says.
- One message per line. Fluent keeps line breaks in a value that spans lines, and the apps' labels
  would show them.
- No `{` or `}` in the text itself: they start a placeable. Arguments are `{$name}`.
- Leading and trailing spaces are dropped, so a unit goes in a message with its number
  (`value-km = {$value} km`), never as a suffix on its own.
- A comment (`#`) above a message with arguments says what each argument is, for translators.
- Never use the em dash character, as everywhere in the repo.

## Checks

`cargo test -p deepfield-core` checks that:

- every file parses and no id repeats (`text::tests`);
- every id the code asks for exists (a missing one fails the test that asks for it; in the apps
  it logs a warning and shows the id);
- every English message is one the code asks for, so no text lingers for translators after its
  control is gone. The core's own files are checked as the core asks for them
  (`catalog::tests::every_message_is_used`), since it builds their ids from saved names. A file
  other crates read is listed in `ASKED_IN_SOURCE` (`text.rs`) with the folders that read it:
  those folders must write each id out whole (`text("tray-quit")`, never `format!("tray-{}")`),
  and the test finds every id there and every `text("...")`, `tr!("...")` or Swift `tr("...")` they ask for in the
  files;
- a translation has only ids English has.

## Adding a language

1. Copy `crates/core/locales/en` to `crates/core/locales/<tag>` (a BCP 47 tag such as `de` or
   `pt-BR`) and translate the text after each `=`, leaving the ids alone.
2. Add the folder to `LOCALES` in `crates/core/src/text.rs`.
3. The apps choose the language with `text::set_languages`, passing the OS's preferred languages.
   Nothing calls it yet, since English is the only language: the change that adds the first
   translation also wires it up on each platform (and through the C interface for the Mac,
   before `UICatalog` reads the catalog).

Number formats (the decimal point in `12.5 km`) still follow English in every language; Fluent's
`NUMBER()` function or the platform's formatter can take that over when it matters.

## Using a message in Swift

```swift
tr("customize-reset")                              // a message with no arguments
tr("customize-reset-scene", ["scene": scene.title]) // with arguments; an Int picks a plural form
```

`tr` (`Sources/DeepFieldKit/Core/Words.swift`) calls `df_text` and keeps each plain answer for the
life of the process. Write the id out whole, as in Rust, so the core's test finds it; a missing id
logs and shows the id.
