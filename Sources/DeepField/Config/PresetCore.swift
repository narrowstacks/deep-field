import CDeepFieldCore
import Foundation

/// User presets' logic runs in the Rust core (`core/src/presets.rs`), which the Windows port
/// shares, so both apps apply presets and read and write `.deepfield` files the same way. Presets
/// and configs cross as their saved JSON.
enum PresetCore {
    private static func json<T: Encodable>(_ v: T) -> String? {
        (try? JSONEncoder().encode(v)).flatMap { String(data: $0, encoding: .utf8) }
    }

    private static func take(_ s: UnsafeMutablePointer<CChar>?) -> Data? {
        guard let s else { return nil }
        defer { df_string_free(s) }
        return Data(bytes: s, count: strlen(s))
    }

    static func applied(_ p: UserPreset, over current: WallpaperConfig) -> WallpaperConfig? {
        guard let a = json(p), let b = json(current),
              let out = take(a.withCString { pa in b.withCString { df_preset_apply(pa, $0) } }) else { return nil }
        return try? JSONDecoder().decode(WallpaperConfig.self, from: out)
    }

    static func matches(_ p: UserPreset, _ current: WallpaperConfig) -> Bool {
        guard let a = json(p), let b = json(current) else { return false }
        return a.withCString { pa in b.withCString { df_preset_matches(pa, $0) } } == 1
    }

    static func fileData(_ p: UserPreset, includePlace: Bool) -> Data? {
        guard let a = json(p) else { return nil }
        return take(a.withCString { df_preset_file($0, includePlace) })
    }

    /// A preset from a saved list entry or a file's JSON object, read leniently.
    static func preset(from dict: [String: Any]) -> UserPreset? {
        guard let data = try? JSONSerialization.data(withJSONObject: dict), let text = String(data: data, encoding: .utf8),
              let out = take(text.withCString { df_preset_read($0) }) else { return nil }
        return try? JSONDecoder().decode(UserPreset.self, from: out)
    }
}
