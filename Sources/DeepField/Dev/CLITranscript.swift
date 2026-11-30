import Foundation

/// TEMPORARY (core-cli-keys): runs `deepfield` service commands on scratch configs, in this
/// process and without saving, and writes what each printed and the config it left, so the
/// output can be compared before and after the key engine moved into the core. It never talks to
/// the running app (CLIService runs here with inApp false) and never saves the config.
enum CLITranscript {
    static func run(out: String, dir: String) -> Bool {
        let store = ConfigStore.shared
        store.persists = false
        var galaxy = WallpaperConfig()
        galaxy.scene = .galaxy
        galaxy.bloom = 0.71
        galaxy.palette.core = RGB(0.2, 0.4, 0.6)
        var comet = WallpaperConfig()
        comet.scene = .comet
        comet.tilt = 12.5
        let configs: [(String, WallpaperConfig)] = [("default", WallpaperConfig()), ("galaxy", galaxy), ("comet", comet)]

        let file = (dir as NSString).appendingPathComponent("scratch.deepfield")
        var p = UserPreset(name: "Scratch File", config: galaxy)
        p.config.levels = 7
        try? PresetStore.fileData(for: p)?.write(to: URL(fileURLWithPath: file))
        try? Data("not json".utf8).write(to: URL(fileURLWithPath: (dir as NSString).appendingPathComponent("bad.deepfield")))

        let commands: [[String]] = [
            ["get"], ["get", "--raw"], ["get", "bloom"], ["get", "palette.core"], ["get", "palette"],
            ["get", "bloom", "pixelSize", "palette.core", "dither"], ["get", "--json", "bloom"],
            ["get", "--json", "bloom", "palette.core", "dither"], ["get", "--json", "palette"], ["get", "bloomz"],
            ["get", "palete.core"], ["get", "palette.nosuch"], ["get", "sceneImage"], ["get", "tilt"], ["get", "xyzzyq"],
            ["get", "BLOOM"], ["get", "scene"], ["get", "homeLatitude"], ["get", "--json"],
            ["keys"], ["keys", "--all"], ["keys", "--names"], ["keys", "--all", "--names"], ["keys", "--json"],
            ["keys", "--all", "--json"], ["keys", "--scene", "comet"], ["keys", "--scene", "star close-up", "--json"],
            ["keys", "--scene", "nosuch"], ["keys", "--scene", "liveEarth"], ["keys", "--scene", "RINGED-PLANET", "--names"],
            ["set", "bloom=0.6"], ["set", "bloom=0.6", "pixelSize=4", "dither=blueNoise", "palette.core=#ffd27a", "darkMatter=off"],
            ["set", "bloom=99"], ["set", "bloom=-1"], ["set", "bloom=lots"], ["set", "bloom=nan"], ["set", "bloom=inf"],
            ["set", "bloom=0x1p-2"], ["set", "bloom= 0.5"], ["set", "bloom=1e-7"], ["set", "pixelSize=4.5"], ["set", "pixelSize=1e9"],
            ["set", "dither=plaid"], ["set", "dither=\"blueNoise\""], ["set", "galaxyType=barred"], ["set", "galaxyType=BARRED"],
            ["set", "palette.core=#abc"], ["set", "palette.core=abc"], ["set", "palette.core=#ABCDEF"], ["set", "palette.core=#ggg"],
            ["set", "palette.core={\"r\":1,\"g\":0,\"b\":0.5}"], ["set", "palette.core={\"r\":2,\"g\":0,\"b\":0}"],
            ["set", "palette.core=red"], ["set", "palette={}"], ["set", "palette.nosuch=#fff"], ["set", "bloomz=1"],
            ["set", "sceneImage={}"], ["set", "darkMatter=yes"], ["set", "darkMatter=2"], ["set", "darkMatter=TRUE"],
            ["set", "tilt=20"], ["set", "tilt=20", "scene=comet"], ["set", "scene=comet", "tilt=20"], ["set", "scene=nosuch"],
            ["set", "scene=ringed planet", "bloom=0.2"], ["set", "fps=165"], ["set", "fps=7"], ["set", "homeLatitude=95"],
            ["set", "homeLongitude=200"], ["set", "bloom"], ["set", "=1"], ["set", "--preset", "Synthwave"],
            ["set", "--preset", "Synthwave", "bloom=1"], ["set", "--preset", "nosuch"], ["set", "--preset", "scratch.deepfield"],
            ["set", "--preset", "bad.deepfield"], ["set", "--preset", "missing.deepfield"], ["set", "--preset", file],
            ["set"], ["set", "levels=3", "levels=9"], ["set", "skySeed=12345678901"],
            ["scene"], ["scene", "comet"], ["scene", "star close-up", "bloom=0.9"], ["scene", "nosuch"], ["scene", "ring"],
            ["scene", "galaxy", "galaxyType=barred", "darkMatter=false"], ["scene", "--preset", "Synthwave", "comet"],
            ["reset", "bloom"], ["reset", "bloom", "palette.core"], ["reset", "nosuch"], ["reset"], ["reset", "--all"],
            ["reset", "--scene", "comet"], ["reset", "--scene", "nosuch"], ["reset", "tilt"], ["reset", "palette"],
            ["scenes"], ["scenes", "--json"], ["scenes", "--names"], ["events", "--all", "--json"], ["events", "--json"],
            ["preset", "apply", "Synthwave"], ["preset", "apply", "scratch.deepfield", "bloom=0.4"], ["preset", "apply", "nosuch"],
            ["preset", "apply"],
        ]
        var text = ""
        for (name, config) in configs {
            for cmd in commands {
                store.config = config
                let o = CLIService.run(cmd, cwd: dir, inApp: false)
                let enc = JSONEncoder()
                enc.outputFormatting = .sortedKeys
                let after = (try? enc.encode(store.config)).map { String(decoding: $0, as: UTF8.self) } ?? "?"
                text += "=== [\(name)] \(cmd.joined(separator: " ")) -> \(o.code)\n--- out\n\(o.out)--- err\n\(o.err)--- config\n\(after)\n"
            }
        }
        do {
            try text.write(toFile: out, atomically: true, encoding: .utf8)
        } catch {
            print("can't write \(out)")
            return false
        }
        print("wrote \(configs.count * commands.count) commands to \(out)")
        return true
    }
}
