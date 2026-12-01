import simd

/// Everything the CPU hands the GPU for one frame, before the renderer adds what depends on its
/// own resources (whether the Earth maps loaded, the cloud layers, the aurora's table). Built by
/// the Rust core (`Core.frame`), which the Windows port shares.
struct FrameBuffers {
    var frame: FrameParams
    var palette: PaletteGPU
    var events: EventsGPU
    var galaxy: GalaxyGPU
    var scene: SceneParamsGPU
    var planets: [PlanetGPU]
    var stars: [StarGPU]
    var lights: [LightGPU]
    /// Live Earth's planets and their labels; empty for other scenes.
    var skyPlanets: [SkyPlanetGPU]
    var labels: [SIMD4<Float>]
}
