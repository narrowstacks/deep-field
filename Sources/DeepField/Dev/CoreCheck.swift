import AppIntents
import DeepFieldKit
import Foundation
import ImageIO

/// `--check-core`: hands configs to the Rust core and back, so the two config models can't drift
/// apart. Every key the Mac saves must survive the core unchanged, and the core must add none.
/// Also checks the calls the app makes through the core.
enum CoreCheck {
    static func run() -> Bool {
        var failures: [String] = []
        print("core \(Core.version)")

        var varied = WallpaperConfig()
        varied.scene = .gasGiant
        varied.gasWind = 3
        varied.gasZone = RGB(1, 0, 0)
        varied.bloom = 2
        varied.pixelSize = 6
        varied.palette.receding = RGB(0, 1, 0)
        for (name, config) in [("defaults", WallpaperConfig()), ("varied", varied)] {
            failures += compare(name, config)
        }

        // the check itself: a key only the Mac has must be reported
        if let data = try? JSONEncoder().encode(WallpaperConfig()),
           var dict = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
           let probe = try? JSONSerialization.data(withJSONObject: dict.merging(["probeOnlyOnMac": 1]) { a, _ in a }),
           let back = Core.normalized(probe).flatMap({ try? JSONSerialization.jsonObject(with: $0) }) {
            dict["probeOnlyOnMac"] = 1
            var found: [String] = []
            diff(dict, back, path: "probe", into: &found)
            if found != ["probe.probeOnlyOnMac: only the Mac has it"] { failures.append("the check missed a key the core dropped: \(found)") }
        } else {
            failures.append("probe: the core couldn't read it")
        }
        // the defaults the app reads from the core: an empty list here would leave the menus bare
        let palettes = PaletteConfig.presets
        let coreCount = Core.paletteJSON().flatMap { (try? JSONSerialization.jsonObject(with: $0)) as? [Any] }?.count ?? -1
        if palettes.isEmpty || palettes.count != coreCount || palettes.first?.0 != "Gargantua"
            || palettes.first?.1 != WallpaperConfig().palette {
            failures.append("palette presets: \(palettes.map(\.0))")
        }
        if Core.starColors.keys.sorted() != StarType.allCases.map(\.rawValue).sorted() {
            failures.append("star colors: \(Core.starColors.keys.sorted())")
        }
        failures += colorPresets(varied)
        failures += events()
        failures += liveEarthFeeds()
        failures += catalog()
        failures += focusSceneTitles()
        // a scene without its render recipe would stop the renderer
        if Set(RenderRecipe.all.keys) != Set(SceneKind.allCases) {
            failures.append("render recipes: \(RenderRecipe.all.keys.map(\.rawValue).sorted())")
        }
        // and one without its traits would stop the app as it lists the scenes
        if Set(SceneTraits.all.keys) != Set(SceneKind.allCases) {
            failures.append("scene traits: \(SceneTraits.all.keys.map(\.rawValue).sorted())")
        }
        failures += customizeSections()
        failures += savedSettings()

        // every screen gone (Show on Desktop off) counts as out of sight, so the shader clock
        // restarts when a screen comes back an hour later, not only when one was seen hidden
        let clock = CoreClock(), t = 5e5
        autoreleasepool {
            let screen = NSObject()
            clock.seen(screen, onScreen: true, asleep: false, now: t)
            clock.forget(screen, now: t + 1)
        }
        let before = clock.base
        clock.seen(NSObject(), onScreen: true, asleep: false, now: t + 3600)
        if clock.base == before { failures.append("clock: a screen shown an hour after every screen went didn't restart it") }

        // a panic in the core comes back as the call's failure value, logged, in the library the
        // app links (an abort here would mean unwinding is off in its build)
        let logged = Core.panicsLogged
        if !Core.panicContained() || Core.panicsLogged != logged + 1 {
            failures.append("a panic in the core wasn't contained and logged")
        }

        for f in failures { print("FAIL \(f)") }
        print(failures.isEmpty ? "core OK" : "\(failures.count) failures")
        return failures.isEmpty
    }

    /// The sections `deepfield customize --section` takes, which the core lists in its error for
    /// an unknown one, against the window's own. Run as in the app, where the check comes before
    /// anything opens.
    private static func customizeSections() -> [String] {
        let o = CLIService.run(["customize", "--section", "?"], cwd: "/", inApp: true)
        let core = o.err.components(separatedBy: "(choose from ").last?.components(separatedBy: ")").first?
            .components(separatedBy: ", ") ?? []
        let mine = CustomizeSection.allCases.map { "\($0)" }
        return core == mine ? [] : ["customize sections: the core's \(core), the window's \(mine) (\(o.err))"]
    }

