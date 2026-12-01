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
    package static var fileType: UTType { UTType(filenameExtension: fileExtension, conformingTo: .json) ?? .json }

    private let key = "userPresets"
    @Published package private(set) var presets: [UserPreset] = [] {
        didSet {
            save()
            currentAnswer = nil
        }
    }

    private init() {
        guard let data = UserDefaults.standard.data(forKey: key),
              let list = try? JSONSerialization.jsonObject(with: data) as? [[String: Any]] else { return }
        // decoded one by one through the config's lenient decoder, so a preset saved by an older
        // or newer version still loads (unknown or missing keys fall back to defaults)
        presets = list.compactMap(Self.preset(from:))
    }

    private func save() {
        guard let data = try? JSONEncoder().encode(presets) else { return }
        UserDefaults.standard.set(data, forKey: key)
    }

    // MARK: editing

    /// Saves the current settings under `name`, replacing a preset of the same name (which keeps
    /// its place option unless `includePlace` is given).
    @discardableResult
    package func saveCurrent(as name: String, includePlace: Bool? = nil) -> UserPreset {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        var preset = UserPreset(name: trimmed.isEmpty ? "Untitled" : trimmed, config: ConfigStore.shared.config,
                                includesPlace: includePlace ?? false)
        if let i = presets.firstIndex(where: { $0.name.caseInsensitiveCompare(preset.name) == .orderedSame }) {
            preset.id = presets[i].id
            preset.includesPlace = includePlace ?? presets[i].includesPlace
            presets[i] = preset
        } else {
            presets.append(preset)
        }
        return preset
    }

    package func apply(_ preset: UserPreset) {
        ConfigStore.shared.config = preset.applied(over: ConfigStore.shared.config)
    }

    /// The preset keeps the place it was saved with either way, so this can be switched back.
    package func setIncludesPlace(_ on: Bool, for preset: UserPreset) {
        guard let i = presets.firstIndex(where: { $0.id == preset.id }) else { return }
        presets[i].includesPlace = on
    }

    /// Every preset at once, for the command line (the core works out the new list).
    package func replace(_ list: [UserPreset]) { presets = list }

    package func delete(_ preset: UserPreset) { presets.removeAll { $0.id == preset.id } }

    /// False, changing nothing, when the name is empty or another preset has it.
    @discardableResult
    package func rename(_ preset: UserPreset, to name: String) -> Bool {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, let i = presets.firstIndex(where: { $0.id == preset.id }) else { return false }
        if let other = named(trimmed), other.id != preset.id { return false }
        presets[i].name = trimmed
        return true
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
    package var current: UserPreset? {
        let c = ConfigStore.shared.config
        if let a = currentAnswer, a.config == c { return a.preset }
        let found = presets.first { $0.matches(c) }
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

    /// A preset from a saved list entry or a file's JSON, read leniently (the core's loader), so
    /// one saved by an older or newer version still loads. A file never makes someone else's Mac
    /// use its location.
    package static func preset(from dict: [String: Any]) -> UserPreset? {
        PresetCore.preset(from: dict)
    }

    /// Reads a `.deepfield` file and adds it (a name already in use gets a number).
    @discardableResult
    package func importFile(_ url: URL) throws -> UserPreset {
        let data = try Data(contentsOf: url)
        guard let dict = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              var preset = Self.preset(from: dict) else {
            throw CocoaError(.fileReadCorruptFile, userInfo: [NSFilePathErrorKey: url.path])
        }
        preset.id = UUID()
        preset.name = unusedName(preset.name)
        presets.append(preset)
        return preset
    }
}
