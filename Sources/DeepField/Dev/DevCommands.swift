import DeepFieldKit
import Foundation

/// Dev command line. Each command renders offscreen or prints, then exits; without one the app
/// starts normally.
///
///     --snapshot out.png [--size 3440x1440] [--time 10] [--no-events] [--transition-from scene:0.5:pan]
///         [--uniforms out.json]   (also the buffers the frame bound, for scripts/parity/compare.py)
///     --benchmark [--size 3440x1440] [--time 300] [--frames 120] [--warmup 10] [--no-events]
///         [--bench-out out.json]   (every timed frame, for scripts/bench/ab.py)
///     --list-events [minutes]
///     --mobile-export outdir [--device 17-pro-max|WIDTHxHEIGHT] [--live] [--smooth]
///         [--phone-pixel N] [--zoom 1.0] [--shift 0.0] [--speed 2]
///     --check-live still.heic movie.mov     (pairing metadata, and whether it loads as a Live Photo)
///     --fetch-live-earth                    (fetch Live Earth's cloud map and aurora forecast into the cache)
///     --prefetch-history SECONDS --config ... (fetch real past clouds for a frozen moment and the span after it)
///
/// Live Earth renders never fetch, and read the bundled cloud and aurora maps so they come out the
/// same every time; `--live-earth-cache` reads the last fetched ones instead. `--earth-timelapse N` runs its
/// clock N times as fast from its frozen time (or now), for loops that show the day go by.
///
/// Shared options: `--scene <SceneKind>`, `--preset <palette name>`, `--config '<json>'` (overrides
/// any settings), `--defaults` (start from the default settings instead of the saved ones),
/// `--demo id:start,...` (forces event kind `id` to start at `start` seconds).
enum DevCommands {
    /// Every `--option` the executable reads when it starts the app or runs a dev command. The
    /// `deepfield` commands' own options (`render --fps` and the like) never get here, since
    /// `CLI.runIfRequested` has already run them.
    static let knownFlags: Set<String> = [
        "--snapshot", "--size", "--time", "--no-events", "--transition-from", "--uniforms",
        "--benchmark", "--frames", "--warmup", "--bench-out", "--list-events", "--live-earth-cache", "--earth-timelapse",
        "--mobile-export", "--device", "--live", "--smooth", "--phone-pixel", "--zoom", "--shift", "--speed",
        "--check-live", "--check-core", "--check-customization", "--check-schedule", "--check-picker",
        "--fetch-live-earth", "--prefetch-history", "--preset-roundtrip", "--preset-check",
        "--lockscreen-still-test", "--keep", "--capture-ui", "--capture-welcome",
        "--scene", "--preset", "--config", "--defaults", "--demo", "--customize", "--welcome",
    ]

    static let usage = """
    Dev flags (each renders or prints, then exits, except --customize and --welcome, which start the app):
      --snapshot OUT.png [--size WxH] [--time S] [--no-events] [--transition-from SCENE:PROGRESS[:STYLE]] [--uniforms OUT.json]
      --benchmark [--size WxH] [--time S] [--frames N] [--warmup N] [--no-events] [--bench-out OUT.json]
      --list-events [MINUTES]
      --mobile-export DIR [--device NAME|WxH] [--live] [--smooth] [--phone-pixel N] [--zoom Z] [--shift X] [--speed N]
      --check-live STILL.heic MOVIE.mov
      --check-core  --check-customization  --check-schedule  --check-picker OUT  --lockscreen-still-test [--keep PATH]
      --preset-roundtrip PATH  --preset-check PATH
      --fetch-live-earth  --prefetch-history SECONDS  --earth-timelapse N  --live-earth-cache
      --capture-ui OUT.png  --capture-welcome OUT.png  --customize  --welcome
    Shared: --scene KIND  --preset NAME  --config JSON  --defaults  --demo ID:START,...

    """

