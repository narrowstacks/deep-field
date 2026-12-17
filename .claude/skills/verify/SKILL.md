---
name: verify
description: Prove a Deep Field change works before calling it done - build it, run the checks it needs, render every scene it touches and look at the images, check frame time, and make the before and after images a visual PR needs. Use before you finish any change to shaders, scenes, rendering, config, events, the Customize window or the menu.
---

# Verify a change

A clean build says nothing about the shaders: they compile when the app starts. Only a render
proves a shader compiles and looks right, so run these steps and show their output in your reply.
The person was not there to see it.

## 1. Build

From a fresh clone this needs rustup and Xcode; `just swift` builds the Rust core first.

- `just swift` for a quick compile of `.build/release/DeepField`.
- `just app` for `build/DeepField.app` when the change touches App Intents, Focus filters,
  Shortcuts or the Customize window, or when you run `check-core` or `check-customization`.

## 2. Run the checks the change needs

| The change touches | Run |
| --- | --- |
| anything | `just check` (the Stop hook runs it too) |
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

`just benchmark <kind>`: keep frame GPU time under about 2 ms. To claim the change made a scene
faster or slower, use `just ab` (see "Comparing performance" in `docs/DEVELOPMENT.md`), never two
single runs: frame times are too noisy for that.

## 5. Report

Show the commands you ran and their results, the paths of the images, and what you saw in them.
For a visual PR, put the before and after images in the PR body with the
`uploading-attachments` skill, so they stay out of the repo.
