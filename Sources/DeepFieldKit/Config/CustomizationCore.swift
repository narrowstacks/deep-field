import CDeepFieldCore
import Foundation

/// Which saved settings belong to which scene comes from the Rust core
/// (`crates/core/src/customization.rs`), which the Windows port shares. Configs go in as `CoreConfig`
/// handles and come back as JSON. Scene names come from `SceneKind`, so the core always answers
/// (--check-core); if it ever doesn't, `CoreCall` logs it and each call falls back to leaving
/// things as they are.
enum CustomizationCore {
    /// `c` unchanged if the core couldn't reset it.
    static func resetting(_ c: WallpaperConfig, _ kind: SceneKind) -> WallpaperConfig {
        let out = CoreConfig.with(c) { h in kind.rawValue.withCString { df_scene_reset(h, $0) } }
        return CoreCall.optional(WallpaperConfig.self, out, "config with \(kind.rawValue) reset", fallback: c)
    }

    /// False if the core couldn't tell, which leaves Reset off.
    package static func isCustomized(_ c: WallpaperConfig, _ kind: SceneKind) -> Bool {
        let r = CoreConfig.with(c) { h in kind.rawValue.withCString { df_scene_customized(h, $0) } }
        return CoreCall.optionalFlag(r, "whether \(kind.rawValue) is customized", fallback: false)
    }

    /// None, logged, if the core couldn't answer.
    package static func sceneKeys(_ kind: SceneKind) -> [String] {
        CoreCall.optional([String].self, kind.rawValue.withCString { df_scene_keys($0) }, "\(kind.rawValue) keys", fallback: [])
    }

    /// Empty if the core couldn't answer.
    package static func visibleSettings(_ c: WallpaperConfig) -> NSDictionary {
        let out = CoreCall.optionalData(CoreConfig.with(c) { df_visible_settings($0) }, "visible settings")
        guard let out else { return [:] }
        guard let dict = try? JSONSerialization.jsonObject(with: out) as? NSDictionary else {
            Log.error("the core's visible settings didn't decode")
            return [:]
        }
        return dict
    }

    /// Nothing left out if the core couldn't answer, so a still is never skipped for it.
    static func unusedInStills(_ kind: SceneKind) -> (keys: Set<String>, palette: Set<String>) {
        struct Unused: Decodable { let keys: Set<String>; let palette: Set<String> }
        let u = CoreCall.optional(Unused.self, kind.rawValue.withCString { df_unused_in_stills($0) }, "\(kind.rawValue) still lists",
                                  fallback: Unused(keys: [], palette: []))
        return (u.keys, u.palette)
    }

    /// A config held in memory switched from scene `old` to its `scene`; nil, logged, if the core
    /// couldn't answer.
    static func switchingScene(_ c: WallpaperConfig, leaving old: SceneKind) -> WallpaperConfig? {
        guard let json = CoreCall.json(c) else { return nil }
        let out = json.withCString { j in
            old.rawValue.withCString { o in c.scene.rawValue.withCString { df_config_set_scene(j, o, $0) } }
        }
        return CoreCall.optional(WallpaperConfig.self, out, "config switched to \(c.scene.rawValue) (the scene stays \(old.rawValue))")
    }

    /// The tilt and image settings a config has once switched to a scene.
    struct SwitchedLook: Decodable { let tilt: Double; let image: ImageSettings }

    /// `c`'s look switched to each of `kinds`, by raw value, in one call rather than a whole
    /// config's round trip per scene; nil, logged, if the core couldn't answer.
    static func switchedLooks(_ c: WallpaperConfig, _ kinds: [SceneKind]) -> [String: SwitchedLook]? {
        guard let scenes = CoreCall.json(kinds.map(\.rawValue)) else { return nil }
        let out = CoreConfig.with(c) { h in scenes.withCString { df_scene_switches(h, $0) } }
        return CoreCall.optional([String: SwitchedLook].self, out, "scene switches for the stills")
    }

    /// The scene's color presets for `config`, its default look first; none, logged, if the core
    /// couldn't answer.
    static func colorPresets(_ scene: SceneKind, _ config: WallpaperConfig) -> [ColorPreset] {
        let list = CoreConfig.with(config) { c in scene.rawValue.withCString { df_color_presets($0, c) } }
        return CoreCall.optional([ColorPreset].self, list, "\(scene.rawValue) color presets", fallback: [])
    }

    /// `config` with the scene's preset called `name` applied; nil when there's no such preset.
    static func applyingColorPreset(_ name: String, _ scene: SceneKind, _ config: WallpaperConfig) -> WallpaperConfig? {
        let out = CoreConfig.with(config) { c in
            scene.rawValue.withCString { s in name.withCString { df_color_preset_apply(s, $0, c) } }
        }
        return CoreCall.answer(WallpaperConfig.self, out, "config with \(name)")
    }
}
