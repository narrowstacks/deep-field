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
            expect(store.config == WallpaperConfig() && store.note != nil && !store.keptCopy, "unreadable settings load as noted defaults")
            expect(d.data(forKey: "config") == broken, "loading wrote over unreadable settings")
            store.config.bloom = 2
            store.flush()
            expect(d.data(forKey: "config.unreadable") == broken, "unreadable settings not in the side key")
            expect((try? Data(contentsOf: kept)) == broken, "unreadable settings not in \(kept.lastPathComponent)")
            expect(store.keptCopy && store.note?.contains(kept.lastPathComponent) == true, "the note doesn't say where the copy went")
            let again = ConfigStore(defaults: d, keptFile: kept)
            expect(again.config.bloom == 2 && again.note == nil, "the save after keeping a copy doesn't load")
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
            // presets: one that reads, one the core can't read, one the app can't decode (its id
            // isn't a UUID); edits keep the last two as they were
            reset()
            let good = UserPreset(name: "Good", config: WallpaperConfig())
            guard let goodJSON = try? JSONEncoder().encode(good),
                  let goodEntry = try? JSONSerialization.jsonObject(with: goodJSON) else { return failures.append("saved: encode preset") }
            let newer: [String: Any] = ["id": "B", "name": "Newer", "config": 7]
            let odd: [String: Any] = ["id": "not-a-uuid", "name": "Odd", "config": ["bloom": 2]]
            d.set(try? JSONSerialization.data(withJSONObject: [goodEntry, newer, odd]), forKey: "userPresets")
            let store = PresetStore(defaults: d)
            expect(store.presets.map(\.name) == ["Good"], "presets loaded: \(store.presets.map(\.name))")
            expect(store.note?.contains("1 preset in") == true && store.note?.contains("couldn't be loaded") == true,
                   "the presets note: \(store.note ?? "none")")
            store.delete(good)
            let fresh = UserPreset(name: "Fresh", config: WallpaperConfig())
            do { try store.replace([fresh]) } catch { failures.append("saved: replace failed: \(error)") }
            expect(store.presets == [fresh], "the list after the edits")
            let stored = d.data(forKey: "userPresets").flatMap { try? JSONSerialization.jsonObject(with: $0) as? [[String: Any]] } ?? []
            expect(stored.contains { $0["id"] as? String == "B" && $0["config"] as? Int == 7 }, "the unreadable preset was dropped")
            expect(stored.contains { $0["id"] as? String == "not-a-uuid" && $0["name"] as? String == "Odd" }, "the turned-down preset was dropped")
            expect(stored.count == 3, "stored presets: \(stored.count)")
            let again = PresetStore(defaults: d)
            expect(again.presets == [fresh] && again.note != nil, "the presets after a reload")
        }

        autoreleasepool {
            // a stored list that isn't a list is never saved over
            reset()
            let notAList = Data(#"{"not": "a list"}"#.utf8)
            d.set(notAList, forKey: "userPresets")
            let store = PresetStore(defaults: d)
            expect(store.presets.isEmpty && store.note != nil, "an unreadable preset list loads as noted and empty")
            expect((try? store.replace([UserPreset(name: "X", config: WallpaperConfig())])) == nil, "saved over an unreadable preset list")
            expect(d.data(forKey: "userPresets") == notAList && store.presets.isEmpty, "the unreadable preset list changed")
        }
        return failures
    }
}
