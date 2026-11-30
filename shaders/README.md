# Shaders

Deep Field's shaders, written once in Metal and shared by every platform.

- `metal/`: one file per area. `ShaderSource.full` in `ShaderSource.swift` joins them in
  dependency order (Metal needs declarations before use); a new file goes in that list too.
- The Mac app builds this folder as the `DeepFieldShaders` target, which embeds the files in the
  code, and compiles the joined source when it starts.
- The Windows port translates the same files to WGSL when it builds (`windows/msl2wgsl`), within
  the Metal subset listed in `windows/shaders/README.md`.

`ShaderSource.swift` also documents the two stages (bake, then a fragment shader per frame) and
the texture slots.
