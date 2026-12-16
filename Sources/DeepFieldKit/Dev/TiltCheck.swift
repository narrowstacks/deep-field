import Foundation

/// Part of `--check-customization`: a smoke test of the bridge that switches scenes and reads
/// their traits. The rules themselves (each scene keeps its own tilt and image settings through
/// switches, saves, presets, resets and the command line) are the core's, and its tests check
/// them (`tilt_check` and the tests beside it in crates/core/src/config.rs); this checks that the Mac
/// reaches them whole, and the Swift that reads tilts (thumbnails, the bake key, the reset help).
package enum TiltCheck {
    private static let all = SceneKind.allCases, tilted = all.filter(\.hasTilt)

    /// What `kind` shows, switched to on a copy as thumbnails and exports do.
    private static func shown(_ c: WallpaperConfig, _ kind: SceneKind) -> Double {
        var c = c
        c.scene = kind
        return c.cameraTilt
    }

    private static func shown(_ c: WallpaperConfig) -> [SceneKind: Double] {
        Dictionary(uniqueKeysWithValues: all.map { ($0, shown(c, $0)) })
    }

    /// `c` with every scene that has a tilt at its own, 2 degrees and up, its own image settings
    /// for the comet, and `scene` active.
    private static func distinct(_ c: WallpaperConfig, active: SceneKind) -> WallpaperConfig {
        var c = c
        for (i, kind) in tilted.enumerated() {
            c.scene = kind
            c.tilt = 2 + Double(i)
        }
        c.scene = .comet
        c.sceneHasOwnImage = true
        c.bloom = 2.5
        // parked by leaving, as a save after a visit would hold it
        c.scene = .blackHole
        c.scene = active
        return c
    }

    private static func load(_ dict: [String: Any]) -> WallpaperConfig? {
        (try? JSONSerialization.data(withJSONObject: dict)).flatMap(WallpaperConfig.decode)
    }

    /// The config's saved JSON as a dictionary.
    private static func object(_ c: WallpaperConfig) -> [String: Any] {
        (try? JSONEncoder().encode(c)).flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: Any] } ?? [:]
    }

    private static func value(at path: [String], in dict: [String: Any]) -> Any? {
        var current: Any? = dict
        for p in path { current = (current as? [String: Any])?[p] }
        return current
    }

    private static func setting(_ value: Any, at path: [String], in dict: [String: Any]) -> [String: Any] {
        var d = dict
        guard let first = path.first else { return d }
        d[first] = path.count == 1 ? value : setting(value, at: Array(path.dropFirst()), in: d[first] as? [String: Any] ?? [:])
        return d
    }

    /// A save by a version with one shared tilt.
    package static func oldSave(_ scene: SceneKind, tilt: Double) -> [String: Any] {
        var dict = object(WallpaperConfig())
        dict["sceneTilt"] = nil
        dict["sharedTilt"] = nil
        dict["scene"] = scene.rawValue
        dict["tilt"] = tilt
        return dict
    }

    package static func failures() -> [String] {
        var failures: [String] = []
        func expect(_ ok: Bool, _ what: String) { if !ok { failures.append(what) } }
        let d = WallpaperConfig()

        // the traits table and the reset table agree, and the table has the traits the Swift
        // used to spell out
        for kind in all {
            expect(kind.hasTilt == WallpaperConfig.sceneKeys(kind).contains("tilt"), "\(kind): the slider and the reset disagree about tilt")
        }
        expect(SceneKind.listed == all.filter { $0 != .nebula } && [SceneKind.galaxy, .tidalDisruption, .quasar, .liveEarth, .earthFromMoon, .liveMoon].allSatisfy { !$0.hasTilt }
               && all.filter(\.drawsRealSky) == [.liveEarth, .earthFromMoon, .liveMoon] && all.filter(\.showsLiveEarth) == [.liveEarth, .earthFromMoon] && all.filter(\.hasPlanets) == [.blackHole, .wormhole, .binary, .trinary]
               && (SceneKind.auroraOrbit.extraBloom, SceneKind.eclipse.extraBloom, SceneKind.comet.extraBloom) == (0.4, -0.22, 0)
               && (SceneKind.blackHole.lensing, SceneKind.wormhole.lensing, SceneKind.galaxy.lensing) == (1, 2, 0),
               "the core's scene traits")

        // picking a scene is the core's switch: the same as the command line's `scene=`, and
        // switching on a copy shows each scene's own tilt
        for active in [SceneKind.blackHole, .comet, .galaxy, .liveEarth] {
            let c = distinct(d, active: active)
            for kind in all {
                var picked = c
                picked.scene = kind
                let typed = try? ConfigKeys.apply(["scene=\(kind.rawValue)"], to: c, listedScenesOnly: false)
                expect(typed?.config == picked, "picking \(kind) on \(active) isn't the core's switch")
            }
            var v = c
            for kind in all + all.reversed() { v.scene = kind }
            v.scene = active
            expect(v == c, "visiting every scene and coming back to \(active) changed the settings")
            expect(v.hasOwnImage(.comet) && (active == .comet) == (v.bloom == 2.5), "\(active): the comet's own image settings")
        }
        let c = distinct(d, active: .blackHole)
        var galaxy = c
        galaxy.galaxyView = 33
        let want: [SceneKind: Double] = Dictionary(uniqueKeysWithValues: tilted.enumerated().map { ($1, 2 + Double($0)) })
        expect(shown(galaxy).allSatisfy { kind, t in
            t == (want[kind] ?? (kind == .galaxy ? 33 : kind == .tidalDisruption ? c.tdeView : WallpaperConfig.defaultTilt))
        }, "the core's camera tilts: \(shown(galaxy))")

        // scenes without a tilt draw the same whatever is set, even set directly
        for kind in all where !kind.hasTilt {
            var c = d, t = d
            c.scene = kind
            t.scene = kind
            t.tilt = 20
            let bake = { (c: WallpaperConfig) in withUnsafeBytes(of: CoreBake(CoreConfig.for(c), width: 1600, height: 1000)!.params) { Data($0) } }
            expect(t.bakeKey == c.bakeKey && bake(t) == bake(c), "a tilt moved \(kind)")
        }

        // only the active scene's tilt is part of its bake and its thumbnail
        let noon = Date(timeIntervalSince1970: 1_790_000_000)
        for active in [SceneKind.blackHole, .comet, .galaxy, .liveEarth] {
            let c = distinct(d, active: active)
            for kind in tilted {
                var other = c
                other.scene = kind
                other.tilt = 24.5
                other.scene = active
                let own = kind == active
                expect((c.bakeKey == other.bakeKey) != own, "\(active)'s bake, after \(kind)'s tilt")
                let a = c.stillSettings(all, at: noon), b = other.stillSettings(all, at: noon)
                expect(all.filter { a[$0] != b[$0] } == [kind], "thumbnails due on \(active) after \(kind)'s tilt")
            }
        }

        // the reset help names the scenes a reset really reaches
        for kind in SceneKind.listed {
            var reached: Set<SceneKind> = []
            let before = object(d), old = d.stillSettings(SceneKind.listed, at: noon)
            for key in WallpaperConfig.sceneKeys(kind) where key != "tilt" {
                let path = key.split(separator: ".").map(String.init)
                let value = value(at: path, in: before)
                let changed: Any
                if let rgb = value as? [String: Any], rgb.count == 3, rgb["r"] != nil { changed = ["r": 0.25, "g": 0.5, "b": 0.125] }
                else if let n = value as? NSNumber, CFGetTypeID(n) == CFBooleanGetTypeID() { changed = !n.boolValue }
                else if let n = value as? Double { changed = n + 1 }
                else { continue }
                let c = load(setting(changed, at: path, in: before)) ?? d
                let new = c.stillSettings(SceneKind.listed, at: noon)
                for other in SceneKind.listed where other != kind && old[other] != new[other] { reached.insert(other) }
            }
            var text = kind.sharedNote ?? "", named: Set<SceneKind> = []
            // longest first: "Black Hole" is in other titles
            for other in all.sorted(by: { $0.title.count > $1.title.count }) where text.contains(other.title) {
                named.insert(other)
                text = text.replacingOccurrences(of: other.title, with: "")
            }
            // each note starts with its own scene's name
            named.remove(kind)
            expect(named == reached, "\(kind)'s reset reaches \(reached.map(\.title).sorted()), its help names \(named.map(\.title).sorted())")
        }

        return failures
    }
}
