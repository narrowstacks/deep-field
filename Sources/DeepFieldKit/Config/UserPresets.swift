import Combine
import Foundation
import UniformTypeIdentifiers

/// A saved customization: everything about the look (scene, its settings, colors, sky, image),
/// but not the machine's own settings (frame rate, lock screen), which stay as they are. Live
/// Earth's place can be someone's own location, so a preset only brings it when asked to.
package struct UserPreset: Codable, Identifiable, Equatable {
    package var id = UUID()
    package var name: String
    package var config: WallpaperConfig
    /// Whether applying it also moves Live Earth to its place.
    package var includesPlace = false

    package init(id: UUID = UUID(), name: String, config: WallpaperConfig, includesPlace: Bool = false) {
        self.id = id
        self.name = name
        self.config = config
        self.includesPlace = includesPlace
    }

    /// `config` with the machine's own settings (frame rate, lock screen) taken from `current`,
    /// and Live Earth's place too unless the preset includes it (worked out by the core).
    package func applied(over current: WallpaperConfig) -> WallpaperConfig {
        PresetCore.applied(self, over: current) ?? current
    }

    /// Whether `current` is this preset's look, so the menus show it as the current one.
    package func matches(_ current: WallpaperConfig) -> Bool {
        PresetCore.matches(self, current)
    }
}

