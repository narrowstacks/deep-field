---
name: add-scene
description: Add a new Deep Field scene - every file both apps need, from the Metal shader to the Customize UI, the locale text and the README media. Use when asked to add, create or prototype a scene.
---

# Add a scene

Copy the shape of an existing scene. The Gas Giant Storms commit is a complete example:
`git log --grep "Gas Giant Storms scene"`, then `git show <sha> --stat`.

## What a scene needs

1. `shaders/metal/<name>.metal`, listed in `shaders/metal/order.txt`. Write it within the subset
   the WGSL translator takes (`crates/render-wgpu/wgsl/README.md`), because the Windows and Linux
   apps run the translated shader.
2. Its `SceneKind` case. `SceneKind::shader_index` (`crates/core/src/config.rs`) must be unique:
   check the existing ones.
3. Its render recipe in `crates/core/src/render_recipe.rs`: the fragment function, plus the bake
   kernel and slots if it doesn't bake flat. Both renderers read it.
4. That fragment in the translator's `MODULES` (`crates/msl2wgsl/src/lib.rs`). A render-wgpu test
   checks the two lists match.
5. A `SceneParams` builder in `crates/core/src/scenes/<name>.rs`.
6. Config fields in the core's `config_struct!`, with the scene's key prefix (or an entry in
   `own_keys` in `crates/core/src/customization.rs`) so Reset covers them. Then run `just gen`.
7. An event `Kind` in `crates/core/src/events.rs`, if the scene has events. Event ids must be
   unique. If the app names the event, add a `Kind(named:)` with its `NAMED` key in
   `Sources/DeepFieldKit/Scenes/Events.swift`.
8. Color presets in `crates/core/src/color_presets.rs`.
9. Its name, blurb and slider text in `crates/core/locales/en/`, in ASD-STE100 (read
   `docs/writing-ui-text.md` first).
10. The Customize UI.
11. An entry in `SCENES` in `Design/Brand/media.py` (a moment that shows the scene well) and a
    gallery cell in `docs/gallery.md`. The media script stops if a listed scene is missing.
12. A line under `## [Unreleased]` in `CHANGELOG.md`.

## Shader rules

- Use `sq(x)` for squares. Metal's `pow(x, 2.0)` is undefined for negative `x` and once blacked
  out half a scene. Keep the base of any other `pow` non-negative.
- Picked colors go through `Tuned` and `level` in `crates/core/src/palette.rs`, so a pick shows
  as picked.
- A scene can add or subtract glow with `SceneKind::extra_bloom` (`crates/core/src/config.rs`).
- Ground the scene in real physics, tuned for looks, and follow "Look and feel" in `CLAUDE.md`.

## Finish

Run `just bless` and commit the golden frames it writes, then use the `verify` skill and the
`media` skill.
