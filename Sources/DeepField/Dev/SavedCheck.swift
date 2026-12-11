import DeepFieldKit
import Foundation

extension CoreCheck {
    /// Saved settings, presets and schedules that don't load go through the real stores, over a
    /// throwaway UserDefaults suite and folder, and nothing is lost across a save: settings the
    /// core can't read, settings the app's decoder turns down, a preset list with entries of each
    /// kind, and a schedule with an entry this build can't read or that doesn't read at all.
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
            // a saved scene the app doesn't list loads as Black Hole, switched to as picking it
            // does, so the parked scene keeps its tilt (the core's rule, `show_listed_scene`)
            reset()
            var parked = WallpaperConfig()
            parked.tilt = 30
            parked.scene = .nebula
            parked.tilt = 12
            guard let data = try? JSONEncoder().encode(parked) else { return failures.append("saved: encode") }
            d.set(data, forKey: "config")
            let store = ConfigStore(defaults: d, keptFile: kept)
            expect(store.config.scene == .blackHole && store.config.tilt == 30 && store.config.sceneTilt["nebula"] == 12,
                   "a saved unlisted scene loads as \(store.config.scene) at \(store.config.tilt)")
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
            expect(store.note?.contains("1 preset in") == true && store.note?.contains("Cannot load 1 saved preset") == true,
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

        let keptSchedule = folder.appendingPathComponent("schedule.invalid.json")
        let scenes = SceneKind.listed
        autoreleasepool {
            // the schedule: an entry naming a scene this build lacks (a newer build's, or one
            // left after a rollback) loads the rest, and edits keep it where it was
            reset()
            var s = WallpaperSchedule()
            s.entries = [ScheduleEntry(target: .scene(scenes[0])), ScheduleEntry(target: .scene(scenes[1]), minute: 600)]
            s.fadeSeconds = 15
            guard let encoded = try? JSONEncoder().encode(s),
                  var dict = try? JSONSerialization.jsonObject(with: encoded) as? [String: Any],
                  var list = dict["entries"] as? [Any] else { return failures.append("saved: encode schedule") }
            let stranger: [String: Any] = ["id": UUID().uuidString, "target": ["scene": ["_0": "dysonSwarmV2"]], "minute": 60, "weekdays": [2]]
            list.insert(stranger, at: 1)
            dict["entries"] = list
            d.set(try? JSONSerialization.data(withJSONObject: dict), forKey: "schedule")
            var heard = 0
            let store = ScheduleStore(defaults: d, keptFile: keptSchedule, changed: { _ in heard += 1 })
            expect(store.schedule == s, "a schedule with an unknown scene's entry loads the rest: \(store.schedule.entries.count) entries")
            expect(store.note?.contains("1 schedule entry") == true, "the schedule note: \(store.note ?? "none")")
            store.schedule.entries.removeAll { $0.id == s.entries[1].id }
            store.schedule.entries = []
            let storedEntries = d.data(forKey: "schedule")
                .flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: Any] }?["entries"] as? [[String: Any]] ?? []
            expect(storedEntries.count == 1 && storedEntries.first?["id"] as? String == stranger["id"] as? String,
                   "the unknown scene's entry was dropped by an edit: \(storedEntries.count) stored")
            expect(heard == 2 && store.keptCopy == nil && d.object(forKey: "schedule.unreadable") == nil, "an edit kept a copy of a schedule that read")
            let again = ScheduleStore(defaults: d, keptFile: keptSchedule)
            expect(again.schedule.entries.isEmpty && again.schedule.fadeSeconds == 15 && again.note != nil, "the schedule after a reload")

