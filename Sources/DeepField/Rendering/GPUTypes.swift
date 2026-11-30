import simd

// Helpers for the uniform layouts, which GPULayouts.swift defines (generated from
// shaders/gpu_layouts.def, like the shaders' and the Windows port's copies).

extension PaletteGPU {
    init(_ p: PaletteConfig) {
        typealias L = PickedColor.Level
        self.init(receding: p.receding.light(L.diskReceding), approaching: p.approaching.light(L.diskApproaching),
                  core: p.core.light(L.diskCore), ring: p.ring.light(L.ring),
                  nebulaA: p.nebulaA.simd, nebulaB: p.nebulaB.simd, farA: p.farA.simd, farB: p.farB.simd,
                  starWarm: p.starWarm.simd, starCool: p.starCool.simd, galaxy: p.galaxy.simd)
    }
}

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