    /// The event calls: the kinds by name, Show Me's answer either side of an eclipse's totality
    /// (as crates/core/src/sky_cover.rs tests it), and the start list.
    private static func events() -> [String] {
        var failures: [String] = []
        let named = EventSchedule.named
        if named.count != 23 || named.first?.name != "supernova" || named.first?.scene != nil
            || named.first(where: { $0.name == "cometImpact" })?.scene != .gasGiant {
            failures.append("event kinds: \(named.map(\.name))")
        }
        // the kinds the app names (Events.swift) are looked up in the core by name, and a name
        // it doesn't list would leave its Show Me button doing nothing
        let byName: [(String, EventSchedule.Kind)] = [
            ("supernova", EventSchedule.supernova), ("comet", EventSchedule.comet),
            ("farSupernova", EventSchedule.farSupernova), ("throatFlare", EventSchedule.throatFlare),
            ("infall", EventSchedule.infall), ("emergence", EventSchedule.emergence),
            ("cometOutburst", EventSchedule.cometOutburst), ("tailDisconnect", EventSchedule.tailDisconnect),
            ("stellarFlare", EventSchedule.stellarFlare), ("coronalEjection", EventSchedule.coronalEjection),
            ("prominenceEruption", EventSchedule.prominenceEruption), ("surge", EventSchedule.surge),
            ("shellEjection", EventSchedule.shellEjection), ("whiteStorm", EventSchedule.whiteStorm),
            ("substorm", EventSchedule.substorm), ("cometImpact", EventSchedule.cometImpact),
            ("accretionOutburst", EventSchedule.accretionOutburst), ("neutronMerger", EventSchedule.neutronMerger),
            ("quasarFlare", EventSchedule.quasarFlare), ("swarmWave", EventSchedule.swarmWave),
            ("starGlint", EventSchedule.starGlint), ("eclipseEruption", EventSchedule.eclipseEruption),
            ("blackHoleMerger", EventSchedule.blackHoleMerger),
        ]
        for (name, k) in byName where k.id == 0 || named.first(where: { $0.kind == k })?.name != name {
            failures.append("event kind \(name): the core has id \(k.id) as \(named.first(where: { $0.kind == k })?.name ?? "nothing")")
        }
        if Set(byName.map(\.1)).count != byName.count { failures.append("event kinds: two names share an id") }
        var c = WallpaperConfig()
        c.scene = .eclipse
        for (k, t, hidden) in [(EventSchedule.supernova, 354.0, false), (EventSchedule.supernova, 240, true),
                               (EventSchedule.comet, 356, false), (EventSchedule.comet, 200, true)] {
            if (EventSchedule.hiddenReason(k, config: c, aspects: [2.4], at: t) != nil) != hidden {
                failures.append("eclipse, event \(k.id) at \(t): Show Me has it \(hidden ? "showing" : "hidden")")
            }
        }
        let list = EventSchedule(seed: 1).list(minutes: 60, config: WallpaperConfig())
        if list.count != 23 || !list.contains(where: { $0.name == "supernova" && !$0.starts.isEmpty }) {
            failures.append("event list: \(list.map(\.name))")
        }
        return failures
    }