            // what the core stores reads in this app's decoder (the model 0.4.10 has too), field for field
            again.schedule.entries = [ScheduleEntry(target: .scene(scenes[2]), minute: 75, weekdays: [1, 7])]
            again.schedule.transition = .warp
            let decoded = d.data(forKey: "schedule").flatMap { try? JSONDecoder().decode(WallpaperSchedule.self, from: $0) }
            expect(decoded?.transition == .warp && decoded?.fadeSeconds == 15 && decoded?.anchor == again.schedule.anchor
                   && decoded?.entries.first.map { [$0] } == again.schedule.entries, "the stored schedule doesn't decode as it was")
        }

        autoreleasepool {
            // a stored schedule that isn't valid JSON: loading writes nothing, the next edit keeps it
            reset()
            let broken = Data(#"{ "entries": "#.utf8)
            d.set(broken, forKey: "schedule")
            let store = ScheduleStore(defaults: d, keptFile: keptSchedule)
            expect(store.schedule.entries.isEmpty && store.note != nil && store.keptCopy == nil, "an unreadable schedule loads as noted and empty")
            expect(d.data(forKey: "schedule") == broken, "loading wrote over an unreadable schedule")
            let entry = ScheduleEntry(target: .scene(scenes[0]))
            store.schedule.entries.append(entry)
            expect(d.data(forKey: "schedule.unreadable") == broken && (try? Data(contentsOf: keptSchedule)) == broken,
                   "the unreadable schedule wasn't kept")
            expect(store.keptCopy == keptSchedule && store.note?.contains(keptSchedule.lastPathComponent) == true,
                   "the schedule note doesn't say where the copy went: \(store.note ?? "none")")
            let again = ScheduleStore(defaults: d, keptFile: keptSchedule)
            expect(again.schedule.entries == [entry] && again.note == nil, "the schedule saved over it doesn't load")

            // a second time: the first copy stays, the new one goes beside it
            let broken2 = Data("not a schedule".utf8)
            d.set(broken2, forKey: "schedule")
            let second = ScheduleStore(defaults: d, keptFile: keptSchedule)
            second.schedule.enabled = true
            expect(d.data(forKey: "schedule.unreadable") == broken && (try? Data(contentsOf: keptSchedule)) == broken,
                   "a second time wrote over the first kept schedule")
            let newFile = second.keptCopy
            let newKey = d.dictionaryRepresentation().keys.first { $0.hasPrefix("schedule.unreadable-") }
            expect(newFile != nil && newFile != keptSchedule && newFile.flatMap { try? Data(contentsOf: $0) } == broken2,
                   "the second schedule copy isn't in its own file: \(newFile?.lastPathComponent ?? "none")")
            expect(newKey.flatMap { d.data(forKey: $0) } == broken2, "the second schedule copy isn't in its own side key")
            expect(ScheduleStore(defaults: d, keptFile: keptSchedule).schedule.enabled, "the schedule saved the second time doesn't load")
        }

        autoreleasepool {
            // a schedule the core reads but the app's decoder turns down (a bug of ours): kept the same way
            reset()
            var s = WallpaperSchedule()
            s.entries = [ScheduleEntry(target: .scene(scenes[0]))]
            guard let original = try? JSONEncoder().encode(s) else { return failures.append("saved: encode schedule") }
            d.set(original, forKey: "schedule")
            let store = ScheduleStore(defaults: d, keptFile: keptSchedule, decode: { _ in nil })
            expect(store.schedule.entries.isEmpty && store.note != nil, "a turned-down schedule loads as noted and empty")
            store.schedule.shuffle = true
            expect(d.data(forKey: "schedule.unreadable") == original && (try? Data(contentsOf: keptSchedule)) == original,
                   "the turned-down schedule wasn't kept before the save")
        }

        autoreleasepool {
            // the real decoder: an entry the core reads but the app can't (an id that isn't a
            // UUID) is skipped alone, and the stored schedule is kept before an edit replaces it
            reset()
            var s = WallpaperSchedule()
            s.entries = [ScheduleEntry(target: .scene(scenes[0]))]
            guard let encoded = try? JSONEncoder().encode(s),
                  var dict = try? JSONSerialization.jsonObject(with: encoded) as? [String: Any],
                  var list = dict["entries"] as? [Any] else { return failures.append("saved: encode schedule") }
            list.append(["id": "not-a-uuid", "target": ["scene": ["_0": scenes[1].rawValue]], "minute": 60, "weekdays": [2]])
            dict["entries"] = list
            guard let original = try? JSONSerialization.data(withJSONObject: dict) else { return failures.append("saved: encode schedule") }
            d.set(original, forKey: "schedule")
            let store = ScheduleStore(defaults: d, keptFile: keptSchedule)
            expect(store.schedule.entries == s.entries && store.note != nil,
                   "an entry the app can't decode took others with it, or went unnoted: \(store.schedule.entries.count) entries")
            expect(d.data(forKey: "schedule") == original, "loading wrote over a schedule the app couldn't fully decode")
            store.schedule.fadeSeconds = 30
            expect(d.data(forKey: "schedule.unreadable") == original && (try? Data(contentsOf: keptSchedule)) == original,
                   "the schedule with an entry the app couldn't decode wasn't kept before the save")
            expect(store.keptCopy == keptSchedule && ScheduleStore(defaults: d, keptFile: keptSchedule).schedule.fadeSeconds == 30,
                   "the schedule saved after keeping it doesn't load")
        }
        return failures
    }
}
