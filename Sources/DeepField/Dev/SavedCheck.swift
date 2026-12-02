import DeepFieldKit
import Foundation

extension CoreCheck {
    /// Saved settings and presets that don't load go through the real stores, over a throwaway
    /// UserDefaults suite and folder, and nothing is lost across a save: settings the core can't
    /// read, settings the app's decoder turns down, and a preset list with entries of each kind.
    static func savedSettings() -> [String] {
        // one fixed name, emptied before and after: macOS leaves an empty plist behind for a suite
        let suite = "deepfield.check.saved"
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("\(suite).\(UUID().uuidString)", isDirectory: true)
        guard let d = UserDefaults(suiteName: suite) else { return ["saved: no throwaway defaults suite"] }
        defer {
            d.removePersistentDomain(forName: suite)
            try? FileManager.default.removeItem(at: folder)
        }
        var failures: [String] = []
        func expect(_ ok: Bool, _ what: String) { if !ok { failures.append("saved: \(what)") } }
        let kept = folder.appendingPathComponent("config.invalid.json")
        let keptPresets = folder.appendingPathComponent("presets.invalid.json")
        func reset() {
            d.removePersistentDomain(forName: suite)
            try? FileManager.default.removeItem(at: folder)
        }

        autoreleasepool {
            // settings the core can't read: loading writes nothing, the first save keeps them
            reset()
            let broken = Data(#"{ "scene": "#.utf8)
            d.set(broken, forKey: "config")
            let store = ConfigStore(defaults: d, keptFile: kept)
            expect(store.config == WallpaperConfig() && store.note != nil && store.keptCopy == nil, "unreadable settings load as noted defaults")
            expect(d.data(forKey: "config") == broken, "loading wrote over unreadable settings")
            store.config.bloom = 2
            store.flush()
            expect(d.data(forKey: "config.unreadable") == broken, "unreadable settings not in the side key")
            expect((try? Data(contentsOf: kept)) == broken, "unreadable settings not in \(kept.lastPathComponent)")
            expect(store.keptCopy == kept && store.note?.contains(kept.lastPathComponent) == true, "the note doesn't say where the copy went")
            let again = ConfigStore(defaults: d, keptFile: kept)
            expect(again.config.bloom == 2 && again.note == nil, "the save after keeping a copy doesn't load")

            // a second time: the first copy stays, the new one goes beside it
            let broken2 = Data("not settings".utf8)
            d.set(broken2, forKey: "config")
            let second = ConfigStore(defaults: d, keptFile: kept)
            second.config.bloom = 3
            second.flush()
            expect(d.data(forKey: "config.unreadable") == broken && (try? Data(contentsOf: kept)) == broken,
                   "a second time wrote over the first kept copy")
            let newFile = second.keptCopy
            let newKey = d.dictionaryRepresentation().keys.first { $0.hasPrefix("config.unreadable-") }
            expect(newFile != nil && newFile != kept && newFile.flatMap { try? Data(contentsOf: $0) } == broken2,
                   "the second copy isn't in its own file: \(newFile?.lastPathComponent ?? "none")")
            expect(newKey.flatMap { d.data(forKey: $0) } == broken2, "the second copy isn't in its own side key")
            expect(second.note?.contains(newFile?.lastPathComponent ?? "?") == true, "the note doesn't name the second copy")

            // the same bytes again reuse that copy rather than add a third
            d.set(broken2, forKey: "config")
            let third = ConfigStore(defaults: d, keptFile: kept)
            third.config.bloom = 4
            third.flush()
            let keys = d.dictionaryRepresentation().keys.filter { $0.hasPrefix("config.unreadable-") }
            expect(third.keptCopy == newFile && keys.count == 1, "the same bytes again made another copy: \(keys.sorted())")
        }

        autoreleasepool {
            // a copy whose file couldn't be written is only in the side key, and the note doesn't
            // name a file
            reset()
            d.set(Data("x".utf8), forKey: "config")
            // a folder made a file, which nothing can be written inside
            try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            let blocked = folder.appendingPathComponent("blocked")
            FileManager.default.createFile(atPath: blocked.path, contents: Data())
            let store = ConfigStore(defaults: d, keptFile: blocked.appendingPathComponent("config.invalid.json"))
            store.config.bloom = 2
            store.flush()
            expect(d.data(forKey: "config.unreadable") == Data("x".utf8), "the side key copy without a file")
            expect(store.keptCopy == nil && store.note?.contains(".json") == false, "the note names a file that wasn't written: \(store.note ?? "none")")
        }

        autoreleasepool {
            // settings the core reads but the app's decoder turns down (a bug of ours): kept the same way
            reset()
            var varied = WallpaperConfig()
            varied.scene = .gasGiant
            varied.gasWind = 3
            guard let original = try? JSONEncoder().encode(varied) else { return failures.append("saved: encode") }
            d.set(original, forKey: "config")
            let store = ConfigStore(defaults: d, keptFile: kept, decode: { _ in nil })
            expect(store.config == WallpaperConfig() && store.note != nil, "turned-down settings load as noted defaults")
            store.config.pixelSize = 6
            store.flush()
            expect(d.data(forKey: "config.unreadable") == original && (try? Data(contentsOf: kept)) == original,
                   "turned-down settings weren't kept before the save")
            expect(WallpaperConfig.decode(original) == varied, "the kept settings don't load as they were")
            let again = ConfigStore(defaults: d, keptFile: kept)
            expect(again.config.pixelSize == 6 && again.note == nil, "the save after a turned-down load doesn't load")
        }

        autoreleasepool {
            // presets: one that reads, one the core can't read, one whose id isn't a UUID (reads,
            // with one made from it, as 0.4.10 read it), one the app can't decode (acted out:
            // the core always gives the app a preset it decodes); edits keep the second and last
            // as they were
            reset()
            let good = UserPreset(name: "Good", config: WallpaperConfig())
            guard let goodJSON = try? JSONEncoder().encode(good),
                  let goodEntry = try? JSONSerialization.jsonObject(with: goodJSON) else { return failures.append("saved: encode preset") }
            let newer: [String: Any] = ["id": "B", "name": "Newer", "config": 7]
            let odd: [String: Any] = ["id": "not-a-uuid", "name": "Odd", "config": ["bloom": 2]]
            let turned: [String: Any] = ["id": UUID().uuidString, "name": "Turned", "config": ["bloom": 3]]
            d.set(try? JSONSerialization.data(withJSONObject: [goodEntry, newer, odd, turned]), forKey: "userPresets")
            let turnDown = { (data: Data) -> UserPreset? in
                (try? JSONDecoder().decode(UserPreset.self, from: data)).flatMap { $0.name == "Turned" ? nil : $0 }
            }
            let store = PresetStore(defaults: d, keptFile: keptPresets, decode: turnDown)
            expect(store.presets.map(\.name) == ["Good", "Odd"], "presets loaded: \(store.presets.map(\.name))")
            let oddID = store.presets.last?.id
            expect(PresetStore(defaults: d, keptFile: keptPresets, decode: turnDown).presets.last?.id == oddID,
                   "a preset whose id isn't a UUID reads with another id each time")
            expect(store.note?.contains("1 preset in") == true && store.note?.contains("couldn't be loaded") == true,
                   "the presets note: \(store.note ?? "none")")
            store.delete(good)
            let fresh = UserPreset(name: "Fresh", config: WallpaperConfig())
            do { try store.replace([fresh]) } catch { failures.append("saved: replace failed: \(error)") }
            expect(store.presets == [fresh], "the list after the edits")
            let stored = d.data(forKey: "userPresets").flatMap { try? JSONSerialization.jsonObject(with: $0) as? [[String: Any]] } ?? []
            expect(stored.contains { $0["id"] as? String == "B" && $0["config"] as? Int == 7 }, "the unreadable preset was dropped")
            expect(stored.contains { $0["id"] as? String == turned["id"] as? String && $0["name"] as? String == "Turned" },
                   "the turned-down preset was dropped")
            expect(stored.count == 3, "stored presets: \(stored.count)")
            let again = PresetStore(defaults: d, keptFile: keptPresets, decode: turnDown)
            expect(again.presets == [fresh] && again.note != nil, "the presets after a reload")
        }

        autoreleasepool {
            // a stored list that isn't a list: loading writes nothing, the next save keeps it
            reset()
            let notAList = Data(#"{"not": "a list"}"#.utf8)
            d.set(notAList, forKey: "userPresets")
            let store = PresetStore(defaults: d, keptFile: keptPresets)
            expect(store.presets.isEmpty && store.note != nil, "an unreadable preset list loads as noted and empty")
            expect(d.data(forKey: "userPresets") == notAList, "loading wrote over an unreadable preset list")
            let x = UserPreset(name: "X", config: WallpaperConfig())
            do { try store.replace([x]) } catch { failures.append("saved: saving over an unreadable list failed: \(error)") }
            expect(d.data(forKey: "userPresets.unreadable") == notAList && (try? Data(contentsOf: keptPresets)) == notAList,
                   "the unreadable preset list wasn't kept")
            expect(store.keptCopy == keptPresets && store.note?.contains(keptPresets.lastPathComponent) == true,
                   "the presets note doesn't say where the copy went: \(store.note ?? "none")")
            expect(PresetStore(defaults: d, keptFile: keptPresets).presets == [x], "the list saved over it doesn't load")
        }
        return failures
    }
}
