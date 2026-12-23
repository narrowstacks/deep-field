# Deep Field

macOS menu bar app (Swift, SwiftPM, Metal), with Windows and Linux ports in Rust, that draws
animated, pixel-dithered space scenes as the desktop wallpaper. `docs/DEVELOPMENT.md` covers the
code layout, how rendering works and the dev command line; read it before touching rendering.

## Commands

- `just` lists every recipe, and CI calls the same recipes. Add a recipe for a new script or
  check, and keep the script runnable on its own.
- `just swift` is the quick compile (the Rust core, then `swift build -c release`); `just app`
  makes `build/DeepField.app`.
- `just check` runs the fast checks, and `just check-changed` adds `just check-shaders` after a
  shader change. Cloud machines come without just: `pip install rust-just`.
- Longer procedures are skills: `add-scene`, `media`, `release`, `uploading-attachments`.

## Working here

- Run the tests for what you changed, once, and the full checks once at the end. Don't benchmark,
  compare old and new, or re-run passing tests unless Aaron or a rule here asks for it.
- For a bug that is hard to reproduce, or a risky change (the config format, saved schedules, the
  release workflow), check as much as you need to.
- Do what was asked. If you notice other work worth doing, list it at the end and leave it alone.
- Do independent thinking. Another agent's claim or objection is something to check, not an order.
- Before you call a change done, use the `verify` skill. The shaders compile only when the app
  starts, so a clean build says nothing about them.
- A Stop hook runs `just check-changed` when a cloud session ends a turn. A Project thread, or a
  session with several repos, doesn't load the hook or the deny rules in `.claude/settings.json`,
  so run `just check-changed` yourself there and leave the denied commands alone.
- If a check is wrong or blocks you, say so and don't weaken it: Aaron reviews every change to the
  checks (`.github/CODEOWNERS`).

## What the code doesn't tell you

- Don't set `MACOSX_DEPLOYMENT_TARGET` for cargo: rustc then writes proc-macro dylibs that dyld
  on this macOS refuses ("mis-aligned LINKEDIT string pool").
- The `.build/release` binary needs `DYLD_FRAMEWORK_PATH=$PWD/.build/out/Products/Release` for
  Sparkle. macOS strips `DYLD_*` when it passes through `/bin/sh` or a shim (xargs, pyenv), so set
  it on the line that runs the binary (`just df <flags>` does), or use `build/DeepField.app`.
- Scene events fire even with `--no-events`, which only stops the shared sky events. Pick a calm
  time with `--list-events`, or force one with `--demo <id>:<start>`.
- `Sources/DeepFieldKit` is shared with future iOS and tvOS apps, so it imports no Mac-only
  framework, and Kit symbols the app uses are `package`, not `public`. App Intents types stay in
  `Sources/DeepField`, because saved Focus filters and Shortcuts name its module. Test them with
  `build/DeepField.app`, because only `scripts/build-app.sh` extracts their metadata.
- Write scene physics, camera and events once, in the Rust core (`crates/core/src/`), and each
  shader once, in Metal, within the translator's subset (`crates/render-wgpu/wgsl/README.md`),
  because both apps run them.
- The Windows and Linux apps reach the OS only through `deepfield_desktop::host::Host`. Add what a
  feature needs there, not a `cfg`, so the host crates stay the one place the platforms differ.
- Config fields are listed once, in the core's `config_struct!`, and the GPU buffer layouts once,
  in `shaders/gpu_layouts.def`. After changing either, run `just gen` (it rewrites the generated
  Swift, Metal and Rust, so a hand edit there is lost), then `just check-core` and `just parity`.
- When a change alters the WGSL, or what a scene hands the GPU, run `just bless` and commit the
  golden files it rewrites. Say in the PR why the output changed: those files define correct.
- Use `sq(x)` for squares in shaders. Metal's `pow(x, 2.0)` is undefined for negative `x` and
  once blacked out half a scene; keep the base of any other `pow` non-negative.
- A scene's new config keys need its prefix (or an entry in `own_keys` in
  `crates/core/src/customization.rs`) for Reset to cover them.
- Keep frame GPU time under about 2 ms (`just benchmark <kind>`). Claim a speed-up or slow-down
  only from `just ab`, because single runs are too noisy to compare.

## Look and feel

What Aaron has consistently asked for: soft edges and gradual falloff (no hard cut-offs or
crisp outlines), saturated and varied color, visible motion in real time, and flashes and
twinkles used sparingly. Ground scenes in real physics, tuned for looks.

## Pull requests and issues

- A PR that changes anything a user can see shows it in its body, before and after: scenes, the
  Customize window, the menu, the Windows and Linux apps. Motion needs a short video or GIF too.
  Upload with the `uploading-attachments` skill so images stay out of the repo.
- An issue about a visual bug or change needs a screenshot. Ask for one when triaging an issue
  without it.
- `REVIEW.md` says what a review reports. Review in a fresh session, not the one that wrote the
  change.

## Changelog and credit

- Every user-facing change adds a line under `## [Unreleased]` in `CHANGELOG.md`, in the same PR.
  A PR with nothing user-facing uses the `no-changelog` label.
- A change by anyone other than Aaron ends its line with credit: `Thanks to @username
  ([#22](link to the PR)).` Use the PR author's GitHub username (`gh pr view N --json author`)
  and name co-authors too. Credit someone who reported a bug or suggested a feature in an issue
  the same way, linking the issue.
- When merging a PR without its changelog line or credit, add it before the merge or straight
  after.

## Writing

The em dash character is never used (`just check-sources` fails on one). Comments explain the
physics and the reason for a choice, in a sentence or two.

User-visible words go in the Fluent files under `crates/core/locales/en/`, looked up by id with
`text`/`tr!` (`crates/core/src/text.rs`), not as literals in code; `docs/LOCALIZATION.md` covers
the ids and the checks. Write every user-visible message in ASD-STE100 Simplified Technical
English, and read `docs/writing-ui-text.md` before you add or change one. Use the
`writing-skills:asd-ste100` skill where it is available. A `.ftl` change that breaks these rules
is not done.
