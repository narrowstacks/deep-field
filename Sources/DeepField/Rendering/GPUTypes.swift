import simd

// Helpers for the uniform layouts, which GPULayouts.swift defines (generated from
// shaders/gpu_layouts.def, like the shaders' and the Windows port's copies).

extension PlanetGPU {
    static let empty = PlanetGPU()
}

extension StarGPU {
    static let empty = StarGPU()
}

extension LightGPU {
    static let empty = LightGPU()
}

extension GalaxyGPU {
    static let empty = GalaxyGPU()
}
