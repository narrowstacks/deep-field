import CDeepFieldCore
import Foundation

/// Which saved settings belong to which scene comes from the Rust core
/// (`core/src/customization.rs`), which the Windows port shares. Configs go in as `CoreConfig`
/// handles and come back as JSON. Scene names come from `SceneKind`, so the core always answers
/// (--check-core); if it ever doesn't, `CoreCall` logs it and each call falls back to leaving
/// things as they are.
enum CustomizationCore {
    /// `c` unchanged if the core couldn't reset it.
    static func resetting(_ c: WallpaperConfig, _ kind: SceneKind) -> WallpaperConfig {
        let out = CoreConfig.with(c) { h in kind.rawValue.withCString { df_scene_reset(h, $0) } }
        return CoreCall.decode(WallpaperConfig.self, out, "config with \(kind.rawValue) reset") ?? c
    }

    /// False if the core couldn't tell, which leaves Reset off.
    package static func isCustomized(_ c: WallpaperConfig, _ kind: SceneKind) -> Bool {
        let r = CoreConfig.with(c) { h in kind.rawValue.withCString { df_scene_customized(h, $0) } }
        if r < 0 { Log.error("the core couldn't check whether \(kind.rawValue) is customized") }
        return r == 1
    }

    package static func sceneKeys(_ kind: SceneKind) -> [String] {
        CoreCall.decode([String].self, kind.rawValue.withCString { df_scene_keys($0) }, "\(kind.rawValue) keys") ?? []
    }

    /// Empty if the core couldn't answer.
    package static func visibleSettings(_ c: WallpaperConfig) -> NSDictionary {
        let out = CoreCall.take(CoreConfig.with(c) { df_visible_settings($0) })
        guard let out, let dict = try? JSONSerialization.jsonObject(with: out) as? NSDictionary else {
            Log.error("the core couldn't give the visible settings")
            return [:]
        }
        return dict
    }

    /// Nothing left out if the core couldn't answer, so a still is never skipped for it.
    static func unusedInStills(_ kind: SceneKind) -> (keys: Set<String>, palette: Set<String>) {
        struct Unused: Decodable { let keys: Set<String>; let palette: Set<String> }
        let u = CoreCall.decode(Unused.self, kind.rawValue.withCString { df_unused_in_stills($0) }, "\(kind.rawValue) still lists")
        return (u?.keys ?? [], u?.palette ?? [])
    }
}