    /// Handles `--help` and `-h`, and stops on an `--option` nothing reads. Without this a typo
    /// started the whole menu bar app. Single-dash arguments are left alone: AppKit turns them into
    /// defaults overrides (`-AppleLanguages`, `-NSDocumentRevisionsDebugMode`, `-captureTab`), and
    /// Finder may add `-psn_...`.
    static func rejectUnknownFlags() {
        let args = Array(CommandLine.arguments.dropFirst())
        if args.contains("--help") || args.contains("-h") {
            _ = CLI.run(["--help"])   // the commands' overview, written by run itself
            FileHandle.standardOutput.write(Data(("\n" + usage).utf8))
            exit(0)
        }
        // Arguments reads `--flag value` only, so `--flag=value` would be ignored without a word
        if let eq = args.first(where: { $0.hasPrefix("--") && $0.contains("=") && knownFlags.contains(String($0.split(separator: "=", maxSplits: 1)[0])) }) {
            FileHandle.standardError.write(Data("DeepField: write \(eq.replacingOccurrences(of: "=", with: " ")) with a space, not an equals sign\n".utf8))
            exit(2)
        }
        let unknown = args.filter { $0.hasPrefix("--") && !knownFlags.contains(String($0.split(separator: "=", maxSplits: 1)[0])) }
        guard !unknown.isEmpty else { return }
        let list = unknown.map { "\u{201C}\($0)\u{201D}" }.joined(separator: ", ")
        FileHandle.standardError.write(Data("DeepField: unknown option \(list)\n\n\(usage)".utf8))
        exit(2)
    }

    static func runIfRequested() {
        let args = Arguments(CommandLine.arguments)
        // --demo also works on a normal launch, so it's applied before looking for a command
        if let demo = args.value("--demo") {
            for pair in demo.split(separator: ",") {
                let parts = pair.split(separator: ":")
                if parts.count == 2, let id = UInt64(parts[0]), let start = Double(parts[1]) {
                    ConfigStore.shared.demoEvents[id] = start
                }
            }
        }
        if let path = args.value("--preset-roundtrip") {
            // dev: write the given config as a .deepfield file, read it back, and check it matches
            let preset = UserPreset(name: "Round Trip", config: args.config())
            guard let data = PresetStore.fileData(for: preset) else { exit(1) }
            try? data.write(to: URL(fileURLWithPath: path))
            let dict = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] ?? [:]
            let back = PresetStore.preset(from: dict)
            // the file leaves out Live Earth's place
            let ok = back?.config == preset.config.withPlace(of: WallpaperConfig())
            print(ok ? "round trip OK" : "round trip MISMATCH")
            exit(ok ? 0 : 1)
        }
        if let path = args.value("--preset-check") {
            // dev: load a .deepfield file the way Import does and print what it holds
            guard let data = try? Data(contentsOf: URL(fileURLWithPath: path)),
                  let dict = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
                  let p = PresetStore.preset(from: dict) else { print("not a preset"); exit(1) }
            print("\(p.name): scene \(p.config.scene.rawValue), bloom \(p.config.bloom), levels \(p.config.levels)")
            exit(0)
        }
        if args.has("--check-schedule") {
            exit(ScheduleCheck.run() ? 0 : 1)
        }
        if args.has("--check-customization") {
            exit(CustomizationCheck.run() ? 0 : 1)
        }
        if args.has("--check-core") {
            exit(CoreCheck.run() ? 0 : 1)
        }
        if args.has("--fetch-live-earth") {
            exit(LiveEarthFeeds.shared.fetchNow() ? 0 : 1)
        }
        if let n = args.value("--earth-timelapse").flatMap(Double.init) { LiveEarthClock.timeLapse = n }
        if let span = args.value("--prefetch-history").flatMap(Double.init) {
            HistoricalClouds.shared.blocking = true
            // fetch a span's real clouds (from the config's frozen moment) before rendering it in parallel
            let c = args.config()
            let start = LiveEarthClock.date(c)
            let home = HistoricalClouds.point(latitude: c.homeLatitude, longitude: c.homeLongitude)
            guard HistoricalClouds.shared.prefetch(from: start, seconds: span, home: home, distance: c.earthDistance) else {
                print("no past clouds for that moment"); exit(1)
            }
            exit(0)
        }
        guard args.has("--list-events") || args.has("--snapshot") || args.has("--benchmark")
                || args.has("--mobile-export") || args.has("--check-live") else { return }

