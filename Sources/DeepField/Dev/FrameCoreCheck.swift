import Foundation
import simd

/// `--check-frame-core`: builds every scene's bake and frame buffers with the Rust core (what the
/// renderer binds) and with the Swift scene code, at several times, screen shapes and forced
/// events, and names every field that differs. Lives until the Swift scene code is deleted.
enum FrameCoreCheck {
    static let absTol: Float = 1e-5, relTol: Float = 1e-4   // as scripts/parity/compare.py

    static func run() -> Bool {
        var failures: [String] = []
        var frames = 0
        let sizes = [(1720, 720), (720, 1560)]
        for scene in SceneKind.allCases {
            var c = WallpaperConfig()
            c.scene = scene
            // Live Earth follows the wall clock unless frozen; hold it where both sides agree
            c.earthFreezeTime = true
            c.earthFrozenTime = 4_102_444_800
            for (w, h) in sizes {
                let core = CoreBake(CoreConfig.for(c), width: w, height: h)
                let baked = Baked(textures: [], key: c.bakeKey, shells: Renderer.needsShells(c), bytes: 0,
                                  camera: Camera(c, aspect: Double(w) / Double(h)), core: core)
                compare("\(scene.rawValue) \(w)x\(h) bake", swiftBake(c, w, h), core.params, &failures)
                let tde = c.scene == .tidalDisruption ? SceneParams.tidalDisruptionBake(c) : SceneParamsGPU()
                compare("\(scene.rawValue) \(w)x\(h) bakeScene", tde, core.scene, &failures)
                if core.shells != baked.shells { failures.append("\(scene.rawValue): shells") }

                var cases: [(String, Double, [UInt64: Double], Double?)] = [10.0, 300, 5000].map { ("t=\(Int($0))", $0, [:], nil) }
                cases += (1...25).map { ("event \($0)", 312, [UInt64($0): 300], nil) }
                cases.append(("orbit held", 300, [:], 40))
                for seed: UInt64 in [1, 42] {
                    let events = EventSchedule(seed: seed)
                    for (name, t, demo, orbit) in cases {
                        for bloom in [false, true] where bloom == false || name == "t=300" {
                            let label = "\(scene.rawValue) \(w)x\(h) seed \(seed) \(name)\(bloom ? " bloom" : "")"
                            let a = FrameBuffers.swift(c, elapsed: t, width: w, height: h, baked: baked, events: events,
                                                       demo: demo, orbitTime: orbit, bloomOn: bloom)
                            let b = Core.frame(CoreConfig.for(c), elapsed: t, width: w, height: h, bake: core,
                                               events: events.core, demo: demo, orbitTime: orbit, bloomOn: bloom)
                            compare(label, a, b, &failures)
                            frames += 1
                        }
                    }
                }
            }
        }
        // Live Earth's dev time-lapse, which the core has to follow too
        for lapse in [60.0, 3600] {
            SceneParams.earthTimeLapse = lapse
            var c = WallpaperConfig()
            c.scene = .liveEarth
            c.earthFreezeTime = true
            c.earthFrozenTime = 4_102_444_800
            let core = CoreBake(CoreConfig.for(c), width: 1720, height: 720)
            let baked = Baked(textures: [], key: c.bakeKey, shells: false, bytes: 0, camera: Camera(c, aspect: 1720.0 / 720),
                              core: core)
            let events = EventSchedule(seed: 1)
            for t in [10.0, 300, 5000] {
                let a = FrameBuffers.swift(c, elapsed: t, width: 1720, height: 720, baked: baked, events: events,
                                           demo: [:], orbitTime: nil, bloomOn: false)
                let b = Core.frame(CoreConfig.for(c), elapsed: t, width: 1720, height: 720, bake: core,
                                   events: events.core, demo: [:], orbitTime: nil, bloomOn: false)
                compare("liveEarth time-lapse \(Int(lapse)) t=\(Int(t))", a, b, &failures)
                frames += 1
            }
        }
        SceneParams.earthTimeLapse = 0

        for f in failures.prefix(60) { print("FAIL \(f)") }
        print(failures.isEmpty ? "\(frames) frames identical" : "\(failures.count) differences in \(frames) frames")
        return failures.isEmpty
    }

    private static func swiftBake(_ c: WallpaperConfig, _ w: Int, _ h: Int) -> BakeParams {
        let cam = Camera(c, aspect: Double(w) / Double(h))
        return BakeParams(width: Float(w), height: Float(h),
                          camDist: Float(cam.distance), camElev: Float(c.cameraTilt / 180 * .pi),
                          tanHalfFov: Float(cam.tanHalf), diskIn: SceneGeometry.diskIn,
                          diskOut: Float(c.scene == .tidalDisruption ? TDEGeometry.diskOuter * 1.2 : c.diskSize),
                          roll: Float(SceneGeometry.roll),
                          shellR0: SceneGeometry.shellRadii[0], shellR1: SceneGeometry.shellRadii[1],
                          throat: Float(c.throat), starDensity: Float(c.starDensity),
                          lensing: Renderer.lensing(c.scene), galaxies: c.galaxies ? 1 : 0,
                          lookX: Float(cam.look.x), lookY: Float(cam.look.y), milkyWay: c.milkyWay ? 1 : 0,
                          nebulaType: c.nebulaType.shaderIndex, nebulaSeed: Float(c.nebulaSeed),
                          shells: Renderer.needsShells(c) ? 1 : 0, skySeed: Float(c.skySeed % 1_000_000))
    }

    private static func compare(_ label: String, _ a: FrameBuffers, _ b: FrameBuffers, _ failures: inout [String]) {
        compare("\(label) frame", a.frame, b.frame, &failures)
        compare("\(label) palette", a.palette, b.palette, &failures)
        compare("\(label) events", a.events, b.events, &failures)
        compare("\(label) galaxy", a.galaxy, b.galaxy, &failures)
        compare("\(label) scene", a.scene, b.scene, &failures)
        compareList("\(label) planets", a.planets, b.planets, &failures)
        compareList("\(label) stars", a.stars, b.stars, &failures)
        compareList("\(label) lights", a.lights, b.lights, &failures)
        compareList("\(label) skyPlanets", a.skyPlanets, b.skyPlanets, &failures)
        compareList("\(label) labels", a.labels, b.labels, &failures)
    }

    private static func compareList<T>(_ label: String, _ a: [T], _ b: [T], _ failures: inout [String]) {
        guard a.count == b.count else { return failures.append("\(label): \(a.count) items vs \(b.count)") }
        for (i, (x, y)) in zip(a, b).enumerated() { compare("\(label)[\(i)]", x, y, &failures) }
    }

    private static func compare<T>(_ label: String, _ a: T, _ b: T, _ failures: inout [String]) {
        let n = MemoryLayout<T>.stride / MemoryLayout<Float>.stride
        let fa = withUnsafeBytes(of: a) { Array($0.bindMemory(to: Float.self).prefix(n)) }
        let fb = withUnsafeBytes(of: b) { Array($0.bindMemory(to: Float.self).prefix(n)) }
        var names: [String]?
        for i in 0..<n where !same(fa[i], fb[i]) {
            if names == nil { names = UniformTap.fieldNames(of: a, type: T.self) }
            let name = i < names!.count ? names![i] : "pad\(i)"
            failures.append("\(label).\(name): swift \(fa[i]) core \(fb[i])")
        }
    }

    private static func same(_ a: Float, _ b: Float) -> Bool {
        if a.isNaN || b.isNaN { return a.isNaN && b.isNaN }
        let d = abs(a - b)
        return d <= absTol || d <= relTol * max(abs(a), abs(b))
    }
}
