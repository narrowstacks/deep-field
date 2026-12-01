import simd

/// Everything the CPU hands the GPU for one frame, before the renderer adds what depends on its
/// own resources (whether the Earth maps loaded, the cloud layers, the aurora's table). Built by
/// the Rust core (`Core.frame`), which the Windows port shares.
package struct FrameBuffers {
    package var frame: FrameParams
    package var palette: PaletteGPU
    package var events: EventsGPU
    package var galaxy: GalaxyGPU
    package var scene: SceneParamsGPU
    package var planets: [PlanetGPU]
    package var stars: [StarGPU]
    package var lights: [LightGPU]
    /// Live Earth's planets and their labels; empty for other scenes.
    package var skyPlanets: [SkyPlanetGPU]
    package var labels: [SIMD4<Float>]
}
