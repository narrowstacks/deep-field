# WGSL bindings

The shaders are written once, in Metal, in the repo's `shaders/metal` (which the Mac app compiles
at startup). The wgpu renderer runs WGSL that `render-wgpu/build.rs` generates from that source
with `shaders/msl2wgsl` on every build, so a shader change made for the Mac reaches Windows (and
later Linux) without a port by hand. Don't write scene code here.

This folder holds only what wgpu does differently: where each resource lives.

- `<module>.bindings.wgsl`: the module's textures, buffers and samplers, with their binding
  numbers (they match the layouts in `render-wgpu/src/renderer.rs`). Each is joined with the module's
  generated code in `render-wgpu/src/shader.rs`.
- `present.wgsl`: the nearest-neighbor upscale onto a screen, which the macOS compositor does for
  the Mac.

## Modules

`MODULES` in `shaders/msl2wgsl/src/lib.rs` lists each module's entry points; a module gets the Metal
functions its entry points reach, and nothing else. The bake kernels and fragment functions there
are the ones the scenes' render recipes name (`core/src/render_recipe.rs`); a test in
`render-wgpu/src/renderer.rs` fails when the two lists differ.

- **bake**: the ray bake kernels and the sky pass.
- **frame**: every scene's fragment shader.
- **auroraLUT**: Aurora from Orbit's per-frame table of its curtains.
- **labels**: planet names over the finished frame.
- **bloom**: the bloom passes and the composite that tone maps after them.
- **transition**: the schedule's transitions.
- **present**: the upscale (Windows only).

An entry point's resource parameters become the module's globals of the same name, unless
`renames` in `MODULES` says otherwise (Live Earth's `lightsTex` is `earthLights` here, for
example). A new entry point goes in `MODULES`; a new resource needs a line in the module's
bindings file and an entry in its layout in `render-wgpu/src/renderer.rs`.

## Checking

- `deepfield --check-shaders` validates every module with naga. An error names the generated
  module and the Metal function it came from.
- Without the Windows build (on a Mac, say), from `shaders/msl2wgsl`:
  `cargo run --features check -- --check` translates and validates every module the same way,
  and `--out DIR` writes them out to read. CI runs the check on every pull request.
- `cargo test` there runs the translator's tests: a snippet for each rule below (with the WGSL it
  should give, or the error it must give), and the WGSL of every module against the expected copy
  in `shaders/msl2wgsl/tests/golden`. A change to a `.metal` file or the translator that alters
  the WGSL fails that test until the expected files are rewritten with
  `DEEPFIELD_BLESS=1 cargo test --test golden`; commit them with the change, after reading the
  diff. CI runs the tests too.
- In a build with the `dev-shaders` feature (`windows\scripts\dev.ps1 -DevShaders`; releases
  leave it out), from the repo root, `DEEPFIELD_METAL=shaders` translates the Metal when the
  program starts instead of using the copy built in, and `DEEPFIELD_SHADERS=render-wgpu\wgsl`
  reads the bindings files from this folder, so a shader edit shows up without a rebuild.

The modules are made without wgpu's index clamps and loop counters (`runtime_checks` in
`render-wgpu/src/renderer.rs`), as the Metal runs on the Mac: a loop must end and an index stay in
range on its own. `DEEPFIELD_SHADER_CHECKS=1` puts the checks back, to rule them out when a frame
looks wrong or the GPU resets.

A Metal mistake the translator can't make sense of stops the build with the `.metal` file and line.

## What the translation does

The translator handles the Metal the shaders use, and writes out what Metal does implicitly:

- Implicit conversions and splats: integer literals in float math, `max(v, 0.0)` on a vector,
  int and float mixed in arithmetic (C's usual conversions), `float3 x = 0.0`.
- `constant T&`, `constant T*` and texture parameters of helper functions are dropped; the
  function reads the global the caller passed (a copy is made for each different global).
- `thread T&` and `thread const T*` parameters become `ptr<function, T>`.
- A ternary becomes `select`, or an `if` when either side calls a function or reads a texture,
  so only the chosen side runs.
- Swizzle assignment (`n.xz = ...`) rebuilds the vector; `x++` inside an expression reads `x`
  into a temporary first; parameters a function assigns are copied into a `var`.
- `pow`: Metal leaves a negative base undefined and Direct3D returns NaN. A base raised to an
  even whole number is taken as its magnitude (what the Metal compiler's folding into `x * x`
  gave); any other base is kept at zero or above with `max(x, 0.0)`, which leaves a
  non-negative base exactly as it was. Write `sq(x)` for squares regardless.
- `round` goes through a `metal_round_*` helper (`trunc`, then a step away from zero when the
  fraction is at least a half): Metal rounds
  halves away from zero, WGSL's `round` to even (which is Metal's `rint`).
- Samplers: a `constexpr sampler` maps to one of the samplers the bindings declare, by its
  addressing: clamped (`linearClamp`), repeating east-west and clamped at the poles
  (`mipRepeat`), or mirrored (`mirrored`). All three filter linearly, so `filter::linear` is
  required (Metal's default is nearest); only `mipRepeat` has a mip filter. A sampler without a
  mip filter reads level 0, as on the Mac. Any other property or combination stops the build.

## Metal the translator doesn't take

Keep shader code within what it handles. If the build stops on one of these, rewrite the Metal:

- matrices (`float3x3`), templates, recursion, pointer arithmetic
- the comma operator, assignment inside an expression (`a = b = c`), several steps in a `for`
  loop's update
- a `switch` case that falls through into the next after running code
- `isnan` and `isinf`
- a single vector component passed to a `thread` reference (`f(v.x)`); pass a local instead
- `x++` inside a loop condition or on the right of `&&` or `||`
- a resource (texture, buffer, sampler) passed to a function as anything but a plain name
- a new kind of sampler (other addressing or filtering); add a binding for it first
- a mip level on `read` or `get_width`/`get_height`, or a `sample` option other than `level()`
- a builtin or constructor with extra or missing arguments
- a kernel without its workgroup size in `MODULES`
