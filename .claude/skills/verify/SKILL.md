---
name: verify
description: Prove a Deep Field change works before committing or opening a PR - build it, run the checks it needs, render the scenes it touches and look at them. Use before you finish any change to shaders, scenes, rendering, config, events, the Customize window or the menu.
---

# Verify a change

A clean build says nothing about the shaders: they compile when the app starts. Only a render
proves a shader compiles and looks right. Run the steps that apply to the change, once each, and
show their output in your reply: Aaron was not there to see it.

## 1. Build

On a Mac (rustup and Xcode):

- `just swift` for a quick compile of `.build/release/DeepField`.
- `just app` for `build/DeepField.app` when the change touches App Intents, Focus filters,
  Shortcuts or the Customize window, or when you run `check-core` or `check-customization`.

In a cloud session there is no Mac toolchain, so check with the Linux app, which runs the same core
and the same shaders:

```bash
pip install rust-just
apt-get update && apt-get install -y libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev mesa-vulkan-drivers
cargo build --release
```

`just snapshot` then renders with Mesa's software driver. The Swift app, `check-core`,
`check-customization` and `parity` need a Mac: leave them to CI and say so in your report. Frame
times from the software driver mean nothing.

## 2. Run the checks the change needs

| The change touches | Run |
| --- | --- |
| anything | `just check` |
| Rust (`crates/`) | `just lint` and `just test` |
| shaders, the translator or `gpu_layouts.def` | `just check-shaders`; `just bless` only when the WGSL change is intended |
| a config field or the core's physics, events or camera | `just gen`, then `just check-core` and `just parity` |
| a scene's config keys | `just check-customization` |
| the Windows host | `just check-windows` |

## 3. Render every scene you touched

```bash
just snapshot <kind> /path/in/scratchpad/after-<kind>.png
```

- Read each PNG and look at it. Check against "Look and feel" in `CLAUDE.md`: soft edges, no
  hard cut-offs, saturated color, no black or blown-out areas.
- Render the same frame from `main` (a `git worktree` of `main`, built the same way). If the two
  images are identical, the change did nothing at that moment: pick a time or `--demo
  <id>:<start>` that shows it. Scene events fire even with `--no-events`; use `--list-events` to
  find a calm time.
- Try one case that should look wrong if the change were broken: the extreme of a new slider, a
  color preset, a small `--size`, or a time when the event is at its peak.
- For motion, timing or an event, a still is not enough: make a short loop with
  `Design/Brand/loops.py`.
- For the Customize window: `build/DeepField.app/Contents/MacOS/DeepField --capture-ui out.png
  -captureTab N -captureScene <name> --defaults` (tabs in `docs/DEVELOPMENT.md`).

## 4. Check the frame time

Only for a change to a shader or to what a scene hands the GPU, on a machine with a GPU.
`just benchmark <kind>`: keep frame GPU time under about 2 ms. To claim the change made a scene
faster or slower, use `just ab` (see "Comparing performance" in `docs/DEVELOPMENT.md`), never two
single runs: frame times are too noisy for that.

## 5. Report

Show the commands you ran and their results, the paths of the images, what you saw in them, and
anything you couldn't check and why.
For a visual PR, put the before and after images in the PR body with the
`uploading-attachments` skill, so they stay out of the repo.
