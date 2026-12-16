# Deep Field

macOS menu bar app (Swift, SwiftPM, Metal) that draws animated, pixel-dithered space scenes as
the desktop wallpaper. `docs/DEVELOPMENT.md` covers the code layout, how rendering works and the
dev command line; read it before touching rendering or adding a scene.

## Build and check

- Commands go through [just](https://github.com/casey/just): `just` lists the recipes in
  `justfile`, each of which names the script or command it runs. Add a recipe for a new script or
  check (CI calls the recipes), and keep the script runnable on its own.
- `just app` (`scripts/build-app.sh`) makes `build/DeepField.app`; `just swift` is the quick
  compile: `scripts/build-core.sh` builds the Rust core the app links (`crates/ffi/`, needs rustup),
  then `swift build -c release`.
- Don't set `MACOSX_DEPLOYMENT_TARGET` for cargo here: rustc then writes proc-macro dylibs that
  dyld on this macOS refuses ("mis-aligned LINKEDIT string pool").
- The Swift is two targets: `Sources/DeepFieldKit`, shared with future iOS and tvOS apps (no
  AppKit, Sparkle, ServiceManagement, AppIntents or Photos; CI builds it for both simulators), and
  `Sources/DeepField`, the Mac app. Kit symbols the app uses are `package`, not `public`. App
  Intents types stay in `DeepField`, since saved Focus filters and Shortcuts name its module.
- Shaders are plain Metal in `shaders/metal`, compiled when the app starts, so a clean build says
  nothing about them. Render a snapshot of every scene you touched to prove the shader compiles
  and looks right: `just snapshot <kind>` runs
  `.build/release/DeepField --snapshot out.png --defaults --scene <kind> --size 1720x720 --time 300`
- The `.build/release` binary needs `DYLD_FRAMEWORK_PATH=$PWD/.build/out/Products/Release` for
  Sparkle. macOS strips `DYLD_*` when it passes through `/bin/sh` or a shim (xargs, pyenv), so set
  it on the line that runs the binary (`just df <flags>` does), or render with `build/DeepField.app`.
- Scene events fire even with `--no-events` (that flag only stops the shared sky events). Pick a
  calm time with `--list-events`, or force one with `--demo <id>:<start>`.
- The Windows and Linux apps are one app crate (`crates/app/`: the command line, dev flags and entry
  points) and the Customize window (`crates/customize/`, its own workspace), over a host crate per
  platform (`crates/windows/`, `crates/linux/`). They reach the platform only through
  `deepfield_desktop::host::Host`; add what a new feature needs from the OS there, not a `cfg`.
  Check the Windows host from Linux with `just check-windows`.
- The Windows and Linux ports run the same shaders, translated from the Metal to WGSL at build
  time, so write each shader once, in Metal, within the subset the translator takes (listed in
  `crates/render-wgpu/wgsl/README.md`). `just check-shaders` checks that a shader change
  translates and validates (CI runs it too). When a change alters the WGSL, or a change to a
  scene's physics, events or config alters what it hands the GPU, run `just bless` and commit the
  golden files it rewrites (`crates/msl2wgsl/tests/golden/`, `crates/core/src/golden_frames/`).
- Both apps render from the Rust core's scene physics, camera and events (`crates/core/src/`;
  `crates/core/src/frame.rs` fills every buffer the GPU reads), so write them once, in Rust. The config
  is still modeled on both sides (Swift's `WallpaperConfig` and `crates/core/src/config.rs`), but its
  fields are listed once, in the core's `config_struct!` (key, type, default, doc comment), and
  Swift's `WallpaperConfig()` reads the core's defaults. After adding, renaming or retyping a field
  there, run `just gen`, which writes the Swift stored properties between the markers in
  `WallpaperConfig.swift` (`scripts/generate-config-fields.py`; CI checks they match; never edit
  them by hand), then `just check-core` and `just parity` (CI runs both).
- The buffers the shaders read (`FrameParams`, `SceneParamsGPU` and the rest) are defined once, in
  `shaders/gpu_layouts.def`. Change a layout there and run `just gen` (`shaders/generate_layouts.py`),
  which writes the Metal structs, `DeepFieldKit/Rendering/GPULayouts.swift` and
  `crates/core/src/gpu_types.rs`; never edit those by hand (CI checks they match).
- `just benchmark <kind>` (`--benchmark --defaults --scene <kind>`): keep frame GPU time under
  about 2 ms. Claim a speed-up or slow-down only from `just ab` (`scripts/bench/ab.py`, interleaved runs, a noise verdict and `--pixels`),
  never from two single runs; see "Comparing performance" in `docs/DEVELOPMENT.md`.
- `just check-customization` checks per-scene reset and image settings. A scene's new config keys
  need its prefix (or an entry in `own_keys` in `crates/core/src/customization.rs`) for Reset to cover
  them.
- Focus filters and Shortcuts actions need the App Intents metadata `scripts/build-app.sh` extracts; test them
  with `build/DeepField.app`, not the `.build/release` binary.

## Adding a scene

Copy the shape of an existing one, for example the Gas Giant Storms commit (`git log --grep
"Gas Giant Storms scene"`): a `shaders/metal/<name>.metal` file (listed in `shaders/metal/order.txt`), its `SceneKind` case, its
render recipe (`crates/core/src/render_recipe.rs`: the fragment function, plus the bake kernel and slots
if it doesn't bake flat; both renderers read it) and that fragment in the translator's `MODULES`
(`crates/msl2wgsl/src/lib.rs`; a render-wgpu test checks the two match), `SceneParams` builder (`crates/core/src/scenes/<name>.rs`), config fields on both sides, event `Kind` (in
`crates/core/src/events.rs`, and, if the app names it, a `Kind(named:)` with its `NAMED` key in `DeepFieldKit/Scenes/Events.swift`), color presets (`crates/core/src/color_presets.rs`),
its name, blurb and slider text (`crates/core/locales/en/`), and the Customize UI. `SceneKind::shader_index`
(`crates/core/src/config.rs`) and event ids must be unique; check the existing ones.

- Use `sq(x)` for squares. Metal's `pow(x, 2.0)` is undefined for negative `x` and once blacked
  out half a scene; keep the base of any other `pow` non-negative.
- Picked colors go through `Tuned` and `level` in `crates/core/src/palette.rs` so a pick shows as picked.
- A scene can add or subtract glow with `SceneKind::extra_bloom` (`crates/core/src/config.rs`, which holds the
  scene traits both apps read).
- Add the scene to `SCENES` in `Design/Brand/media.py` (a moment that shows it well) and a gallery
  cell to `docs/gallery.md`; the media script stops if a listed scene is missing.

## README media

Every image and loop in the README and `docs/gallery.md` is rendered by `Design/Brand/media.py` (see
`Design/Brand/README.md`; `just media` runs it and `brand.py`). When a scene's look or behavior changes substantially (new elements,
colors, models, or a different default look), update its entries there, rerun the parts that
show it, and commit the new media with the change. Check the output by eye before committing.

## Screenshots and videos in PRs and issues

- Every PR that changes anything a user can see must show it in the PR body: a scene's look or
  motion, a visual bug fix, the Customize window, the menu, or the Windows and Linux apps. Show
  before and after for changes and fixes: `--snapshot` renders for scenes, `--capture-ui` images
  for the Customize window. A visual PR without screenshots is not ready for review.
- Every issue that reports a visual bug or proposes a visual change must include a screenshot: the
  bug as it looks now, or the current look next to a mockup or reference for a proposal. Attach one
  when you open such an issue, and ask for one when you triage an issue that lacks it.
- When a still can't show it (motion, timing, an event, an animation bug), also attach a short
  video or GIF, for example from `Design/Brand/loops.py` or a screen recording.
- Upload with the `uploading-attachments` skill (`.claude/skills/uploading-attachments/`, gh's
  `--attach`), so images don't land in the repo.

## Look and feel

What the owner has consistently asked for: soft edges and gradual falloff (no hard cut-offs or
crisp outlines), saturated and varied color, visible motion in real time, and flashes and
twinkles used sparingly. Ground scenes in real physics, tuned for looks.

## Changelog and credit

- Every user-facing change adds a line under `## [Unreleased]` in `CHANGELOG.md`, in the same PR. A PR with nothing user-facing uses the `no-changelog` label.
- A change by anyone other than the owner ends its line with credit: `Thanks to @username ([#22](link to the PR)).` Use the GitHub username of the PR's author (`gh pr view N --json author`), and name co-authors too. Someone who reported a bug or suggested a feature in an issue is credited the same way, linking the issue.
- When merging a PR without a changelog line, or without the credit, add it before the merge or straight after.
- Before a release, compare the commits since the last tag (`git log vX.Y.Z..`) with Unreleased, and add any contributor or change that's missing. Release notes are copied from the changelog.

## Releasing

1. Write user-facing notes under `## [Unreleased]` in `CHANGELOG.md` as you go.
2. To ship: set `VERSION`, rename `Unreleased` to `## [x.y.z] - <date>` (CI checks a section
   exists for `VERSION`), commit, push `main`, then push an annotated tag:
   `git tag -a vx.y.z -m "Deep Field x.y.z" && git push origin vx.y.z`.
3. The Release workflow builds, signs, notarizes and publishes on GitHub-hosted runners;
   installed copies update through Sparkle.
4. The workflow then pushes an empty `[deploy]` commit to narrowstacks/deep-field-website so it
   rebuilds with the release (needs the `WEBSITE_DEPLOY_TOKEN` secret). If that step fails, push
   `chore: ship Deep Field x.y.z [deploy]` there by hand.

## Writing

Never use the em dash character anywhere (code, comments, docs, commits). Comments explain the
physics and the reason for a choice, in a sentence or two.

User-visible words go in the Fluent files under `crates/core/locales/en/`, looked up by id with
`text`/`tr!` (`crates/core/src/text.rs`), not as literals in code; `docs/LOCALIZATION.md` covers
the ids, what has moved so far and the checks. A new slider, option or scene needs its messages there.

Write every user-visible message in ASD-STE100 Simplified Technical English, and read
`docs/writing-ui-text.md` before you add or change one: one word for one meaning (its word list),
at most 20 words in an instruction and 25 in a description, instructions that start with a verb,
conditions first, active voice, present tense, and no contractions, idioms or semicolons. Use the
`writing-skills:asd-ste100` skill where it is available. A change to a `.ftl` file that breaks
these rules is not done.
