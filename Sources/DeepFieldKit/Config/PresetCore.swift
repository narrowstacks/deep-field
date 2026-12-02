import CDeepFieldCore
import Foundation

/// User presets' logic runs in the Rust core (`core/src/presets.rs`), which the Windows port
/// shares, so both apps apply presets and read and write `.deepfield` files the same way. Presets
/// cross as their saved JSON, the current settings as a `CoreConfig` handle.
enum PresetCore {
    /// nil, logged, if the core couldn't apply it.
    static func applied(_ p: UserPreset, over current: WallpaperConfig) -> WallpaperConfig? {
        guard let preset = CoreCall.json(p) else { return nil }
        let out = CoreConfig.with(current) { c in preset.withCString { df_preset_apply($0, c) } }
        return CoreCall.decode(WallpaperConfig.self, out, "config with preset \(p.name)")
    }

    /// False, logged, if the core couldn't tell.
    static func matches(_ p: UserPreset, _ current: WallpaperConfig) -> Bool {
        guard let preset = CoreCall.json(p) else { return false }
        return matches(json: preset, name: p.name, current)
    }

    /// The same for a preset already encoded (`CoreCall.json`), so a list asked on every settings
    /// change encodes each preset once.
    static func matches(json preset: String, name: String, _ current: WallpaperConfig) -> Bool {
        let r = CoreConfig.with(current) { c in preset.withCString { df_preset_matches($0, c) } }
        if r < 0 { Log.error("the core couldn't compare preset \(name)") }
        return r == 1
    }

    static func fileData(_ p: UserPreset, includePlace: Bool) -> Data? {
        guard let preset = CoreCall.json(p) else { return nil }
        let out = CoreCall.take(preset.withCString { df_preset_file($0, includePlace) })
        if out == nil { Log.error("the core couldn't write preset \(p.name)") }
        return out
    }

    /// A preset from a `.deepfield` file's JSON object, read leniently; nil, logged, if the core
    /// doesn't make one of it (it isn't one, or the core failed). The saved list goes through
    /// `SavedCore`, which keeps the entries that don't read.
    static func preset(from dict: [String: Any]) -> UserPreset? {
        guard let data = try? JSONSerialization.data(withJSONObject: dict) else { return nil }
        let out = String(decoding: data, as: UTF8.self).withCString { df_preset_read($0) }
        guard out != nil else {
            Log.warning("the core didn't read a preset from that JSON: it isn't one, or the core failed")
            return nil
        }
        return CoreCall.decode(UserPreset.self, out, "preset")
    }
}
