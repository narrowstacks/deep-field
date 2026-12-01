import simd

// Helpers for the uniform layouts, which GPULayouts.swift defines (generated from
// shaders/gpu_layouts.def, like the shaders' and the Windows port's copies).

extension PlanetGPU {
    package static let empty = PlanetGPU()
}

extension StarGPU {
    package static let empty = StarGPU()
}

extension LightGPU {
    package static let empty = LightGPU()
}

extension GalaxyGPU {
    package static let empty = GalaxyGPU()
}
