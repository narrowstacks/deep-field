import Metal
import QuartzCore

/// Static per-pixel lookups from a bake (see the texture slot list in ShaderSource.swift).
package struct Baked {
    /// One per `Renderer.Slot`; slots the scene doesn't use hold a shared 1x1 placeholder.
    let textures: [MTLTexture]
    package let key: WallpaperConfig.BakeKey
    /// Whether planet orbit-shell crossings were recorded (lensed scenes with planets).
    let shells: Bool
    /// GPU memory held by this bake's own textures.
    package let bytes: Int
    /// The core's side of the bake: its parameters, and the camera the rays were traced from.
    /// Frames drawn from this bake use that camera too, so while a new tilt waits for its bake
    /// the view holds still instead of moving its camera through the old rays.
    let core: CoreBake

    /// The shaded size it was traced at (the direction lookup is allocated for every scene).
    package var size: (Int, Int) { (textures[Renderer.Slot.dir.rawValue].width, textures[Renderer.Slot.dir.rawValue].height) }

    /// Whether this bake still serves `c`, or it needs a new one.
    /// Compared with what the core holds for `c` (the default look if it couldn't read `c`), so a
    /// fallback bake is never kept for a config that reads, nor another scene's for one that doesn't.
    package func matches(_ c: WallpaperConfig) -> Bool {
        let core = CoreConfig.for(c)
        return key == core.drawn.bakeKey && shells == core.needsShells
    }
}

