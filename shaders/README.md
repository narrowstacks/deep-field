# Shaders

Deep Field's shaders, written once in Metal and shared by every platform.

- `metal/`: one file per area, joined in the order `metal/order.txt` lists (Metal needs
  declarations before use); a new file goes in that list too.
- The Mac app compiles the joined source when it starts (`Rendering/ShaderSource.swift`, which
  also documents the two stages, bake then a fragment shader per frame, and the texture slots).
  `scripts/build-app.sh` copies `metal/` into the app's `Resources/Shaders`; a `swift build` binary
  reads the repo's copy. The files stay out of SwiftPM targets, since Xcode's build system compiles any
  `.metal` file in a target with the Metal toolchain, which the app doesn't need.
- The Windows port translates the same files to WGSL when it builds (`msl2wgsl/` here), within
  the Metal subset listed in `crates/render-wgpu/wgsl/README.md`.

The buffers the shaders read are defined once in `gpu_layouts.def`. `generate_layouts.py` writes
them into the Metal (between the markers in `common.metal` and `skyPlanets.metal`), the Mac app's
`Rendering/GPULayouts.swift` and the Windows port's `gpu_types.rs`; `--check` fails if any is out
of date.
