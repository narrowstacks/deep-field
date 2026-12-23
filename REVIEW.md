# Reviewing a Deep Field pull request

Review in a fresh session, not the one that wrote the change: the author already believes it
works.

## What to report

Every finding names a file and a line as evidence, and says what goes wrong: the input or the
scene and time, and the wrong output. A finding you can't tie to a line is a question, so ask it
as one. If a bug is part of a pattern, say so, so every case gets fixed.

The worst failure here is a scene that renders wrong or an app that won't start on someone's
desktop. That is always Important. So are these:

- A generated file edited by hand: the Swift config fields between the markers in
  `WallpaperConfig.swift`, `GPULayouts.swift`, `crates/core/src/gpu_types.rs` and the Metal
  structs. `just gen` overwrites them.
- A `pow` whose base can be negative in a shader (`pow(x, 2.0)` is undefined for negative `x`;
  use `sq(x)`).
- Scene physics, events or camera written in Swift instead of the Rust core, or a shader that
  steps outside the translator's subset (`crates/render-wgpu/wgsl/README.md`).
- A platform `cfg` in the Windows or Linux app where the feature belongs on
  `deepfield_desktop::host::Host`.
- A Mac-only framework imported in `Sources/DeepFieldKit`, or a Kit symbol made `public` where
  `package` is enough.
- Golden files changed without a reason in the PR body for the new output.
- User-visible text written as a literal in code instead of in `crates/core/locales/en/`, or a
  `.ftl` message that breaks ASD-STE100 (`docs/writing-ui-text.md`).
- A user-facing change with no line under `## [Unreleased]` in `CHANGELOG.md` (or no
  `no-changelog` label), or a contributor's change without credit.
- A visual change with no before and after images in the PR body.
- A claim that the change is faster or slower without `just ab` output.
- Hard edges, crisp outlines or frequent flashes in a scene ("Look and feel" in `CLAUDE.md`).

## What to skip

Lock files, the files `just gen` and `just bless` rewrite (read them only to check they match the
change), and anything CI already checks.

## Nits

Style and naming are a Nit. Report five of those at most, and don't fix them yourself: each fix
starts another review round.

## One round

Report everything you found in one review. If a later round finds nothing new above Nit, say the
PR is ready.