package final class Renderer {
    package static let shared = Renderer()

    package let device: MTLDevice
    package let queue: MTLCommandQueue
    private let bakePipelines: [SceneKind: MTLComputePipelineState]
    private let skyPipeline: MTLComputePipelineState
    private let framePipelines: [SceneKind: MTLRenderPipelineState]
    private let library: MTLLibrary
    /// Bloom: the scene passes writing linear light to a float target (built on first use), the
    /// bright pass, the blur, the composite, and the intermediate textures per target size.
    private var linearPipelines: [String: MTLRenderPipelineState] = [:]
    private let bloomBright: MTLComputePipelineState
    private let bloomBlur: MTLComputePipelineState
    private let bloomDown: MTLComputePipelineState
    private let imagePipeline: MTLRenderPipelineState
    private let transitionPipeline: MTLRenderPipelineState
    private var bloomTargets: [SIMD2<Int>: BloomTargets] = [:]
    private let bloomLock = NSLock()
    /// Text over finished frames (`labelFragment`), one pipeline per target format, built on first use.
    private var labelPipelines: [MTLPixelFormat: MTLRenderPipelineState] = [:]
    /// Fills the aurora's per-frame table of its curtains along the oval (`auroraLUT`).
    private let auroraLUTPipeline: MTLComputePipelineState
    /// The aurora's table, built on first use and shared by every view (guarded by `bloomLock`).
    private var auroraLUT: MTLTexture?
    /// Fills Earth from the Moon's terrain texture (`earthFromMoonTerrain`), once.
    private let moonTerrainPipeline: MTLComputePipelineState
    /// The Moon's ground round the summit, built on first use and shared (guarded by `bloomLock`).
    private var moonTerrain: MTLTexture?

    private struct BloomTargets {
        let hdr: MTLTexture       // the scene's linear light, full size
        /// Ping-pong pairs for the blur: quarter size, then each level half the one before.
        let levels: [(a: MTLTexture, b: MTLTexture)]
    }
    let start = CACurrentMediaTime()
    /// Bound in place of the textures a scene doesn't use.
    private let placeholder: MTLTexture

    /// Bake texture slots, matching the shaders' [[texture(n)]] indices.
    enum Slot: Int, CaseIterable {
        case hitA, hitB, sky, shell0P, shell0D, shell1P, shell1D, dir, info, starId
    }

    private init() {
        guard let device = MTLCreateSystemDefaultDevice(), let queue = device.makeCommandQueue() else {
            fatalError("Metal is not available")
        }
        self.device = device
        self.queue = queue
        do {
            let lib = try device.makeLibrary(source: ShaderSource.full, options: nil)
            func compute(_ name: String) throws -> MTLComputePipelineState {
                try device.makeComputePipelineState(function: lib.makeFunction(name: name)!)
            }
            func render(_ fragment: String) throws -> MTLRenderPipelineState {
                try Self.renderPipeline(device, lib, fragment, format: .bgra8Unorm)
            }
            library = lib
            // each scene's kernel and fragment function are its recipe's, each built once
            var kernels: [String: MTLComputePipelineState] = [:]
            for s in SceneKind.allCases where kernels[s.recipe.bake] == nil { kernels[s.recipe.bake] = try compute(s.recipe.bake) }
            bakePipelines = Dictionary(uniqueKeysWithValues: SceneKind.allCases.map { ($0, kernels[$0.recipe.bake]!) })
            skyPipeline = try compute("skyPass")
            let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .rgba16Float, width: 1, height: 1, mipmapped: false)
            d.usage = [.shaderRead, .shaderWrite]
            d.storageMode = .private
            placeholder = device.makeTexture(descriptor: d)!
            var byName: [String: MTLRenderPipelineState] = [:]
            for s in SceneKind.allCases where byName[s.recipe.fragment] == nil { byName[s.recipe.fragment] = try render(s.recipe.fragment) }
            framePipelines = Dictionary(uniqueKeysWithValues: SceneKind.allCases.map { ($0, byName[$0.recipe.fragment]!) })
            bloomBright = try compute("bloomBright")
            bloomBlur = try compute("bloomBlur")
            bloomDown = try compute("bloomDown")
            auroraLUTPipeline = try compute("auroraLUT")
            moonTerrainPipeline = try compute("earthFromMoonTerrain")
            imagePipeline = try render("imageFragment")
            transitionPipeline = try render("transitionFragment")
        } catch {
            fatalError("Shader compile failed: \(error)")
        }
    }

    /// Seconds on the scenes' clock: since the renderer started, slowed while reduced motion calms
    /// the wallpaper. The clock carries on from where it is when the rate changes, as the core's
    /// `MotionClock` does, so nothing jumps; until then it reads real time exactly.
    package var elapsed: Double {
        clockLock.lock(); defer { clockLock.unlock() }
        return sceneTime(CACurrentMediaTime() - start)
    }
    private var clockAnchor = (real: 0.0, scene: 0.0, rate: 1.0)
    // the anchor's three numbers change together on the main thread; the lock keeps a reader on
    // another thread from seeing half of a change
    private let clockLock = NSLock()
    private func sceneTime(_ real: Double) -> Double { clockAnchor.scene + (real - clockAnchor.real) * clockAnchor.rate }

    /// Posted on the main thread when `motion` changes.
    package static let motionChanged = Notification.Name("DeepFieldReducedMotionChanged")
    /// Whether the system asks apps to reduce motion (the app sets it from NSWorkspace).
    package var systemReduceMotion = false {
        didSet { if systemReduceMotion != oldValue { updateMotion() } }
    }
    /// What reduced motion does now, for the live wallpaper and the preview; renders and exports
    /// pass `calm` themselves and keep full motion.
    package private(set) var motion = ReducedMotion.full

    /// Works `motion` out again for the config now (called as it or the system setting changes).
    package func updateMotion() {
        let m = ReducedMotion.effective(ConfigStore.shared.config, systemReduceMotion: systemReduceMotion)
        guard m != motion else { return }
        clockLock.lock()
        if m.rate != clockAnchor.rate {
            let real = CACurrentMediaTime() - start
            clockAnchor = (real: real, scene: sceneTime(real), rate: m.rate)
        }
        clockLock.unlock()
        motion = m
        NotificationCenter.default.post(name: Self.motionChanged, object: nil)
    }

    private static func renderPipeline(_ device: MTLDevice, _ lib: MTLLibrary, _ fragment: String,
                                       format: MTLPixelFormat) throws -> MTLRenderPipelineState {
        let desc = MTLRenderPipelineDescriptor()
        desc.vertexFunction = lib.makeFunction(name: "fullscreenVertex")
        desc.fragmentFunction = lib.makeFunction(name: fragment)
        desc.colorAttachments[0].pixelFormat = format
        return try device.makeRenderPipelineState(descriptor: desc)
    }

    package func makeTexture(_ fmt: MTLPixelFormat, _ w: Int, _ h: Int, usage: MTLTextureUsage = [.shaderRead, .shaderWrite]) -> MTLTexture? {
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: fmt, width: w, height: h, mipmapped: false)
        d.usage = usage
        d.storageMode = .private
        return device.makeTexture(descriptor: d)
    }

    /// Pixel format of each slot for a config, from the scene's recipe; nil = unused (placeholder
    /// bound).
    static func formats(for c: WallpaperConfig) -> [MTLPixelFormat?] {
        let r = c.scene.recipe
        return (CoreConfig.for(c).needsShells ? r.shellSlots : r.slots).map { $0.map(pixelFormat) }
    }

    /// The Metal format the core names.
    private static func pixelFormat(_ name: String) -> MTLPixelFormat {
        switch name {
        case "rgba32Float": .rgba32Float
        case "rgba16Float": .rgba16Float
        case "rgba16Unorm": .rgba16Unorm
        case "rgba16Snorm": .rgba16Snorm
        case "rg16Snorm": .rg16Snorm
        case "r32Float": .r32Float
        case "r16Uint": .r16Uint
        default: fatalError("the core named a bake format the renderer doesn't know: \(name)")
        }
    }

    /// Trace every pixel's light ray once. Reruns only when the size or a bake-affecting setting
    /// changes. Textures of `old` are reused where size and format match.
    package func bake(width w: Int, height h: Int, config c: WallpaperConfig, wait: Bool, reusing old: Baked? = nil) -> Baked? {
        guard let cb = queue.makeCommandBuffer(),
              let baked = encodeBake(cb, width: w, height: h, config: c, reusing: old) else { return nil }
        cb.commit()
        if wait { cb.waitUntilCompleted() }
        return baked
    }

    /// Encodes the ray bake and the sky pass into `cb` without committing it.
    func encodeBake(_ cb: MTLCommandBuffer, width w: Int, height h: Int, config c: WallpaperConfig,
                    reusing old: Baked? = nil) -> Baked? {
        // what the core holds for `c`: the default look whole if it couldn't read `c`, so the
        // pipeline and textures fit its buffers, and the bake is kept under it
        let core = CoreConfig.for(c)
        let look = core.drawn
        var textures: [MTLTexture] = []
        var bytes = 0
        for (i, format) in Self.formats(for: look).enumerated() {
            guard let format else { textures.append(placeholder); continue }
            if let prev = old?.textures[i], prev !== placeholder, prev.pixelFormat == format,
               prev.width == w, prev.height == h {
                textures.append(prev)
            } else {
                guard let t = makeTexture(format, w, h) else { return nil }
                textures.append(t)
            }
            bytes += textures[i].allocatedSize
        }
        // the core's half first: an encoder left open by a failed bake would fail Metal's checks
        guard let pipeline = bakePipelines[look.scene], let bake = CoreBake(core, width: w, height: h),
              let enc = cb.makeComputeCommandEncoder() else { return nil }
        let shells = bake.shells
        var p = bake.params
        enc.setComputePipelineState(pipeline)
        enc.setTextures(textures, range: 0..<textures.count)
        enc.setBytes(&p, length: MemoryLayout<BakeParams>.stride, index: 0)
        var tde = bake.scene
        UniformTap.record("bake", p)
        UniformTap.record("bakeScene", tde)
        enc.setBytes(&tde, length: MemoryLayout<SceneParamsGPU>.stride, index: 1)
        let grid = MTLSize(width: w, height: h, depth: 1), group = MTLSize(width: 8, height: 8, depth: 1)
        enc.dispatchThreads(grid, threadsPerThreadgroup: group)
        enc.endEncoding()
        // second pass (own encoder, so it sees the finished ray bake): sky lookups, filtered by
        // how much lensing squeezes the sky into each pixel
        guard let skyEnc = cb.makeComputeCommandEncoder() else { return nil }
        skyEnc.setComputePipelineState(skyPipeline)
        skyEnc.setTexture(textures[Slot.dir.rawValue], index: 0)
        skyEnc.setTexture(textures[Slot.info.rawValue], index: 1)
        skyEnc.setTexture(textures[Slot.sky.rawValue], index: 2)
        skyEnc.setTexture(textures[Slot.starId.rawValue], index: 3)
        skyEnc.setBytes(&p, length: MemoryLayout<BakeParams>.stride, index: 0)
        skyEnc.dispatchThreads(grid, threadsPerThreadgroup: group)
        skyEnc.endEncoding()
        return Baked(textures: textures, key: look.bakeKey, shells: shells, bytes: bytes, core: bake)
    }

    /// `elapsed` is seconds since launch (Double, so long orbital periods stay precise).
    /// `orbitTime`, if given, holds planets and star orbits at that time instead (phone loops).
    /// With bloom on, the scene renders its linear light to a float texture, and the bloom passes
    /// and the final tone map and dither (`imageFragment`) follow; with it off (the default) the
    /// scene pass finishes the image itself and nothing else runs.
    /// `demo` holds the events started by hand (Show Me, `--demo`): event kind id to start time.
    /// `earthTimeLapse` runs Live Earth's clock that many Earth seconds per scene second.
    /// `wallClock` is now (Unix seconds); a caller drawing two looks at once reads it once for both.
    /// False when nothing was drawn to `target`, so the caller mustn't show or sample it.
    @discardableResult
    /// `clockBase` is where the look's shader clock counts from (CoreClock).
    package func encodeFrame(_ cb: MTLCommandBuffer, target: MTLTexture, baked: Baked, elapsed: Double,
                     clockBase: Double = 0, config c: WallpaperConfig, events: EventSchedule,
                     orbitTime: Double? = nil, demo: [UInt64: Double] = ConfigStore.shared.demoEvents,
                     earthTimeLapse: Double = LiveEarthClock.timeLapse,
                     wallClock: Double = Date().timeIntervalSince1970, calm: Bool = false) -> Bool {
        // the look the core's buffers are for, drawn whole (see `encodeBake`)
        let core = CoreConfig.for(c)
        let c = core.drawn
        let bloomAmount = c.bloom + c.scene.extraBloom
        let bloom = bloomAmount > 0 ? bloomResources(for: c.scene, width: target.width, height: target.height) : nil
        // the core's Live Earth and the past clouds below see the same moment
        let now = wallClock

        // nil only when the core failed this view's first frame; nothing to draw until it doesn't
        guard let built = Core.frame(core, elapsed: elapsed, clockBase: clockBase, width: target.width,
                                     height: target.height,
                                     bake: baked.core, events: events.core, demo: demo, orbitTime: orbitTime,
                                     bloomOn: bloom != nil, wallClock: now,
                                     earthTimeLapse: earthTimeLapse, calm: calm) else { return false }
        var f = built.frame, palette = built.palette, ev = built.events, galaxy = built.galaxy
        var sceneParams = built.scene
        var planets = built.planets, stars = built.stars, lights = built.lights
        UniformTap.record("planets", planets)
        UniformTap.record("stars", stars)
        UniformTap.record("lights", lights)
        // setFragmentBytes needs at least one element
        if planets.isEmpty { planets = [.empty] }
        if stars.isEmpty { stars = [.empty] }
        if lights.isEmpty { lights = [.empty] }
        // the aurora's table pass goes first, since a command buffer has one open encoder at a time
        let lut = c.scene == .auroraOrbit ? encodeAuroraLUT(cb, frame: &f, scene: &sceneParams) : nil
        let terrain = c.scene == .earthFromMoon ? encodeMoonTerrain(cb, frame: &f, scene: &sceneParams) : nil
        let rp = MTLRenderPassDescriptor()
        rp.colorAttachments[0].texture = bloom?.targets.hdr ?? target
        rp.colorAttachments[0].loadAction = .dontCare
        rp.colorAttachments[0].storeAction = .store
        guard let enc = cb.makeRenderCommandEncoder(descriptor: rp) else { return false }
        enc.setRenderPipelineState(bloom?.scene ?? framePipelines[c.scene]!)
        enc.setFragmentTextures(baked.textures, range: 0..<baked.textures.count)
        if c.scene == .auroraOrbit {
            // the real Earth at night, if its maps are there (S.g.z tells the shader)
            let earth = EarthMaps.textures(device, queue)
            sceneParams.g.z = earth == nil ? 0 : 1
            enc.setFragmentTexture(earth?.lights ?? placeholder, index: 10)
            enc.setFragmentTexture(earth?.ground ?? placeholder, index: 11)
            enc.setFragmentTexture(lut ?? placeholder, index: 12)
        }
        var labels: [SIMD4<Float>] = []
        if c.scene.drawsRealSky {
            if c.scene == .liveMoon {
                bindLiveMoon(enc, &sceneParams)
            } else {
                bindLiveEarth(enc, c, elapsed: elapsed, now: now, timeLapse: earthTimeLapse, &sceneParams)
            }
            enc.setFragmentTexture(terrain ?? placeholder, index: 23)
            var planets = built.skyPlanets
            labels = built.labels
            UniformTap.record("skyPlanets", planets)
            UniformTap.record("labels", labels)
            if planets.isEmpty { planets = [SkyPlanetGPU()] }
            enc.setFragmentBytes(&planets, length: MemoryLayout<SkyPlanetGPU>.stride * planets.count, index: 8)
        }
        UniformTap.record("frame", f)
        UniformTap.record("events", ev)
        UniformTap.record("palette", palette)
        UniformTap.record("galaxy", galaxy)
        UniformTap.record("scene", sceneParams)
        enc.setFragmentBytes(&f, length: MemoryLayout<FrameParams>.stride, index: 0)
        enc.setFragmentBytes(&planets, length: MemoryLayout<PlanetGPU>.stride * planets.count, index: 1)
        enc.setFragmentBytes(&ev, length: MemoryLayout<EventsGPU>.stride, index: 2)
        enc.setFragmentBytes(&palette, length: MemoryLayout<PaletteGPU>.stride, index: 3)
        enc.setFragmentBytes(&stars, length: MemoryLayout<StarGPU>.stride * stars.count, index: 4)
        enc.setFragmentBytes(&lights, length: MemoryLayout<LightGPU>.stride * lights.count, index: 5)
        enc.setFragmentBytes(&galaxy, length: MemoryLayout<GalaxyGPU>.stride, index: 6)
        enc.setFragmentBytes(&sceneParams, length: MemoryLayout<SceneParamsGPU>.stride, index: 7)
        enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        enc.endEncoding()
        if let bloom { encodeBloom(cb, bloom.targets, target: target, frame: &f) }
        if !labels.isEmpty { encodeLabels(cb, target: target, labels: labels) }
        return true
    }

    /// Draws labels over the finished frame in `target`: solid letters and a soft shadow blended
    /// over it, after the tone map and dither, so the text stays clean. Each label is (left edge,
    /// vertical center, name, font pixel size), in target pixels.
    func encodeLabels(_ cb: MTLCommandBuffer, target: MTLTexture, labels: [SIMD4<Float>]) {
        bloomLock.lock()
        if labelPipelines[target.pixelFormat] == nil {
            let desc = MTLRenderPipelineDescriptor()
            desc.vertexFunction = library.makeFunction(name: "fullscreenVertex")
            desc.fragmentFunction = library.makeFunction(name: "labelFragment")
            let att = desc.colorAttachments[0]!
            att.pixelFormat = target.pixelFormat
            att.isBlendingEnabled = true
            att.sourceRGBBlendFactor = .sourceAlpha
            att.destinationRGBBlendFactor = .oneMinusSourceAlpha
            att.sourceAlphaBlendFactor = .zero
            att.destinationAlphaBlendFactor = .one
            labelPipelines[target.pixelFormat] = try? device.makeRenderPipelineState(descriptor: desc)
        }
        let pipeline = labelPipelines[target.pixelFormat]
        bloomLock.unlock()
        let rp = MTLRenderPassDescriptor()
        rp.colorAttachments[0].texture = target
        rp.colorAttachments[0].loadAction = .load
        rp.colorAttachments[0].storeAction = .store
        guard let pipeline, let pass = cb.makeRenderCommandEncoder(descriptor: rp) else { return }
        var list = labels
        var info = SIMD4<Float>(Float(labels.count), 0.82, 0.55, 0)
        pass.setRenderPipelineState(pipeline)
        pass.setFragmentBytes(&list, length: MemoryLayout<SIMD4<Float>>.stride * list.count, index: 0)
        pass.setFragmentBytes(&info, length: MemoryLayout<SIMD4<Float>>.stride, index: 1)
        pass.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        pass.endEncoding()
    }

    /// Mixes two finished frames into `target` with a transition (`transitionFragment`):
    /// `progress` 0 shows `from`, 1 shows `to`. `seed` varies the pattern or direction, and the
    /// two configs give the levels and dither the mix is dithered back onto.
    package func encodeTransition(_ cb: MTLCommandBuffer, target: MTLTexture, from: MTLTexture, to: MTLTexture,
                          progress: Double, seed: Float, style: TransitionStyle,
                          fromConfig: WallpaperConfig, toConfig: WallpaperConfig) {
        let rp = MTLRenderPassDescriptor()
        rp.colorAttachments[0].texture = target
        rp.colorAttachments[0].loadAction = .dontCare
        rp.colorAttachments[0].storeAction = .store
        guard let pass = cb.makeRenderCommandEncoder(descriptor: rp) else { return }
        var params = [SIMD4<Float>(Float(min(max(progress, 0), 1)), seed, style.shaderIndex, 0),
                      SIMD4<Float>(Float(fromConfig.levels), fromConfig.dither.shaderIndex,
                                   Float(toConfig.levels), toConfig.dither.shaderIndex)]
        pass.setRenderPipelineState(transitionPipeline)
        pass.setFragmentTexture(from, index: 0)
        pass.setFragmentTexture(to, index: 1)
        pass.setFragmentBytes(&params, length: MemoryLayout<SIMD4<Float>>.stride * 2, index: 0)
        pass.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        pass.endEncoding()
    }

    /// Live Earth's maps (slots 10 to 22, see ShaderSource) and the live layers that are on, for
    /// Live Earth and Earth from the Moon; the flags in S.h tell the shader which ones it got.
    private func bindLiveEarth(_ enc: MTLRenderCommandEncoder, _ c: WallpaperConfig, elapsed: Double, now: Double,
                               timeLapse: Double, _ s: inout SceneParamsGPU) {
        let night = EarthMaps.textures(device, queue)
        let day = EarthMaps.dayTextures(device, queue)
        let feeds = LiveEarthFeeds.shared
        let clouds = c.earthClouds ? feeds.texture(.clouds, device, queue) : nil
        let aurora = c.earthAurora ? feeds.texture(.aurora, device, queue) : nil
        s.h.x = clouds == nil ? 0 : 1
        s.h.y = aurora == nil ? 0 : 1
        s.h.z = night == nil || day == nil ? 0 : 1
        let sky = EarthMaps.skyTextures(device, queue)
        s.j.z = sky == nil ? 0 : 1
        let textures: [MTLTexture?] = [night?.lights, night?.ground, day?.january, day?.july, day?.water, day?.moon, clouds, aurora,
                                       sky?.stars, sky?.milkyWay]
        for (i, t) in textures.enumerated() { enc.setFragmentTexture(t ?? placeholder, index: 10 + i) }
        // A frozen moment in the past (and a time-lapse running from one) shows that day's real
        // clouds, moving between frames; anything else keeps the live map.
        var moment: HistoricalClouds.Moment?
        if c.earthClouds && c.earthFreezeTime {
            let date = LiveEarthClock.date(c, elapsed: elapsed, now: now, timeLapse: timeLapse)
            var view = CoreConfig.liveEarthViewpoint(c, date: date.timeIntervalSince1970)
            if view.distance <= 0 {
                view = (HistoricalClouds.point(latitude: c.homeLatitude, longitude: c.homeLongitude), c.earthDistance)
            }
            moment = HistoricalClouds.shared.moment(date, home: view.point, distance: view.distance,
                                                    now: Date(timeIntervalSince1970: now), device: device, queue: queue)
        }
        s.p = SIMD4(moment == nil ? 0 : 1, moment?.fraction ?? 0, 0, 0)
        enc.setFragmentTexture(moment?.a ?? placeholder, index: 20)
        enc.setFragmentTexture(moment?.b ?? placeholder, index: 21)
        enc.setFragmentTexture(moment?.flow ?? placeholder, index: 22)
    }

    /// Live Moon's maps: the Moon's albedo (15) and relief (16), and the real sky (18, 19); the
    /// flags in h.z and j.z tell the shader which are there.
    private func bindLiveMoon(_ enc: MTLRenderCommandEncoder, _ s: inout SceneParamsGPU) {
        let moon = EarthMaps.moonTextures(device, queue)
        let sky = EarthMaps.skyTextures(device, queue)
        s.h.z = moon == nil ? 0 : 1
        s.j.z = sky == nil ? 0 : 1
        let textures: [MTLTexture?] = [nil, nil, nil, nil, nil, moon?.albedo, moon?.relief, nil, sky?.stars, sky?.milkyWay,
                                       nil, nil, nil]
        for (i, t) in textures.enumerated() { enc.setFragmentTexture(t ?? placeholder, index: 10 + i) }
    }

    /// Fills the aurora's per-frame table: everything about the curtains that depends only on the
    /// angle round the pole and on time. One texture serves every view, since all frames go
    /// through the one command queue, which runs each buffer's passes in order.
    private func encodeAuroraLUT(_ cb: MTLCommandBuffer, frame f: inout FrameParams,
                                 scene s: inout SceneParamsGPU) -> MTLTexture? {
        bloomLock.lock()
        if auroraLUT == nil {
            // 8192 texels round the pole: about six per cell of the finest ray noise
            auroraLUT = makeTexture(device.supports32BitFloatFiltering ? .rgba32Float : .rgba16Float, 8192, 2)
        }
        let lut = auroraLUT
        bloomLock.unlock()
        guard let lut, let enc = cb.makeComputeCommandEncoder() else { return nil }
        enc.setComputePipelineState(auroraLUTPipeline)
        enc.setTexture(lut, index: 0)
        enc.setBytes(&f, length: MemoryLayout<FrameParams>.stride, index: 0)
        enc.setBytes(&s, length: MemoryLayout<SceneParamsGPU>.stride, index: 1)
        enc.dispatchThreads(MTLSize(width: lut.width, height: 1, depth: 1),
                            threadsPerThreadgroup: MTLSize(width: 64, height: 1, depth: 1))
        enc.endEncoding()
        return lut
    }

    /// Earth from the Moon's terrain texture, filled the first time the scene draws: the ground
    /// never changes, so the marches read it instead of working out every crater at every step.
    private func encodeMoonTerrain(_ cb: MTLCommandBuffer, frame f: inout FrameParams,
                                   scene s: inout SceneParamsGPU) -> MTLTexture? {
        bloomLock.lock()
        defer { bloomLock.unlock() }
        if let moonTerrain { return moonTerrain }
        // half floats, as on Windows and Linux (which can't write wider): the heights are kept
        // above the smooth peak, small enough for them to hold to well under a meter near the summit
        guard let tex = makeTexture(.rgba16Float, 1024, 1024),
              let enc = cb.makeComputeCommandEncoder() else { return nil }
        enc.setComputePipelineState(moonTerrainPipeline)
        enc.setTexture(tex, index: 0)
        enc.setBytes(&f, length: MemoryLayout<FrameParams>.stride, index: 0)
        enc.setBytes(&s, length: MemoryLayout<SceneParamsGPU>.stride, index: 1)
        enc.dispatchThreads(MTLSize(width: 1024, height: 1024, depth: 1),
                            threadsPerThreadgroup: MTLSize(width: 8, height: 8, depth: 1))
        enc.endEncoding()
        moonTerrain = tex
        return tex
    }

    /// The scene's linear-light pipeline and the intermediate textures for a target size.
    private func bloomResources(for scene: SceneKind, width w: Int, height h: Int)
        -> (scene: MTLRenderPipelineState, targets: BloomTargets)? {
        bloomLock.lock()
        defer { bloomLock.unlock() }
        let name = scene.recipe.fragment
        if linearPipelines[name] == nil {
            linearPipelines[name] = try? Self.renderPipeline(device, library, name, format: .rgba16Float)
        }
        let size = SIMD2(w, h)
        if bloomTargets[size] == nil {
            guard let hdr = makeTexture(.rgba16Float, w, h, usage: [.renderTarget, .shaderRead]) else { return nil }
            // enough levels for the widest radius on a 6K display (sigma ~100 quarter texels)
            var levels: [(a: MTLTexture, b: MTLTexture)] = []
            var lw = max(1, (w + 3) / 4), lh = max(1, (h + 3) / 4)
            while levels.count < 7 {
                guard let a = makeTexture(.rgba16Float, lw, lh), let b = makeTexture(.rgba16Float, lw, lh) else { return nil }
                levels.append((a, b))
                if min(lw, lh) < 8 { break }
                lw = (lw + 1) / 2; lh = (lh + 1) / 2
            }
            if bloomTargets.count >= 6 { bloomTargets.removeAll() }   // sizes come and go (previews, exports)
            bloomTargets[size] = BloomTargets(hdr: hdr, levels: levels)
        }
        guard let pipeline = linearPipelines[name], let targets = bloomTargets[size] else { return nil }
        return (pipeline, targets)
    }

    /// Bright pass into a quarter-size texture, halved until the glow's sigma is 3 texels or less,
    /// a horizontal and a vertical blur there, then the composite that adds the glow and tone
    /// maps, quantizes and dithers into `target`.
    private func encodeBloom(_ cb: MTLCommandBuffer, _ t: BloomTargets, target: MTLTexture, frame f: inout FrameParams) {
        guard let enc = cb.makeComputeCommandEncoder() else { return }
        func dispatch(_ out: MTLTexture) {
            enc.dispatchThreads(MTLSize(width: out.width, height: out.height, depth: 1),
                                threadsPerThreadgroup: MTLSize(width: 8, height: 8, depth: 1))
        }
        enc.setComputePipelineState(bloomBright)
        enc.setTexture(t.hdr, index: 0)
        enc.setTexture(t.levels[0].a, index: 1)
        enc.setBytes(&f, length: MemoryLayout<FrameParams>.stride, index: 0)
        dispatch(t.levels[0].a)
        // the radius is a fraction of the frame's shorter side, so the glow looks the same at any size
        var sigma = f.bloom.w * Float(min(t.levels[0].a.width, t.levels[0].a.height))
        var k = 0
        enc.setComputePipelineState(bloomDown)
        while sigma > 3, k + 1 < t.levels.count {
            enc.setTexture(t.levels[k].a, index: 0)
            enc.setTexture(t.levels[k + 1].a, index: 1)
            dispatch(t.levels[k + 1].a)
            k += 1
            sigma /= 2
        }
        // the 4x4 means already spread the light by about 0.4 texel squared at this level
        if k > 0 { sigma = max(sigma * sigma - 0.4, 0.25).squareRoot() }
        let (a, b) = t.levels[k]
        enc.setComputePipelineState(bloomBlur)
        for (src, dst, dir) in [(a, b, SIMD2<Float>(1, 0)), (b, a, SIMD2<Float>(0, 1))] {
            var params = SIMD4<Float>(dir.x, dir.y, sigma, 0)
            enc.setTexture(src, index: 0)
            enc.setTexture(dst, index: 1)
            enc.setBytes(&params, length: MemoryLayout<SIMD4<Float>>.stride, index: 0)
            dispatch(dst)
        }
        enc.endEncoding()

        let rp = MTLRenderPassDescriptor()
        rp.colorAttachments[0].texture = target
        rp.colorAttachments[0].loadAction = .dontCare
        rp.colorAttachments[0].storeAction = .store
        guard let pass = cb.makeRenderCommandEncoder(descriptor: rp) else { return }
        f.bloom.z = 0
        f.bloom.w = 1 / Float(4 << k)   // frame pixels to glow texels, for imageFragment
        pass.setRenderPipelineState(imagePipeline)
        pass.setFragmentTexture(t.hdr, index: 0)
        pass.setFragmentTexture(a, index: 1)
        pass.setFragmentBytes(&f, length: MemoryLayout<FrameParams>.stride, index: 0)
        pass.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        pass.endEncoding()
    }
}