        LiveEarthFeeds.shared.allowNetwork = false
        LiveEarthFeeds.shared.useCache = args.has("--live-earth-cache")
        // renders of past moments wait for that day's clouds (they don't change, so it stays deterministic)
        HistoricalClouds.shared.blocking = true
        let config = args.config()
        let eventsEnabled = !args.has("--no-events")
        if args.has("--list-events") {
            let minutes = args.value("--list-events").flatMap(Double.init) ?? 60
            for e in EventSchedule(seed: 1).list(minutes: minutes, config: config) {
                print(e.id, e.name, e.starts)   // the id is what --demo takes
            }
            exit(0)
        }
        if let i = args.args.firstIndex(of: "--check-live"), i + 2 < args.args.count {
            MobileExportCommand.check(URL(fileURLWithPath: args.args[i + 1]), URL(fileURLWithPath: args.args[i + 2]))
            exit(0)
        }
        if let out = args.value("--mobile-export") {
            MobileExportCommand.run(out: out, config: config, args: args)
            exit(0)
        }
        let size = args.size()
        if let path = args.value("--snapshot") {
            let time = args.value("--time").flatMap(Double.init) ?? 10
            // --transition-from <scene>:<progress>[:<style>] renders a schedule transition from that scene
            var transition: FrameCapture.Transition?
            if let spec = args.value("--transition-from") {
                let parts = spec.split(separator: ":").map(String.init)
                guard parts.count >= 2, let kind = SceneKind(rawValue: parts[0]), let progress = Double(parts[1]),
                      let style = parts.count > 2 ? TransitionStyle(rawValue: parts[2]) : .dissolve else {
                    FileHandle.standardError.write("--transition-from expects <scene>:<progress>[:<style>]\n".data(using: .utf8)!)
                    exit(1)
                }
                var from = config
                from.scene = kind
                transition = (from, progress, style)
            }
            let uniforms = args.value("--uniforms")
            if uniforms != nil { UniformTap.shared = UniformTap() }
            Snapshot.render(to: path, config: config, size: size, time: time, eventsEnabled: eventsEnabled,
                            transition: transition)
            if let uniforms {
                do {
                    try UniformTap.shared?.write(to: uniforms)
                } catch {
                    FileHandle.standardError.write("Could not write \(uniforms): \(error)\n".data(using: .utf8)!)
                    exit(1)
                }
            }
            exit(0)
        }
        if args.has("--benchmark") {
            let scenes = args.has("--scene") ? [config.scene] : SceneKind.listed
            Benchmark.run(config: config, scenes: scenes, size: size,
                          startTime: args.value("--time").flatMap(Double.init) ?? 300,
                          frames: max(1, args.value("--frames").flatMap(Int.init) ?? 120),
                          warmUp: max(0, args.value("--warmup").flatMap(Int.init) ?? 10),
                          eventsEnabled: eventsEnabled, samplesPath: args.value("--bench-out"))
            exit(0)
        }
    }
}

struct Arguments {
    let args: [String]
    init(_ args: [String]) { self.args = args }

    func has(_ flag: String) -> Bool { args.contains(flag) }

    func value(_ flag: String) -> String? {
        args.firstIndex(of: flag).flatMap { $0 + 1 < args.count ? args[$0 + 1] : nil }
    }

    /// Output size in screen pixels; defaults to a 3440x1440 ultrawide.
    func size() -> (width: Int, height: Int) {
        let parts = (value("--size") ?? "3440x1440").split(separator: "x").compactMap { Int($0) }
        guard parts.count == 2 else {
            FileHandle.standardError.write("--size expects WIDTHxHEIGHT\n".data(using: .utf8)!)
            exit(1)
        }
        // the same per-side limit as `render` (core's MAX_SIDE), since a bigger texture fails validation
        guard parts.allSatisfy({ $0 > 0 && $0 <= 16384 }) else {
            FileHandle.standardError.write("--size sides must be 1 to 16384 pixels\n".data(using: .utf8)!)
            exit(1)
        }
        return (parts[0], parts[1])
    }

    /// The saved config (or the defaults, with --defaults) with --scene, --preset and --config applied.
    func config() -> WallpaperConfig {
        var config = has("--defaults") ? WallpaperConfig() : ConfigStore.shared.config
        if let s = value("--scene"), let kind = SceneKind(rawValue: s) { config.scene = kind }
        if let p = value("--preset") {
            if let preset = PaletteConfig.presets.first(where: { $0.0 == p }) { config.palette = preset.1 }
            ColorPreset.apply(p, for: config.scene, to: &config)
        }
        if let json = value("--config"), let patch = json.data(using: .utf8),
           let patchDict = try? JSONSerialization.jsonObject(with: patch) as? [String: Any],
           let base = try? JSONEncoder().encode(config),
           var dict = try? JSONSerialization.jsonObject(with: base) as? [String: Any] {
            dict.merge(patchDict) { _, new in new }
            if let merged = try? JSONSerialization.data(withJSONObject: dict),
               let c = WallpaperConfig.decodeLive(merged) { config = c }
        }
        return config
    }
}
