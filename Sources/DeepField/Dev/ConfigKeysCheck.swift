import Foundation

/// TEMPORARY (core-cli-keys): runs a large corpus through the old Swift key engine
/// (OldConfigKeys) and the core's, and reports every difference. `--check-config-keys DIR`, DIR
/// a scratch folder for preset files.
enum ConfigKeysCheck {
    struct Rng {
        var state: UInt64
        mutating func next() -> UInt64 {
            state &+= 0x9E37_79B9_7F4A_7C15
            var z = state
            z = (z ^ (z >> 30)) &* 0xBF58_476D_1CE4_E5B9
            z = (z ^ (z >> 27)) &* 0x94D0_49BB_1331_11EB
            return z ^ (z >> 31)
        }
        mutating func int(_ n: Int) -> Int { Int(next() % UInt64(max(n, 1))) }
        mutating func unit() -> Double { Double(next() >> 11) / Double(1 << 53) }
        mutating func pick<T>(_ a: [T]) -> T { a[int(a.count)] }
    }

    static var total = 0
    static var counts: [String: Int] = [:]
    static var mismatches: [String] = []
    static var differ: [String: Int] = [:]

    static func same(_ area: String, _ label: String, _ a: String, _ b: String) {
        total += 1
        counts[area, default: 0] += 1
        if a != b { differ[area, default: 0] += 1 }
        if a != b, mismatches.count < 40 { print("DIFF [\(area)] \(label)\n   old: \(window(a, b))\n   new: \(window(b, a))"); fflush(stdout); mismatches.append("[\(area)] \(label)\n   old: \(a.prefix(600))\n   new: \(b.prefix(600))") }
    }

    /// The part of `a` around where it first differs from `b`.
    static func window(_ a: String, _ b: String) -> String {
        let x = Array(a), y = Array(b)
        let i = (0..<min(x.count, y.count)).first { x[$0] != y[$0] } ?? min(x.count, y.count)
        return String(x[max(0, i - 120)..<min(x.count, i + 120)])
    }

    static func enc(_ c: WallpaperConfig) -> String {
        let e = JSONEncoder()
        e.outputFormatting = .sortedKeys
        return (try? e.encode(c)).map { String(decoding: $0, as: UTF8.self) } ?? "?"
    }

    static func outcome(_ f: () throws -> (config: WallpaperConfig, warnings: [String])) -> String {
        do {
            let r = try f()
            return "ok \(enc(r.config)) notes: \(r.warnings.joined(separator: " | "))"
        } catch let e as CLIError {
            return "error: \(e.message)"
        } catch {
            return "thrown: \(error)"
        }
    }

    /// Old JSON text with its numbers written short, as the core writes them, so the rest of the
    /// layout can be compared exactly.
    static func shortNumbers(_ s: String) -> String {
        var out = "", i = s.startIndex, inString = false
        while i < s.endIndex {
            let ch = s[i]
            if inString {
                out.append(ch)
                if ch == "\\" { i = s.index(after: i); if i < s.endIndex { out.append(s[i]) } }
                else if ch == "\"" { inString = false }
                i = s.index(after: i)
                continue
            }
            if ch == "\"" { inString = true; out.append(ch); i = s.index(after: i); continue }
            if ch == "-" || ch.isNumber {
                var j = i
                while j < s.endIndex, "-+.eE0123456789".contains(s[j]) { j = s.index(after: j) }
                let token = String(s[i..<j])
                if token.contains(where: { ".eE".contains($0) }), let x = Double(token) {
                    var t = "\(x)"
                    if t.hasSuffix(".0") { t.removeLast(2) }
                    out += t
                } else {
                    out += token
                }
                i = j
                continue
            }
            out.append(ch)
            i = s.index(after: i)
        }
        return out
    }