    /// Live Earth's feeds through the core: an aurora forecast with one bright point, fetched
    /// through the feed store's fetch, read back with ImageIO and saved once accepted, and the
    /// cloud history's choice of source.
    private static func liveEarthFeeds() -> [String] {
        var failures: [String] = []
        var coords: [[Double]] = []
        for lon in 0..<360 { for lat in -90...90 { coords.append([Double(lon), Double(lat), lon == 10 && lat == 65 ? 50 : 0]) } }
        let json = try! JSONSerialization.data(withJSONObject: ["coordinates": coords])
        let feedDir = FileManager.default.temporaryDirectory.appendingPathComponent("deepfield-check-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: feedDir) }
        if let feeds = FeedStore(directory: feedDir, bundled: nil, fetch: { _, _, _ in .body(json) }) {
            feeds.setOptions(network: false, cache: true)
            if let image = feeds.fetch(.aurora) {
                if let g = grayPixels(image.data), g.count == 360 * 181 {
                    // 50 * 2.55 + 0.5 is a hair under 128 in floating point, and truncates
                    if g[(90 - 65) * 360 + 10] != 127 || g.filter({ $0 > 0 }).count != 1 { failures.append("aurora grid: wrong values") }
                } else {
                    failures.append("aurora grid: not read")
                }
                let saved = feeds.accept(.aurora, image.id)
                if saved.map({ FileManager.default.contents(atPath: $0) }) != image.data { failures.append("aurora: not saved when accepted") }
            } else {
                failures.append("aurora: not fetched")
            }
            if feeds.fetch(.clouds) != nil { failures.append("clouds: JSON handed out as the cloud map") }
        } else {
            failures.append("feed store: not opened")
        }
        let now = Date(timeIntervalSince1970: 1_800_000_000)
        let california = HistoricalClouds.point(latitude: 37, longitude: -120)
        let europe = HistoricalClouds.point(latitude: 50, longitude: 10)
        // the store's source shows in what it fetches first (GIBS's colormap, or GridSat's frame),
        // answered as too long so nothing is tried again or saved; too recent fetches nothing
        let cases: [(Double, SIMD3<Double>, String?)] = [
            (3600, california, nil), (5 * 86400, california, "gibs.earthdata"), (5 * 86400, europe, nil),
            (30 * 86400, europe, "/gridsat/"),
        ]
        for (age, home, want) in cases {
            let dir = FileManager.default.temporaryDirectory.appendingPathComponent("deepfield-check-\(UUID().uuidString)")
            defer { try? FileManager.default.removeItem(at: dir) }
            var asked: [String] = []
            guard let store = CloudStore(directory: dir, fetch: { url, _, _ in asked.append(url); return .tooLarge }) else {
                failures.append("cloud history store: not opened")
                continue
            }
            store.wait = true
            let moment = store.request(now - age, home: home, distance: 4.2, now: now)
            let ok = moment == nil && (want.map { w in asked.count == 1 && asked[0].contains(w) } ?? asked.isEmpty)
            if !ok { failures.append("cloud history \(age) s ago: fetched \(asked), not \(want ?? "nothing")") }
        }
        return failures
    }

    /// An image file's pixels as 8-bit gray, as the app reads a feed's map.
    private static func grayPixels(_ data: Data) -> [UInt8]? {
        guard let src = CGImageSourceCreateWithData(data as CFData, nil),
              let image = CGImageSourceCreateImageAtIndex(src, 0, nil) else { return nil }
        var px = [UInt8](repeating: 0, count: image.width * image.height)
        let drawn = px.withUnsafeMutableBytes { buf -> Bool in
            guard let ctx = CGContext(data: buf.baseAddress, width: image.width, height: image.height, bitsPerComponent: 8,
                                      bytesPerRow: image.width, space: CGColorSpaceCreateDeviceGray(),
                                      bitmapInfo: CGImageAlphaInfo.none.rawValue) else { return false }
            ctx.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
            return true
        }
        return drawn ? px : nil
    }

    /// Every scene's color presets: a fresh config wears the first, and each one applied reads
    /// back as the one worn, on a config that wears none of them, also after a save and load.
    private static func colorPresets(_ base: WallpaperConfig) -> [String] {
        var failures: [String] = []
        for scene in SceneKind.allCases {
            let fresh = ColorPreset.all(for: scene)
            if let first = fresh.first, !first.matches { failures.append("\(scene.rawValue): defaults don't wear \(first.name)") }
            for preset in fresh {
                var c = base
                c.scene = scene
                guard ColorPreset.apply(preset.name, for: scene, to: &c) else {
                    failures.append("\(scene.rawValue) \(preset.name): couldn't apply"); continue
                }
                let worn = ColorPreset.all(for: scene, in: c).filter(\.matches).map(\.name)
                if !worn.contains(preset.name) { failures.append("\(scene.rawValue) \(preset.name): applied but reads as \(worn)") }
                // and still after a save and a relaunch, whose load migrates old saved colors
                if let saved = try? JSONEncoder().encode(c), let loaded = WallpaperConfig.decode(saved),
                   !ColorPreset.all(for: scene, in: loaded).contains(where: { $0.name == preset.name && $0.matches }) {
                    failures.append("\(scene.rawValue) \(preset.name): changes when saved and loaded")
                }
            }
        }
        return failures
    }

    private static func compare(_ name: String, _ config: WallpaperConfig) -> [String] {
        guard let mine = try? JSONEncoder().encode(config) else { return ["\(name): encode"] }
        guard let theirs = Core.normalized(mine) else { return ["\(name): the core couldn't read it"] }
        var failures: [String] = []
        if (try? JSONDecoder().decode(WallpaperConfig.self, from: theirs)) != config { failures.append("\(name): changed by the core") }
        guard let a = (try? JSONSerialization.jsonObject(with: mine)) as? [String: Any],
              let b = (try? JSONSerialization.jsonObject(with: theirs)) as? [String: Any] else {
            return failures + ["\(name): not JSON objects"]
        }
        diff(a, b, path: name, into: &failures)
        return failures
    }

    /// Names every key that one side has and the other lacks, and every value that differs.
    private static func diff(_ a: Any, _ b: Any, path: String, into failures: inout [String]) {
        switch (a, b) {
        case let (a as [String: Any], b as [String: Any]):
            for k in Set(a.keys).subtracting(b.keys).sorted() { failures.append("\(path).\(k): only the Mac has it") }
            for k in Set(b.keys).subtracting(a.keys).sorted() { failures.append("\(path).\(k): only the core has it") }
            for k in Set(a.keys).intersection(b.keys).sorted() { diff(a[k]!, b[k]!, path: "\(path).\(k)", into: &failures) }
        case let (a as [Any], b as [Any]):
            guard a.count == b.count else { return failures.append("\(path): \(a.count) items vs \(b.count)") }
            for (i, (x, y)) in zip(a, b).enumerated() { diff(x, y, path: "\(path)[\(i)]", into: &failures) }
        case let (a as NSNumber, b as NSNumber):
            // Float32 values print with different digits in each encoder
            if abs(a.doubleValue - b.doubleValue) > 1e-6 * max(1, abs(a.doubleValue)) {
                failures.append("\(path): \(a) vs \(b)")
            }
        default:
            if "\(a)" != "\(b)" { failures.append("\(path): \(a) vs \(b)") }
        }
    }

    /// The Focus filter and Shortcuts scene names (FocusFilter.swift) stay literals, since the
    /// App Intents metadata scripts/build-app.sh extracts takes only constants, so this keeps them
    /// matching the catalog's titles and the listed scenes.
    private static func focusSceneTitles() -> [String] {
        var failures: [String] = []
        let choices = SceneChoice.allCases.map(\.rawValue), listed = SceneKind.listed.map(\.rawValue)
        if Set(choices) != Set(listed) || choices.count != listed.count {
            failures.append("Focus filter scenes: \(choices) but the listed scenes are \(listed)")
        }
        for choice in SceneChoice.allCases {
            let shown = SceneChoice.caseDisplayRepresentations[choice].map { String(localized: $0.title) }
            if shown != choice.kind.title {
                failures.append("Focus filter: \(choice.rawValue) is titled \(shown ?? "nothing"), the catalog says \(choice.kind.title)")
            }
        }
        return failures
    }

    /// The settings' words (crates/core/src/catalog.rs): the catalog decodes, and every case of every
    /// option enum the Mac shows, every scene, transition and tweak has its entry.
    private static func catalog() -> [String] {
        var failures: [String] = []
        let cat = UICatalog.shared
        func titles<E: CaseIterable & CatalogTitled>(_: E.Type) {
            for e in E.allCases where cat.options[E.catalogKey]?[e.rawValue]?.isEmpty ?? true {
                failures.append("catalog: no title for \(E.catalogKey).\(e.rawValue)")
            }
        }
        titles(SceneKind.self); titles(StarType.self); titles(Frequency.self); titles(GalaxyType.self)
        titles(NebulaType.self); titles(RingStyle.self); titles(DitherPattern.self); titles(ProtoDiskLook.self)
        titles(EclipseMotion.self); titles(EclipseWorld.self); titles(EclipseSkyBody.self)
        titles(BlackHoleMergerModel.self); titles(TDEDiskColors.self); titles(PulsarBeams.self)
        titles(PulsarFieldStyle.self); titles(WallpaperSchedule.Mode.self); titles(TransitionStyle.self)
        for s in SceneKind.allCases where cat.scenes[s.rawValue]?.blurb.isEmpty ?? true {
            failures.append("catalog: no blurb for \(s.rawValue)")
        }
        if cat.transitions.map(\.id) != TransitionStyle.allCases.map(\.rawValue) {
            failures.append("catalog: transitions \(cat.transitions.map(\.id))")
        }
        if Set(cat.tweaks.map(\.id)) != Set(Tweak.all.map(\.id)) || cat.tweaks.isEmpty {
            failures.append("catalog: tweaks \(cat.tweaks.map(\.id))")
        }
        return failures
    }
}
