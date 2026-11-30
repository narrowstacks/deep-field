import CDeepFieldCore
import Foundation

/// Which saved settings belong to which scene comes from the Rust core
/// (`core/src/customization.rs`), which the Windows port shares. Configs cross as their JSON.
/// The config is Codable with no failing values and scene names come from `SceneKind`, so the
/// core always reads them (--check-core); a refusal is a bug, not something to hide.
enum CustomizationCore {
    private static func json(_ c: WallpaperConfig) -> String {
        guard let data = try? JSONEncoder().encode(c), let text = String(data: data, encoding: .utf8) else {
            fatalError("the config couldn't be encoded for the core")
        }
        return text
    }

    private static func take(_ s: UnsafeMutablePointer<CChar>?, _ what: String) -> Data {
        guard let s else { fatalError("the core couldn't read the \(what)") }
        defer { df_string_free(s) }
        return Data(bytes: s, count: strlen(s))
    }

    private static func decode<T: Decodable>(_ type: T.Type, _ data: Data, _ what: String) -> T {
        guard let v = try? JSONDecoder().decode(type, from: data) else { fatalError("the core's \(what) didn't decode") }
        return v
    }

    static func resetting(_ c: WallpaperConfig, _ kind: SceneKind) -> WallpaperConfig {
        let out = take(json(c).withCString { t in kind.rawValue.withCString { df_scene_reset(t, $0) } }, "config to reset")
        return decode(WallpaperConfig.self, out, "reset config")
    }

    static func isCustomized(_ c: WallpaperConfig, _ kind: SceneKind) -> Bool {
        let r = json(c).withCString { t in kind.rawValue.withCString { df_scene_customized(t, $0) } }
        if r < 0 { fatalError("the core couldn't read the config to check \(kind)") }
        return r == 1
    }

    static func sceneKeys(_ kind: SceneKind) -> [String] {
        decode([String].self, take(kind.rawValue.withCString { df_scene_keys($0) }, "scene \(kind)"), "scene keys")
    }

    static func visibleSettings(_ c: WallpaperConfig) -> NSDictionary {
        let out = take(json(c).withCString { df_visible_settings($0) }, "config for its look")
        guard let dict = try? JSONSerialization.jsonObject(with: out) as? NSDictionary else {
            fatalError("the core's visible settings aren't a JSON object")
        }
        return dict
    }

    static func unusedInStills(_ kind: SceneKind) -> (keys: Set<String>, palette: Set<String>) {
        struct Unused: Decodable { let keys: Set<String>; let palette: Set<String> }
        let u = decode(Unused.self, take(kind.rawValue.withCString { df_unused_in_stills($0) }, "scene \(kind)"), "still lists")
        return (u.keys, u.palette)
    }
}
