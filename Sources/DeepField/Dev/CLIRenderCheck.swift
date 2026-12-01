import Foundation

/// TEMPORARY (core-cli-service): compares `deepfield render`'s old Swift argument handling (copied
/// below as it was) with the core's plan, on a seeded corpus of argument lists. Nothing renders and
/// the running app is never asked: both start from the same given settings.
enum CLIRenderCheck {
    static func run(dir: String, count: Int) -> Bool {
        let presets = PresetStore.shared
        presets.persists = false
        var galaxy = WallpaperConfig()
        galaxy.scene = .galaxy
        galaxy.bloom = 0.71
        presets.replace([UserPreset(name: "Mine", config: galaxy), UserPreset(name: "Straße", config: WallpaperConfig(), includesPlace: true)])
        let file = (dir as NSString).appendingPathComponent("scratch.deepfield")
        var p = UserPreset(name: "Scratch File", config: galaxy)
        p.config.levels = 7
        try? PresetStore.fileData(for: p)?.write(to: URL(fileURLWithPath: file))
        let cfgFile = (dir as NSString).appendingPathComponent("cfg.json")
        try? Data(#"{"levels": 4}"#.utf8).write(to: URL(fileURLWithPath: cfgFile))
        try? FileManager.default.createDirectory(atPath: (dir as NSString).appendingPathComponent("adir"), withIntermediateDirectories: true)
        var comet = WallpaperConfig()
        comet.scene = .comet
        comet.fps = 30
        var earth = WallpaperConfig()
        earth.scene = .liveEarth
        let bases = [WallpaperConfig(), comet, earth]
        let display = (2560, 1440)

        let modes = ["", "", "", "image", "still", "video", "timelapse", "gif", "frames"]
        let outs = ["a.png", "A.PNG", "x.heic", "b.mov", "c.mp4", "d.gif", "e.m4v", "f.txt", "frames/", "adir", "adir/", "~/x.png",
                    "/abs//y.png", "rel//z.jpg", "noext", ".png", "a.", "a.tiff", "a.bmp", "b.JPEG", "dir.d/x", "~", "~nobody/x.png",
                    dir + "/abs.png", dir + "/adir", "../up.tif", "./here.gif", "a b.png", "x.png/"]
        let opts: [[String]] = [
            ["--scene", "comet"], ["--scene", "nosuch"], ["--scene", "star close-up"], ["--scene", "liveEarth"], ["--scene", "blackhole"],
            ["--preset", "Synthwave"], ["--preset", "mine"], ["--preset", "STRASSE"], ["--preset", "scratch.deepfield"], ["--preset", "nosuch"],
            ["--preset", file], ["--defaults"], ["--config", #"{"levels":9}"#], ["--config", "{bad"], ["--config", #"{"bloomz":1}"#],
            ["--config", #"{"scene":"comet"}"#], ["--smooth"], ["--no-events"], ["--open"], ["--quiet"],
            ["--demo", "supernova:300"], ["--demo", "comet:1,supernova:2"], ["--demo", "x"], ["--demo", "1:5"], ["--demo", "SUPERNOVA:3"],
            ["--demo", "supernova:0x10"], ["--demo", "supernova:1e999"], ["--demo=cometOutburst:20"], ["--demo", "supernova:"],
            ["--size", "64x32"], ["--size", "10"], ["--size", "10xpx20"], ["--size", "0x5"], ["--size", "20000x20000"], ["--size", "8X8"],
            ["--size", "+8x8"], ["--size", "9223372036854775807x2"], ["--scale", "0.5"], ["--scale", "0"], ["--scale", "x"], ["--scale", "3"],
            ["--time", "5"], ["--time", "x"], ["--duration", "2"], ["--duration", "0"], ["--duration", "-1"], ["--fps", "12"],
            ["--fps", "0"], ["--fps", "300"], ["--fps", "1.5"], ["--speed", "3"], ["--speed", "0"], ["--speed", "-2"], ["--loop"],
            ["--loop=2"], ["--loop=x"], ["--loop=9"], ["--loop=-1"], ["--codec", "h264"], ["--bitrate", "5"], ["--bitrate", "x"],
            ["bloom=0.3"], ["bloom=99"], ["bloomz=1"], ["scene=comet"], ["tilt=5"], ["--nope"], ["--fps"], ["--", "--x.png"],
        ]
        var seed: UInt64 = 0x2545F4914F6CDD1D
        func next(_ n: Int) -> Int {
            seed = seed &* 6364136223846793005 &+ 1442695040888963407
            return Int((seed >> 33) % UInt64(n))
        }
        var compared = 0, same = 0, failures = 0, intended = 0
        var shown = 0
        for i in 0..<count {
            autoreleasepool {
                var argv: [String] = []
                let mode = modes[next(modes.count)]
                if !mode.isEmpty { argv.append(mode) }
                if next(20) > 0 { argv.append(outs[next(outs.count)]) }
                for _ in 0..<next(5) {
                    let o = opts[next(opts.count)]
                    if o[0].hasPrefix("--") || next(2) == 0 { argv += o } else { argv.insert(contentsOf: o, at: argv.isEmpty ? 0 : argv.count) }
                }
                let base = bases[i % bases.count]
                let old = OldRender.describe(argv, cwd: dir, base: base, display: display)
                let (notes, plan) = RenderCommand.plan(argv, cwd: dir, display: [display.0, display.1], base: { base })
                let new = describe(notes: notes, plan: plan, displayed: display)
                compared += 1
                if old == new { same += 1 } else if argv.contains("supernova:1e999") || argv.contains("~nobody/x.png") {
                    // intended: an infinite --demo start is refused, and ~user isn't expanded
                    intended += 1
                } else {
                    failures += 1
                    if shown < 12 {
                        shown += 1
                        let o = Array(old), n = Array(new)
                        var k = 0
                        while k < min(o.count, n.count) && o[k] == n[k] { k += 1 }
                        let from = max(0, k - 60)
                        print("MISMATCH \(argv)\n  old: \(String(o[from..<min(o.count, k + 80)]))\n  new: \(String(n[from..<min(n.count, k + 80)]))")
                    }
                }
            }
        }
        print("render plans: \(compared) compared, \(same) the same, \(intended) intended differences, \(failures) other differences")
        presets.replace([])
        return failures == 0
    }

    static func describe(notes: [String], plan: Result<RenderCommand.Plan, CLIError>, displayed: (Int, Int)) -> String {
        var s = "notes=\(notes) "
        switch plan {
        case .failure(let e): s += "error=\(e.message)"
        case .success(let p):
            s += "out=\(p.out) ext=\(p.ext) output=\(p.output) size=\(p.width)x\(p.height) time=\(p.time) events=\(p.events) "
            s += "smooth=\(p.smooth) quiet=\(p.quiet) open=\(p.open) demo=\(p.demo.sorted { $0.key < $1.key }.map { "\($0.key):\($0.value)" }) "
            if let m = p.motion { s += "motion=\(m.fps)/\(m.duration)/\(m.speed)/\(max(0, m.blend)) bitrate=\(p.bitrate.map { "\($0)" } ?? "-") " }
            s += "config=\(OldRender.text(p.config))"
        }
        return s
    }
}

/// `deepfield render`'s argument handling as it was in Swift, up to rendering.
private enum OldRender {
    static let stillTypes: Set<String> = ["png", "jpg", "jpeg", "heic", "tif", "tiff"]

    static func text(_ c: WallpaperConfig) -> String {
        let enc = JSONEncoder()
        enc.outputFormatting = .sortedKeys
        return (try? enc.encode(c)).map { String(decoding: $0, as: UTF8.self) } ?? "?"
    }

    static func describe(_ argv: [String], cwd: String, base: WallpaperConfig, display: (Int, Int)) -> String {
        var notes: [String] = []
        do {
            let a = try RenderCommand.arguments(argv)
            var positional = a.positional
            var mode = "auto"
            if let first = positional.first, ["image", "still", "video", "timelapse", "gif", "frames"].contains(first) {
                mode = first
                positional.removeFirst()
            }
            guard let outArg = positional.first else { throw CLIError("usage: deepfield render [image|video|timelapse] OUT [options]") }
            let out = resolve(outArg, cwd: cwd)
            let assignments = Array(positional.dropFirst())
            var isDir: ObjCBool = false
            let folder = outArg.hasSuffix("/") || (FileManager.default.fileExists(atPath: out, isDirectory: &isDir) && isDir.boolValue)
            let ext = (out as NSString).pathExtension.lowercased()
            let still = !folder && (stillTypes.contains(ext) || (ext == "gif" && (mode == "image" || mode == "still")))
            if (mode == "video" || mode == "timelapse" || mode == "frames") && still {
                throw CLIError("\(outArg) is a still image format; use .mp4, .mov, .gif or a folder/ for \(mode)")
            }
            if (mode == "image" || mode == "still") && !still {
                throw CLIError("\(outArg) isn't an image format (png, jpg, heic, tiff)")
            }
            if !folder && !still && !["mp4", "mov", "m4v", "gif"].contains(ext) {
                throw CLIError("can't tell the format from \u{201C}\(outArg)\u{201D}: use .png .jpg .heic .tiff .mp4 .mov .gif or a folder/")
            }
            var (config, demo) = try buildConfig(a, assignments: assignments, cwd: cwd, base: base, notes: &notes)
            let size = try outputSize(a, display: display)
            let time = try a.double("--time") ?? StillCore.representativeTime(config)
            var s = "notes=\(notes) out=\(out) ext=\(ext) output=\(folder ? "frames" : still ? "still" : "video") size=\(size.0)x\(size.1) "
            s += "time=\(time) events=\(!a.has("--no-events")) smooth=\(a.has("--smooth")) quiet=\(a.has("--quiet")) open=\(a.has("--open")) "
            s += "demo=\(demo.sorted { $0.key < $1.key }.map { "\($0.key):\($0.value)" }) "
            if !still {
                let fps = try a.int("--fps") ?? min(config.fps, 240)
                let duration = try a.double("--duration") ?? 10
                let speed = try a.double("--speed") ?? (mode == "timelapse" ? 60 : 1)
                guard fps > 0, fps <= 240, duration > 0, speed != 0 else { throw CLIError("--fps, --duration and --speed must be positive") }
                var blend = 0.0
                if a.has("--loop") { blend = 1 }
                if let s = try a.double("--loop") { blend = s }
                blend = min(blend, duration / 2)
                config.fps = fps
                var bitrate = "-"
                if !folder && ext != "gif" { bitrate = try a.double("--bitrate").map { "\($0 * 1_000_000)" } ?? "-" }
                s += "motion=\(fps)/\(duration)/\(speed)/\(max(0, blend)) bitrate=\(bitrate) "
            }
            demo = [:]
            return s + "config=\(text(config))"
        } catch let e as CLIError {
            return "notes=\(notes) error=\(e.message)"
        } catch {
            return "notes=\(notes) error?"
        }
    }

    static func buildConfig(_ a: ParsedArgs, assignments: [String], cwd: String, base: WallpaperConfig,
                            notes: inout [String]) throws -> (WallpaperConfig, [UInt64: Double]) {
        var c = a.has("--defaults") ? WallpaperConfig() : base
        if let s = a.value("--scene") { c.scene = try SceneKind.named(s, listedOnly: false, current: c.scene) }
        if let p = a.value("--preset") { c = try PresetLookup.apply(p, to: c, cwd: cwd, saved: PresetStore.shared.presets) }
        if let json = a.value("--config") {
            guard let patch = try? JSONSerialization.jsonObject(with: Data(json.utf8)) as? [String: Any] else {
                throw CLIError("--config takes a JSON object")
            }
            c = try ConfigKeys.apply(values: patch, to: c, listedScenesOnly: false).config
        }
        let (patched, warnings) = try ConfigKeys.apply(assignments, to: c, listedScenesOnly: false)
        notes += warnings.map { "note: \($0)" }
        c = patched
        if a.has("--smooth") {
            c.pixelSize = 1
            c.levels = 256
            c.dither = .bayer8
        }
        return (c, try demoEvents(a, scene: c.scene))
    }

    static func demoEvents(_ a: ParsedArgs, scene: SceneKind) throws -> [UInt64: Double] {
        var starts: [UInt64: Double] = [:]
        for demo in a.values("--demo") {
            for pair in demo.split(separator: ",") {
                let parts = pair.split(separator: ":").map(String.init)
                guard parts.count == 2, let start = Double(parts[1]),
                      let e = EventSchedule.named.first(where: { $0.name.caseInsensitiveCompare(parts[0]) == .orderedSame || String($0.kind.id) == parts[0] })
                else { throw CLIError("--demo takes NAME:SECONDS, like supernova:300") }
                if let reason = EventSchedule.realSkyReason(e, in: scene) { throw CLIError(reason) }
                starts[e.kind.id] = start
            }
        }
        return starts
    }

    static func outputSize(_ a: ParsedArgs, display: (Int, Int)) throws -> (Int, Int) {
        var w = 0, h = 0
        if let s = a.value("--size") {
            let parts = s.lowercased().split(separator: "x").compactMap { Int($0) }
            guard parts.count == 2, parts[0] > 0, parts[1] > 0 else { throw CLIError("--size takes WIDTHxHEIGHT, like 3840x2160") }
            (w, h) = (parts[0], parts[1])
        } else {
            (w, h) = display
        }
        if let k = try a.double("--scale") {
            guard k > 0 else { throw CLIError("--scale must be positive") }
            // the old code trapped past Int's range
            guard Double(w) * k < 1e15, Double(h) * k < 1e15 else { throw CLIError("that's too big to render") }
            w = max(1, Int((Double(w) * k).rounded()))
            h = max(1, Int((Double(h) * k).rounded()))
        }
        // the old code trapped on overflow here; the check compares as Double so it doesn't
        guard Double(w) * Double(h) <= 16384 * 16384 else { throw CLIError("that's too big to render") }
        return (w, h)
    }

    static func resolve(_ path: String, cwd: String) -> String {
        let p = (path as NSString).expandingTildeInPath
        return p.hasPrefix("/") ? p : (cwd as NSString).appendingPathComponent(p)
    }
}
