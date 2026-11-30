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

    /// The same buffers from the Swift scene code, for `--check-frame-core` until that code goes.
    static func swift(_ c: WallpaperConfig, elapsed: Double, width: Int, height: Int, baked: Baked,
                      events: EventSchedule, demo: [UInt64: Double], orbitTime: Double?, bloomOn: Bool) -> FrameBuffers {
        let aspect = Double(width) / Double(height)
        let cam = baked.camera.aspect == aspect ? baked.camera : Camera(c, aspect: aspect)
        let planets = PlanetFactory.make(c).map { $0.gpu(elapsed: orbitTime ?? elapsed) }
        let stars = StarSystem.stars(c, elapsed: orbitTime ?? elapsed)
        let lights = StarSystem.lights(c, stars: stars)
        // a lensed scene baked without shells can't show planets (until the rebake catches up)
        let planetCount = Renderer.lensing(c.scene) > 0 && !baked.shells ? 0 : planets.count
        let bloomAmount = c.bloom + c.scene.extraBloom
        let wrap = Double(SceneGeometry.flowPeriod) * 1000   // disk animation is periodic in flowPeriod
        let pixelAngle = 2 * cam.tanHalf / Double(height)
        let f = FrameParams(time: Float(elapsed.truncatingRemainder(dividingBy: wrap)), levels: Float(c.levels),
                            diskIn: SceneGeometry.diskIn, diskOut: Float(c.diskSize),
                            exposure: Float(c.brightness), diskSpeed: Float(1.6 * c.diskSpeed),
                            flowPeriod: SceneGeometry.flowPeriod, planetCount: Float(planetCount),
                            shellR0: SceneGeometry.shellRadii[0], shellR1: SceneGeometry.shellRadii[1],
                            saturation: Float(c.saturation), scene: c.scene.shaderIndex,
                            dither: c.dither.shaderIndex, twinkle: Float(c.twinkles.rate),
                            pulsars: c.pulsars ? 1 : 0, skyBrightness: Float(c.nebula),
                            pixelAngle: Float(pixelAngle), starCount: Float(stars.count), lightCount: Float(lights.count),
                            ringStrength: Float(c.photonRing), nebulaType: c.nebulaType.shaderIndex,
                            screenScale: Float(cam.screenScale),
                            twinkleBrightness: Float(c.twinkleBrightness), twinkleSpeed: Float(c.twinkleSpeed),
                            camPos: SIMD4(cam.pos),
                            camRight: SIMD4(Float(cam.right.x), Float(cam.right.y), Float(cam.right.z), Float(width)),
                            camUp: SIMD4(Float(cam.up.x), Float(cam.up.y), Float(cam.up.z), Float(height)),
                            image: SIMD4(Float(c.contrast), Float(c.blackPoint), Float(c.highlights), Float(c.vignette)),
                            bloom: SIMD4(Float(bloomAmount), Float(c.bloomThreshold), bloomOn ? 1 : 0, Float(c.bloomRadius)))
        let ev = events.gpu(at: elapsed, config: c, camera: cam, heightPixels: height, demo: demo)
        let galaxy = c.scene == .galaxy ? GalaxyModel.gpu(c, elapsed: elapsed) : .empty
        var scene = SceneParams.build(c, elapsed: elapsed, camera: cam, width: width, height: height,
                                      events: events, demo: demo)
        var skyPlanets: [SkyPlanetGPU] = [], labels: [SIMD4<Float>] = []
        if c.scene == .liveEarth {
            skyPlanets = SceneParams.liveEarthPlanets(c, elapsed: elapsed, scene)
            labels = SceneParams.liveEarthLabels(c, skyPlanets, scene, camera: cam, width: width, height: height)
            scene.o.x = Float(skyPlanets.count)
        }
        return FrameBuffers(frame: f, palette: PaletteGPU(c.palette), events: ev, galaxy: galaxy, scene: scene,
                            planets: planets, stars: stars, lights: lights, skyPlanets: skyPlanets, labels: labels)
    }
}
