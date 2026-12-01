import Foundation

/// TEMPORARY (core-cli): writes what the command line's parser and service verbs give for a fixed
/// corpus, so the output can be compared before and after they moved into the core. Service verbs
/// run in this process with inApp false; neither the config nor the presets are saved, and the
/// running app is never asked.
enum CLITranscript {
    static func run(out: String, dir: String) -> Bool {
        var text = ""
        autoreleasepool { text += parser() }
        autoreleasepool { text += service(dir: dir) }
        do {
            try text.write(toFile: out, atomically: true, encoding: .utf8)
        } catch {
            print("can't write \(out)")
            return false
        }
        print("wrote \(out)")
        return true
    }

    // MARK: parser

    static func parser() -> String {
        let pool = ["out.mp4", "--fps", "12", "--fps=", "--fps=7", "--loop", "--loop=2", "--loop=x", "--demo=a:1", "--demo",
                    "b:2", "bloom=1", "--defaults", "--", "-", "-x", "--nope", "--fps=1=2", "x", "--scene", "--scene=",
                    "=", "--=", "--json", "--Fps", "1e3", "0x10", "+5", " 7", "7 ", "nan", "inf", "-3", "-0",
                    "9223372036854775808", "9223372036854775807", "1.5", ".5", "5.", "1_0", "--time", "--time=0x1p3",
                    "\u{201C}", "--loop=", "\u{2014}x", "--scene=a=b"]
        let specs: [(Set<String>, Set<String>)] = [
            (["--fps", "--demo", "--scene", "--time"], ["--loop", "--defaults", "--json"]),
            ([], []), (["--fps", "--time"], []), ([], ["--loop", "--json"]),
        ]
        var seed: UInt64 = 0x9E3779B97F4A7C15
        func next(_ n: Int) -> Int {
            seed = seed &* 6364136223846793005 &+ 1442695040888963407
            return Int((seed >> 33) % UInt64(n))
        }
        var text = "### parser\n"
        var cases = 0
        for (si, spec) in specs.enumerated() {
            for _ in 0..<2500 {
                let args = (0..<next(8)).map { _ in pool[next(pool.count)] }
                cases += 1
                text += "[\(si)] \(args.map { "\u{2039}\($0)\u{203A}" }.joined(separator: " ")) -> "
                do {
                    let a = try ParsedArgs(args, values: spec.0, flags: spec.1)
                    text += "pos=\(a.positional) opt=\(a.options.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" })"
                    text += " all=\(a.allOptions.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" }) flags=\(a.flags.sorted())"
                    for name in spec.0.union(spec.1).sorted() {
                        let d: String, i: String
                        do { d = try a.double(name).map { "\($0)" } ?? "nil" } catch let e as CLIError { d = "E:\(e.message)" }
                        do { i = try a.int(name).map { "\($0)" } ?? "nil" } catch let e as CLIError { i = "E:\(e.message)" }
                        text += " \(name):\(d)/\(i)"
                    }
                    text += " values(--demo)=\(a.values("--demo"))\n"
                } catch let e as CLIError {
                    text += "error: \(e.message)\n"
                } catch {
                    text += "error?\n"
                }
            }
        }
        return text + "### parser cases: \(cases)\n"
    }

    // MARK: service

    static func service(dir: String) -> String {
        let store = ConfigStore.shared
        store.persists = false
        let presets = PresetStore.shared
        presets.persists = false
        var galaxy = WallpaperConfig()
        galaxy.scene = .galaxy
        galaxy.bloom = 0.71
        galaxy.palette.core = RGB(0.2, 0.4, 0.6)
        var comet = WallpaperConfig()
        comet.scene = .comet
        comet.tilt = 12.5
        var earth = WallpaperConfig()
        earth.scene = .liveEarth
        let configs: [(String, WallpaperConfig)] = [("default", WallpaperConfig()), ("galaxy", galaxy), ("comet", comet),
                                                    ("earth", earth)]

        let file = (dir as NSString).appendingPathComponent("scratch.deepfield")
        var p = UserPreset(name: "Scratch File", config: galaxy)
        p.config.levels = 7
        try? PresetStore.fileData(for: p)?.write(to: URL(fileURLWithPath: file))
        try? Data("not json".utf8).write(to: URL(fileURLWithPath: (dir as NSString).appendingPathComponent("bad.deepfield")))
        let saved = [UserPreset(name: "Mine", config: galaxy), UserPreset(name: "Straße", config: comet, includesPlace: true),
                     UserPreset(name: " Spaced ", config: WallpaperConfig())]

        let commands: [[String]] = [
            ["status"], ["status", "--json"], ["status", "--nope"], ["status", "extra"],
            ["get"], ["get", "--raw"], ["get", "bloom"], ["get", "palette.core"], ["get", "palette"],
            ["get", "bloom", "pixelSize", "palette.core", "dither"], ["get", "--json", "bloom"],
            ["get", "--json", "bloom", "palette.core", "dither"], ["get", "--json", "palette"], ["get", "bloomz"],
            ["get", "palete.core"], ["get", "palette.nosuch"], ["get", "sceneImage"], ["get", "tilt"], ["get", "xyzzyq"],
            ["get", "BLOOM"], ["get", "scene"], ["get", "homeLatitude"], ["get", "--json"], ["get", "--raw", "bloom"],
            ["get", "--fade", "1"], ["get", "--", "--json"],
            ["keys"], ["keys", "--all"], ["keys", "--names"], ["keys", "--all", "--names"], ["keys", "--json"],
            ["keys", "--all", "--json"], ["keys", "--scene", "comet"], ["keys", "--scene", "star close-up", "--json"],
            ["keys", "--scene", "nosuch"], ["keys", "--scene", "liveEarth"], ["keys", "--scene", "RINGED-PLANET", "--names"],
            ["keys", "--scene", "nosuch", "--all", "--names"], ["keys", "--scene"], ["keys", "extra"],
            ["set", "bloom=0.6"], ["set", "bloom=0.6", "pixelSize=4", "dither=blueNoise", "palette.core=#ffd27a", "darkMatter=off"],
            ["set", "bloom=99"], ["set", "bloom=lots"], ["set", "bloom=nan"], ["set", "pixelSize=4.5"],
            ["set", "dither=plaid"], ["set", "galaxyType=barred"], ["set", "palette.core=#abc"], ["set", "palette.core=red"],
            ["set", "bloomz=1"], ["set", "tilt=20", "scene=comet"], ["set", "scene=nosuch"], ["set", "fps=7"],
            ["set", "bloom"], ["set", "=1"], ["set", "--preset", "Synthwave"], ["set", "--preset", "Synthwave", "bloom=1"],
            ["set", "--preset", "nosuch"], ["set", "--preset", "scratch.deepfield"], ["set", "--preset", "bad.deepfield"],
            ["set", "--preset", "missing.deepfield"], ["set", "--preset", file], ["set", "--preset", "mine"],
            ["set", "--preset", "STRASSE"], ["set", "--preset", "Spaced"], ["set"], ["set", "levels=3", "levels=9"],
            ["set", "bloom=0.3", "--fade", "2"], ["set", "bloom=0.3", "--fade", "x"], ["set", "bloom=0.3", "--fade", "-1"],
            ["set", "bloom=0.3", "--style", "warp"], ["set", "bloom=0.3", "--style", "WARP"], ["set", "bloom=0.3", "--style", "nope"],
            ["set", "bloom=0.3", "--fade=1", "--style=pan"], ["set", "bloom=0.3", "--all"], ["set", "--fade"],
            ["scene"], ["scene", "comet"], ["scene", "star close-up", "bloom=0.9"], ["scene", "nosuch"], ["scene", "ring"],
            ["scene", "galaxy", "galaxyType=barred", "darkMatter=false"], ["scene", "--preset", "Synthwave", "comet"],
            ["scene", "comet", "--fade", "3", "--style", "drift"], ["scene", "comet", "--style", "driftAway"], ["scene", "--json"],
            ["reset", "bloom"], ["reset", "bloom", "palette.core"], ["reset", "nosuch"], ["reset"], ["reset", "--all"],
            ["reset", "--scene", "comet"], ["reset", "--scene", "nosuch"], ["reset", "tilt"], ["reset", "palette"],
            ["reset", "--all", "bloom"], ["reset", "--scene", "ring"], ["reset", "--fade", "1", "--style", "pan"],
            ["scenes"], ["scenes", "--json"], ["scenes", "--names"], ["scenes", "--names", "--json"], ["scenes", "x"],
            ["presets"], ["presets", "--json"], ["presets", "--names"], ["presets", "--scene", "comet"],
            ["presets", "--scene", "nosuch"], ["presets", "--scene", "liveEarth", "--json"], ["presets", "--all"],
            ["events"], ["events", "--all"], ["events", "--names"], ["events", "--json"], ["events", "--all", "--json"],
            ["events", "--x"], ["event"], ["event", "supernova"], ["event", "nosuch"], ["event", "1"],
            ["preset"], ["preset", "nope"], ["preset", "apply", "Synthwave"], ["preset", "apply", "scratch.deepfield", "bloom=0.4"],
            ["preset", "apply", "nosuch"], ["preset", "apply"], ["preset", "apply", "Mine", "--fade", "2"],
            ["preset", "apply", "Mine", "--with-place"], ["preset", "apply", "--preset", "x"],
            ["preset", "save", "New One"], ["preset", "save", "mine"], ["preset", "save", "mine", "--with-place"],
            ["preset", "save", "  "], ["preset", "save"], ["preset", "delete", "Mine"], ["preset", "delete", "nosuch"],
            ["preset", "delete"], ["preset", "rename", "Mine", "Yours"], ["preset", "rename", "Mine", "Straße"],
            ["preset", "rename", "Mine", " "], ["preset", "rename", "Mine"], ["preset", "rename", "nosuch", "x"],
            ["preset", "rename", "Mine", "MINE"],
            ["preset", "export", "out1"], ["preset", "export", "out2.deepfield", "--with-place"], ["preset", "export", "Mine", "out3.json"],
            ["preset", "export", "nosuch", "out4"], ["preset", "export"], ["preset", "export", "--name", "Named", "out5"],
            ["preset", "export", "nodir/out6"], ["preset", "export", "Mine", "x", "out7"],
            ["preset", "import", "scratch.deepfield"], ["preset", "import", "scratch.deepfield", "scratch.deepfield"],
            ["preset", "import", "bad.deepfield"], ["preset", "import", "missing.deepfield"], ["preset", "import"],
            ["frobnicate"],
        ]
        let fm = FileManager.default
        var text = "### service\n"
        for (name, config) in configs {
            for cmd in commands {
                autoreleasepool {
                    store.config = config
                    presets.replace(saved)
                    for f in ["out1", "out2", "out3", "out4", "out5", "out6", "out7"] {
                        for e in ["", ".deepfield", ".json"] { try? fm.removeItem(atPath: (dir as NSString).appendingPathComponent(f + e)) }
                    }
                    let o = CLIService.run(cmd, cwd: dir, inApp: false)
                    let enc = JSONEncoder()
                    enc.outputFormatting = .sortedKeys
                    let after = (try? enc.encode(store.config)).map { String(decoding: $0, as: UTF8.self) } ?? "?"
                    let list = presets.presets.map { "\($0.name)|\($0.includesPlace)|\($0.config.scene.rawValue)|\($0.config.levels)|\($0.config.bloom)" }
                    var files = ""
                    for f in ["out1.deepfield", "out2.deepfield", "out3.json", "out4.deepfield", "out5.deepfield"] {
                        if let d = fm.contents(atPath: (dir as NSString).appendingPathComponent(f)) {
                            files += "\(f): \(String(decoding: d, as: UTF8.self))\n"
                        }
                    }
                    text += "=== [\(name)] \(cmd.joined(separator: " ")) -> \(o.code)\n--- out\n\(o.out)--- err\n\(o.err)--- config\n\(after)\n--- presets \(list)\n\(files)"
                }
            }
        }
        presets.replace([])
        return text + "### service cases: \(configs.count * commands.count)\n"
    }
}