    static func run(dir: String) -> Bool {
        var rng = Rng(state: 0xC0FFEE)
        let d = WallpaperConfig()

        // configs: the defaults, every scene, and scrambled ones
        var bases: [(String, WallpaperConfig)] = [("default", d)]
        for k in SceneKind.allCases where ProcessInfo.processInfo.environment["ALL_SCENES"] != nil || [.galaxy, .comet, .liveEarth, .ringedPlanet, .eclipse].contains(k) {
            var c = d
            c.scene = k
            bases.append((k.rawValue, c))
        }
        let numericPaths = OldConfigKeys.allPaths(d).filter { OldConfigKeys.value(at: $0.split(separator: ".").map(String.init), in: OldConfigKeys.object(d)) is NSNumber }
        for n in 0..<(Int(ProcessInfo.processInfo.environment["SCRAMBLED"] ?? "") ?? 5) {
            var c = d
            c.scene = rng.pick(SceneKind.listed)
            var list: [OldConfigKeys.Assignment] = []
            for _ in 0..<15 {
                let key = rng.pick(numericPaths)
                let v = OldConfigKeys.value(at: key.split(separator: ".").map(String.init), in: OldConfigKeys.object(c))
                if OldConfigKeys.isBool(v) { list.append(.init(key: key, raw: rng.int(2) == 0 ? "true" : "false")) }
                else if let x = (v as? NSNumber)?.doubleValue { list.append(.init(key: key, raw: "\(x * (0.5 + rng.unit()) + (rng.int(3) == 0 ? 1 : 0))")) }
            }
            list.append(.init(key: "palette.core", raw: String(format: "#%06x", rng.int(0xffffff))))
            if let r = try? OldConfigKeys.apply(list, to: c, listedScenesOnly: false) { c = r.config }
            if rng.int(2) == 0 { c.scene = rng.pick(SceneKind.listed) }
            bases.append(("scrambled\(n)", c))
        }

        let numberRaws = ["0", "1", "-1", "0.5", "99", "1e9", "1e-7", "4.5", "4", "4.0", "nan", "inf", "-inf", "lots", "", " 1", "1 ",
                          "0x10", "0x1p-2", "0X10", "+2", ".5", "5.", "1e400", "1_0", "1e", "-0", "12345678901", "1e20", "-1e20",
                          "0.30000000000000004", "1.5e-7", "1e17", "-1e17", "1e18", "99999999999999999", "123456789012345678", "2147483648", "9007199254740993", "\u{0661}", "0x.8", "0x1.8p", "true"]
        let boolRaws = ["true", "false", "yes", "no", "on", "off", "1", "0", "TRUE", "Off", "2", "maybe", "", " true", "\"true\""]
        let colorRaws = ["#abc", "abc", "#ABCDEF", "ff8a3d", "#ggg", "#12345", "#1234567", "red", "{\"r\":1,\"g\":0,\"b\":0.5}",
                         "{\"r\":2,\"g\":-1,\"b\":0}", "{\"r\":1}", "#+fffff", "#-00000", "", "#", "{}", "[1,2,3]", "#000", "#fff",
                         "{\"r\":0.1234567,\"g\":0.5,\"b\":0.25}", "{\"r\":1,\"g\":0,\"b\":0,\"a\":1}", "#ÄÄÄ", "#0x1234"]
        let jsonRaws = ["{}", "[]", "null", "nonsense", "[1,2]", "{\"a\":1}", "\"text\"", "3", ""]
        let badKeys = ["bloomz", "palete.core", "xyzzyq", "BLOOM", "sceneImage", "sharedTilt", "sceneTilt.comet", "palette.nosuch",
                       ".bloom", "bloom.", "palette..core", "tdeCycleMinutes", "phoneFraming", "a", "bloom.x", "pallete", "glow",
                       "starz", "sharedImage.bloom", "zz", "disk", "Palette.Core", "palette.core.r", "scene.x"]
        let sceneNames = SceneKind.allCases.flatMap { [$0.rawValue, $0.title, $0.title.uppercased(), $0.rawValue.lowercased()] }
            + ["ring", "", "nosuch", "!!", "star close-up", "RINGED-PLANET", "black", "planet", "earth", "\"comet\"", "a", "g", "  comet  ", "comet!"]

        for (name, c) in bases {
            print("base \(name): \(total) so far, \(differ)")
            fflush(stdout)
            let dict = OldConfigKeys.object(c)
            let paths = OldConfigKeys.allPaths(c)

            // keys
            same("keys", "\(name) all", paths.joined(separator: ","), ConfigKeys.names(c, all: true).joined(separator: ","))
            let own = WallpaperConfig.sceneKeys(c.scene) + OldConfigKeys.imageKeys
            same("keys", "\(name) own", own.joined(separator: ","), ConfigKeys.names(c, all: false).joined(separator: ","))
            for list in [paths, own, paths + badKeys] {
                let old = list.compactMap { key -> String? in
                    guard let v = OldConfigKeys.value(at: key.split(separator: ".").map(String.init), in: dict) else { return nil }
                    let kind: String
                    if let choices = OldConfigKeys.choices(for: key) { kind = choices.joined(separator: "|") }
                    else if OldConfigKeys.isColor(v) { kind = "color" }
                    else if OldConfigKeys.isBool(v) { kind = "bool" }
                    else if v is NSNumber { kind = "number" }
                    else if v is String { kind = "text" }
                    else { kind = "json" }
                    return "\(key)=\(OldConfigKeys.display(v)):\(kind)"
                }
                let new = ConfigKeys.rows(c, list).map { "\($0.key)=\($0.value):\($0.type)" }
                same("keys", "\(name) rows \(list.count)", old.joined(separator: "\n"), new.joined(separator: "\n"))
            }

            // get
            var shown = dict
            OldConfigKeys.internalKeys.forEach { shown[$0] = nil }
            same("get", "\(name) all", shortNumbers(OldConfigKeys.json(shown, pretty: true)),
                 ConfigKeys.json(text: ConfigKeys.settings(c, withInternal: false) ?? "", pretty: true))
            same("get", "\(name) raw", shortNumbers(OldConfigKeys.json(dict, pretty: false)),
                 ConfigKeys.json(text: ConfigKeys.settings(c, withInternal: true) ?? "", pretty: false))
            for key in paths + badKeys + ["", ".", "palette", "sceneImage", "scene", "tilt"] { autoreleasepool {
                let old: String
                if let v = OldConfigKeys.value(at: key.split(separator: ".").map(String.init), in: dict) {
                    old = "\(v is [Any] || (v is [String: Any] && !OldConfigKeys.isColor(v)) ? shortNumbers(OldConfigKeys.display(v)) : OldConfigKeys.display(v))\n\(shortNumbers(OldConfigKeys.json(v, pretty: true)))"
                } else {
                    let near = OldConfigKeys.suggestions(for: key, in: paths)
                    old = "error: unknown setting \u{201C}\(key)\u{201D}" + (near.isEmpty ? "" : " (did you mean \(near.joined(separator: ", "))?)")
                }
                let new: String
                do {
                    let v = try ConfigKeys.get(c, [key])[0].value
                    new = "\(ConfigKeys.display(v))\n\(ConfigKeys.json(v, pretty: true))"
                } catch let e as CLIError { new = "error: \(e.message)" } catch { new = "\(error)" }
                same("get", "\(name) \(key)", old, new)
            } }

            // set, one key at a time
            for key in paths + badKeys {
                let v = OldConfigKeys.value(at: key.split(separator: ".").map(String.init), in: dict)
                var raws: [String]
                if OldConfigKeys.isColor(v) { raws = colorRaws + [OldConfigKeys.display(v!)] }
                else if OldConfigKeys.isBool(v) { raws = boolRaws }
                else if let n = v as? NSNumber {
                    raws = numberRaws
                    for _ in 0..<4 { raws.append("\(n.doubleValue * (rng.unit() * 4 - 2))") }
                    raws.append("\(Int(n.doubleValue) + 1)")
                } else if v is String {
                    let choices = OldConfigKeys.choices(for: key) ?? []
                    raws = choices + choices.map { $0.uppercased() } + choices.map { "\"\($0)\"" } + ["plaid", "", "\"\"", "123", "null", "{}"]
                } else { raws = jsonRaws }
                if v == nil { raws = ["1", "#fff", "true", "x"] }
                for raw in raws { autoreleasepool {
                    let arg = "\(key)=\(raw)"
                    same("set", "\(name) \(arg)", outcome { try OldConfigKeys.apply(OldConfigKeys.assignments([arg]), to: c) },
                         outcome { try ConfigKeys.apply([arg], to: c) })
                } }
            }
            // scenes by assignment, with and without other keys, either order
            for scene in sceneNames where !["random", "shuffle"].contains(scene.lowercased()) {
                for listed in [true, false] {
                    for args in [["scene=\(scene)"], ["scene=\(scene)", "tilt=20"], ["tilt=20", "scene=\(scene)"], ["bloom=0.2", "scene=\(scene)"]] { autoreleasepool {
                        same("set", "\(name) \(args) listed \(listed)", outcome { try OldConfigKeys.apply(OldConfigKeys.assignments(args), to: c, listedScenesOnly: listed) },
                             outcome { try ConfigKeys.apply(args, to: c, listedScenesOnly: listed) })
                    } }
                }
            }
            // malformed arguments
            for args in [["bloom"], ["=1"], ["-x=1"], ["bloom=1", "nope"], [""], ["a=b=c"], ["palette.core=#fff=1"], ["--bloom=1"]] {
                same("set", "\(name) \(args)", outcome { try OldConfigKeys.apply(OldConfigKeys.assignments(args), to: c) },
                     outcome { try ConfigKeys.apply(args, to: c) })
            }
            // several at once
            let pool = paths + ["scene"]
            for _ in 0..<150 { autoreleasepool {
                var args: [String] = []
                for _ in 0..<(1 + rng.int(4)) {
                    let key = rng.pick(pool)
                    if key == "scene" { args.append("scene=\(rng.pick(SceneKind.listed).rawValue)"); continue }
                    let v = OldConfigKeys.value(at: key.split(separator: ".").map(String.init), in: dict)
                    let raw: String
                    if OldConfigKeys.isColor(v) { raw = rng.pick(colorRaws) }
                    else if OldConfigKeys.isBool(v) { raw = rng.pick(boolRaws) }
                    else if let n = v as? NSNumber { raw = rng.int(3) == 0 ? rng.pick(numberRaws) : "\(n.doubleValue * (rng.unit() * 3 - 1))" }
                    else if v is String { raw = rng.pick((OldConfigKeys.choices(for: key) ?? []) + ["plaid", "x"]) }
                    else { raw = rng.pick(jsonRaws) }
                    args.append("\(key)=\(raw)")
                }
                same("set", "\(name) \(args)", outcome { try OldConfigKeys.apply(OldConfigKeys.assignments(args), to: c) },
                     outcome { try ConfigKeys.apply(args, to: c) })
                // the same as saved-format values (render --config)
                var values: [String: Any] = [:]
                for a in args { if let eq = a.firstIndex(of: "=") { values[String(a[..<eq])] = String(a[a.index(after: eq)...]) } }
                if values.count == args.count, values.count == 1 {
                    let (k, rawText) = (values.first!.key, values.first!.value as! String)
                    let jv: Any = (try? JSONSerialization.jsonObject(with: Data(rawText.utf8), options: .fragmentsAllowed)) ?? rawText
                    let dv: [String: Any] = [k: jv]
                    let oldList = dv.map { k, v in OldConfigKeys.Assignment(key: k, raw: OldConfigKeys.isColor(v) ? OldConfigKeys.display(v) : OldConfigKeys.json(v, pretty: false)) }
                    same("values", "\(name) \(dv)", outcome { try OldConfigKeys.apply(oldList, to: c, listedScenesOnly: false) },
                         outcome { try ConfigKeys.apply(values: dv, to: c, listedScenesOnly: false) })
                }
            } }

            // reset
            let defaults = OldConfigKeys.object(WallpaperConfig())
            for keys in paths.map({ [$0] }) + badKeys.map({ [$0] }) + [["scene"], ["tilt"], ["palette"], ["sceneImage"], ["bloom", "palette.core"], [], ["bloom", "nosuch"]] { autoreleasepool {
                let old = outcome {
                    let list = try keys.map { key -> OldConfigKeys.Assignment in
                        guard let v = OldConfigKeys.value(at: key.split(separator: ".").map(String.init), in: defaults) else {
                            throw CLIError("unknown setting \u{201C}\(key)\u{201D}")
                        }
                        return OldConfigKeys.Assignment(key: key, raw: OldConfigKeys.isColor(v) ? OldConfigKeys.display(v) : OldConfigKeys.json(v, pretty: false))
                    }
                    return (try OldConfigKeys.apply(list, to: c).config, [])
                }
                same("reset", "\(name) \(keys)", old, outcome { (try ConfigKeys.reset(keys, in: c), []) })
            } }
        }

        // scene names
        for name in sceneNames {
            for listed in [true, false] {
                for current in [nil] + SceneKind.allCases.prefix(3).map(Optional.some) {
                    let old: String, new: String
                    do { old = try SceneKind.oldNamed(name, listedOnly: listed, current: current).rawValue } catch let e as CLIError { old = "error: \(e.message)" } catch { old = "?" }
                    do { new = try SceneKind.named(name, listedOnly: listed, current: current).rawValue } catch let e as CLIError { new = "error: \(e.message)" } catch { new = "?" }
                    same("scene", "\(name) listed \(listed) current \(current?.rawValue ?? "-")", old, new)
                }
            }
        }
        for current in SceneKind.listed {
            for _ in 0..<20 {
                let k = try? SceneKind.named(rng.pick(["random", "Shuffle", "RANDOM!"]), current: current)
                same("scene", "random from \(current)", "listed, not current", k.map { $0 != current && $0.isListed ? "listed, not current" : "got \($0)" } ?? "error")
            }
        }

        // values shown and printed
        let samples: [Any] = [0.1, 0.3, 1e-5, 1.5e-7, 1e15, 1e16, 1.2345e16, 123456789012345.6, 1e20, -0.0, 0.30000000000000004, 5e-324,
                              0.0001, 0.00012, 2.5e15, 1e22, -1e-7, 1e17, 3, -7, 0, true, false, "text", "a/b\"c\n\u{1}é", NSNull(),
                              [Any](), [String: Any](), [1, [2, [3]]], ["r": 0.5, "g": 0.25, "b": 1], ["r": 2, "g": -1, "b": 0.5],
                              ["r": 1, "g": 1], ["b": [1, 2], "a": ["x": NSNull(), "y": "z"], "e": [Any](), "f": [String: Any](), "t": true],
                              ["a10": 1, "a9": 1, "aB": 1, "ab": 1, "aC": 1, "Ab": 1, "a_b": 1, "a-": 1, "A": 1, "a": 1, "B": 1, "b": 1,
                               "a1": 1, "a01": 1, "Z": 1, "z": 1, "starA": 1, "stara": 1, "bloomRadius": 1, "bloomed": 1, "x2y": 1, "x10y": 1]]
        for (i, v) in samples.enumerated() {
            same("print", "\(i) display \(v)", OldConfigKeys.display(v), ConfigKeys.display(v))
            for pretty in [false, true] {
                same("print", "\(i) json \(pretty) \(v)", shortNumbers(OldConfigKeys.json(v, pretty: pretty)), ConfigKeys.json(v, pretty: pretty))
            }
        }
        for x in [0, 1, -1, 0.5, 1e15, 1e15 - 1, 1e16, 1e-5, 2.5, 59.999, 1440, 90, -0.0, 1.0 / 3, 1e300] {
            same("print", "number \(x)", OldConfigKeys.number(x), ConfigKeys.number(x))
        }

        // presets: files, the user's saved ones, palettes and the scene's color presets
        let fm = FileManager.default
        try? fm.createDirectory(atPath: dir, withIntermediateDirectories: true)
        func write(_ file: String, _ data: Data?) { if let data { fm.createFile(atPath: (dir as NSString).appendingPathComponent(file), contents: data) } }
        var saved: [UserPreset] = []
        for (i, (_, c)) in bases.suffix(4).enumerated() {
            var p = UserPreset(name: ["Mine", "Night Drive", "synthwave", "Ünïcode"][i], config: c)
            p.includesPlace = i == 1
            saved.append(p)
        }
        write("good.deepfield", PresetStore.fileData(for: saved[0]))
        write("Good Upper.DEEPFIELD", PresetStore.fileData(for: saved[1]))
        write("plain.json", PresetStore.fileData(for: saved[2], includePlace: true))
        write("noext", PresetStore.fileData(for: saved[3]))
        write("bad.deepfield", Data("not json".utf8))
        write("array.deepfield", Data("[1,2]".utf8))
        write("noconfig.deepfield", Data("{\"name\":\"x\"}".utf8))
        try? fm.createDirectory(atPath: (dir as NSString).appendingPathComponent("Folder"), withIntermediateDirectories: true)
        let palettes = PaletteConfig.presets.map(\.0)
        for (name, c) in bases.prefix(8) + bases.suffix(3) {
            var names = ["good.deepfield", "Good Upper.DEEPFIELD", "plain.json", "noext", "bad.deepfield", "array.deepfield", "noconfig.deepfield",
                         "missing.deepfield", "missing.json", "Folder", "nosuch", "", "MINE", "mine", " Mine", "Night Drive", "SYNTHWAVE",
                         "Ünïcode", "ünïcode", "~/no-such-deep-field-file.deepfield", (dir as NSString).appendingPathComponent("good.deepfield")]
            names += palettes + palettes.map { $0.uppercased() } + ColorPreset.all(for: c.scene).map(\.name) + ColorPreset.all(for: c.scene).map { $0.name.lowercased() }
            for preset in names { autoreleasepool {
                let old = outcome { var x = c; try OldPresetLookup.apply(preset, to: &x, cwd: dir, saved: saved); return (x, []) }
                let new = outcome { (try applyPreset(preset, to: c, cwd: dir, saved: saved), []) }
                same("preset", "\(name) \(preset)", old, new)
            } }
        }

        print("config keys: \(total) comparisons, \(differ.values.reduce(0, +)) differ")
        for (area, n) in counts.sorted(by: { $0.key < $1.key }) { print("  \(area): \(n), \(differ[area] ?? 0) differ") }
        for m in mismatches.prefix(40) { print(m) }
        return differ.isEmpty
    }

    /// PresetLookup.apply with a given saved list instead of the user's.
    static func applyPreset(_ name: String, to c: WallpaperConfig, cwd: String, saved: [UserPreset]) throws -> WallpaperConfig {
        try PresetLookup.apply(name, to: c, cwd: cwd, saved: saved)
    }
}