/// The user's presets, kept in UserDefaults, plus import and export as `.deepfield` files
/// (JSON: `{"format": "deep-field-preset", "version": 1, "name": ..., "config": {...}}`).
package final class PresetStore: ObservableObject {
    package static let shared = PresetStore()
    package static let fileExtension = "deepfield"
    /// The type the app's Info.plist declares (scripts/build-app.sh), so Finder opens these files
    /// in Deep Field; by extension where it isn't declared (the command line, a test).
    package static var fileType: UTType {
        UTType("com.narrowstacks.deepfield.preset") ?? UTType(filenameExtension: fileExtension, conformingTo: .json) ?? .json
    }

    private let key = "userPresets"
    private let defaults: UserDefaults
    /// Changed only by `commit`, after the list is stored.
    @Published package private(set) var presets: [UserPreset] = [] {
        didSet {
            currentAnswer = nil
            encoded = nil
        }
    }
    /// Each preset's JSON for the core, made once per list (nil until `current` needs it):
    /// `current` compares every preset on each settings change, many times a second while a
    /// slider is dragged.
    private var encoded: [String?]?
    /// Entries the core read but the app couldn't decode (a bug on our side: the two models
    /// disagree), as the core gave them, with their place in the list. Every save writes them back.
    private var held: [(index: Int, json: String)] = []
    /// The core's note about entries, or a whole list, this version can't read.
    private var coreNote: String?
    private var saveProblem: String?
    /// The core couldn't answer what's stored (logged), so nothing may be saved over it.
    private var unloaded = false
    /// Where a stored list that didn't load is kept before a save replaces it: a side key, and a
    /// file the user can find (`keptFile`).
    private let keptKey = "userPresets.unreadable"
    package let keptFile: URL
    /// The file this run kept a list that didn't load in.
    package private(set) var keptCopy: URL?

    /// What to tell the user about the saved presets, for the Presets menus; nil when all is well.
    package var note: String? {
        let unusable = held.isEmpty ? nil
            : tr("mac-presets-held", ["count": held.count])
        let lines = [saveProblem, coreNote, unusable].compactMap { $0 }
        return lines.isEmpty ? nil : lines.joined(separator: ". ")
    }

    private convenience init() {
        self.init(defaults: .standard, keptFile: SavedCore.folder.appendingPathComponent("presets.invalid.json"))
    }

    /// A store over `defaults`: the app's (`shared`), or a throwaway suite and folder for a check,
    /// which can stand in for the app's decoder to act out it turning an entry the core read down.
    package init(defaults: UserDefaults, keptFile: URL,
                 decode: (Data) -> UserPreset? = { try? JSONDecoder().decode(UserPreset.self, from: $0) }) {
        self.defaults = defaults
        self.keptFile = keptFile
        // each entry read by the core's lenient decoder, so a preset saved by an older or newer
        // version still loads; one it can't read stays stored as it was
        guard let found = SavedCore.read(.presets, defaults.data(forKey: key), as: [String].self) else {
            // with nothing read, a save would drop every stored preset, so none is made
            unloaded = true
            coreNote = tr("mac-user-presets-your-presets-didn-t-load")
            return
        }
        if found.state == .unreadable {
            // in the app's own words: the core's note gives the reason, which the log keeps
            Log.error("the saved presets don't load (\(found.reason ?? "")); the next preset change keeps them in \(keptFile.path)")
            coreNote = tr("mac-user-presets-your-saved-presets-didn-t")
        } else if let n = found.note {
            Log.warning(n)
            coreNote = n
        }
        var list: [UserPreset] = []
        for (i, json) in found.value.enumerated() {
            if let p = decode(Data(json.utf8)) {
                list.append(p)
            } else {
                Log.error("BUG: saved preset \(i + 1) read in the core, but the app couldn't decode what the core made of it; it is kept as it is")
                held.append((i, json))
            }
        }
        presets = list
    }

    /// Stores `list` as the core decides (`SavedCore`), then makes it the list: a save that fails
    /// leaves the menus showing what's stored. False, logged and noted, when nothing was stored.
    @discardableResult
    private func commit(_ list: [UserPreset]) -> Bool {
        guard !unloaded else {
            Log.error("couldn't save the presets: the stored ones didn't load")
            return false
        }
        var entries: [String] = []
        for p in list {
            guard let json = CoreCall.json(p) else { return false }
            entries.append(json)
        }
        // the ones the app couldn't decode back at their places, or at the end of a shorter list
        for h in held { entries.insert(h.json, at: min(h.index, entries.count)) }
        let stored = defaults.data(forKey: key)
        switch SavedCore.write(.presets, over: stored, value: "[\(entries.joined(separator: ","))]") {
        case .write(let data, let keep):
            if keep, let stored {
                keptCopy = SavedCore.keepCopy(stored, of: "presets", defaults: defaults, key: keptKey, file: keptFile)
                coreNote = keptCopy.map { tr("mac-kept-copy-presets", ["file": $0.lastPathComponent]) }
                    ?? tr("mac-user-presets-your-earlier-presets-didn-t")
            }
            defaults.set(data, forKey: key)
            saveProblem = nil
            presets = list
            return true
        case .refused(let why):
            Log.error("couldn't save the presets: \(why)")
            saveProblem = tr("mac-save-failed-presets", ["why": why])
            // the menus read the note as they open; this redraws Customize's
            objectWillChange.send()
            return false
        }
    }

    // MARK: editing

    /// Saves the current settings under `name`, replacing a preset of the same name (which keeps
    /// its place option unless `includePlace` is given). Nil, noted, if it couldn't be saved.
    @discardableResult
    package func saveCurrent(as name: String, includePlace: Bool? = nil) -> UserPreset? {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        var preset = UserPreset(name: trimmed.isEmpty ? tr("preset-untitled") : trimmed, config: ConfigStore.shared.config,
                                includesPlace: includePlace ?? false)
        var list = presets
        if let i = list.firstIndex(where: { $0.name.caseInsensitiveCompare(preset.name) == .orderedSame }) {
            preset.id = list[i].id
            preset.includesPlace = includePlace ?? list[i].includesPlace
            list[i] = preset
        } else {
            list.append(preset)
        }
        return commit(list) ? preset : nil
    }

    package func apply(_ preset: UserPreset) {
        ConfigStore.shared.config = preset.applied(over: ConfigStore.shared.config)
    }

    /// The preset keeps the place it was saved with either way, so this can be switched back.
    package func setIncludesPlace(_ on: Bool, for preset: UserPreset) {
        var list = presets
        guard let i = list.firstIndex(where: { $0.id == preset.id }) else { return }
        list[i].includesPlace = on
        commit(list)
    }

    /// Every preset at once, for the command line (the core works out the new list).
    package func replace(_ list: [UserPreset]) throws {
        guard commit(list) else { throw CocoaError(.fileWriteUnknown, userInfo: [NSLocalizedDescriptionKey: saveProblem ?? "couldn't save presets"]) }
    }

    package func delete(_ preset: UserPreset) { commit(presets.filter { $0.id != preset.id }) }

    /// False, changing nothing, when the name is empty, another preset has it, or it couldn't be
    /// saved.
    @discardableResult
    package func rename(_ preset: UserPreset, to name: String) -> Bool {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        var list = presets
        guard !trimmed.isEmpty, let i = list.firstIndex(where: { $0.id == preset.id }) else { return false }
        if let other = named(trimmed), other.id != preset.id { return false }
        list[i].name = trimmed
        return commit(list)
    }

    /// The preset called `name`, ignoring case and surrounding space.
    package func named(_ name: String) -> UserPreset? {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        return presets.first { $0.name.caseInsensitiveCompare(trimmed) == .orderedSame }
    }

    /// `name`, with a number if a preset already has it.
    package func unusedName(_ base: String) -> String {
        var name = base, n = 2
        while named(name) != nil {
            name = "\(base) \(n)"
            n += 1
        }
        return name
    }

    /// The preset the current settings match, if any. The menus ask on every redraw, so the answer
    /// is kept until the settings or the list change.
    package var current: UserPreset? { current(for: ConfigStore.shared.config) }

    /// The preset `c` is, if any; kept like `current`.
    package func current(for c: WallpaperConfig) -> UserPreset? {
        if let a = currentAnswer, a.config == c { return a.preset }
        let jsons = encoded ?? presets.map { CoreCall.json($0) }
        encoded = jsons
        let found = zip(presets, jsons).first { p, json in
            json.map { PresetCore.matches(json: $0, name: p.name, c) } ?? false
        }?.0
        currentAnswer = (c, found)
        return found
    }

    private var currentAnswer: (config: WallpaperConfig, preset: UserPreset?)?

    // MARK: files

    /// The file, written by the core so both apps' files are the same format: sorted keys, short
    /// numbers. Without `includePlace` it holds the default place. With it, the place is a fixed
    /// one: following the Mac would mean someone else's Mac.
    package static func fileData(for preset: UserPreset, includePlace: Bool = false) -> Data? {
        PresetCore.fileData(preset, includePlace: includePlace)
    }

    /// A preset from a file's JSON, read leniently (the core's loader), so one saved by an older
    /// or newer version still loads. A file never makes someone else's Mac use its location.
    package static func preset(from dict: [String: Any]) -> UserPreset? {
        PresetCore.preset(from: dict)
    }

    /// Reads a `.deepfield` file and adds it (a name already in use gets a number).
    @discardableResult
    package func importFile(_ url: URL) throws -> UserPreset {
        try add(Self.read(url))
    }

    /// The preset in a `.deepfield` (or JSON) file, without adding it.
    package static func read(_ url: URL) throws -> UserPreset {
        let data = try Data(contentsOf: url)
        guard let dict = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              let preset = preset(from: dict) else {
            throw CocoaError(.fileReadCorruptFile, userInfo: [NSFilePathErrorKey: url.path])
        }
        return preset
    }

    /// Adds a preset read from a file as a new one (a name already in use gets a number), and
    /// returns it as saved.
    @discardableResult
    package func add(_ read: UserPreset) throws -> UserPreset {
        var preset = read
        preset.id = UUID()
        preset.name = unusedName(preset.name)
        guard commit(presets + [preset]) else {
            throw CocoaError(.fileWriteUnknown, userInfo: [NSLocalizedDescriptionKey: saveProblem ?? "couldn't save presets"])
        }
        return preset
    }
}
