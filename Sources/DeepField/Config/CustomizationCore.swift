import CDeepFieldCore
import Foundation

/// Which saved settings belong to which scene comes from the Rust core
/// (`core/src/customization.rs`), which the Windows port shares. Configs cross as their JSON.
enum CustomizationCore {
    private static func json(_ c: WallpaperConfig) -> String? {
        (try? JSONEncoder().encode(c)).flatMap { String(data: $0, encoding: .utf8) }
    }

    private static func take(_ s: UnsafeMutablePointer<CChar>?) -> Data? {
        guard let s else { return nil }
        defer { df_string_free(s) }
        return Data(bytes: s, count: strlen(s))
    }

    static func resetting(_ c: WallpaperConfig, _ kind: SceneKind) -> WallpaperConfig {
        guard let text = json(c),
              let out = take(text.withCString { t in kind.rawValue.withCString { df_scene_reset(t, $0) } }) else { return c }
        return (try? JSONDecoder().decode(WallpaperConfig.self, from: out)) ?? c
    }

    static func isCustomized(_ c: WallpaperConfig, _ kind: SceneKind) -> Bool {
        guard let text = json(c) else { return false }
        return text.withCString { t in kind.rawValue.withCString { df_scene_customized(t, $0) } } == 1
    }

    static func sceneKeys(_ kind: SceneKind) -> [String] {
        guard let out = take(kind.rawValue.withCString { df_scene_keys($0) }) else { return [] }
        return (try? JSONDecoder().decode([String].self, from: out)) ?? []
    }

    static func visibleSettings(_ c: WallpaperConfig) -> NSDictionary {
        guard let text = json(c), let out = take(text.withCString { df_visible_settings($0) }),
              let dict = try? JSONSerialization.jsonObject(with: out) as? NSDictionary else { return [:] }
        return dict
    }

    static func unusedInStills(_ kind: SceneKind) -> (keys: Set<String>, palette: Set<String>) {
        struct Unused: Decodable { let keys: Set<String>; let palette: Set<String> }
        guard let out = take(kind.rawValue.withCString { df_unused_in_stills($0) }),
              let u = try? JSONDecoder().decode(Unused.self, from: out) else { return ([], []) }
        return (u.keys, u.palette)
    }
}
