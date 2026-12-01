import CDeepFieldCore
import Foundation

/// A named color look for one scene, from the Rust core (`core/src/color_presets.rs`), which the
/// Windows port shares. The black hole, wormhole and disk-colored TDE use the shared palette
/// presets instead (`PaletteConfig.presets`).
package struct ColorPreset: Decodable {
    package let name: String
    /// The first few colors, for the preset's button.
    package let swatches: [RGB]
    /// Whether the config the list was made for wears this look.
    package let matches: Bool

    /// The scene's presets, its default look first; empty for scenes without their own colors.
    package static func all(for scene: SceneKind, in config: WallpaperConfig = WallpaperConfig()) -> [ColorPreset] {
        let list = CoreConfig.with(config) { c in scene.rawValue.withCString { df_color_presets($0, c) } }
        return CoreCall.decode([ColorPreset].self, list, "\(scene.rawValue) color presets") ?? []
    }

    /// Applies the scene's preset called `name`; false when there's none.
    @discardableResult
    package static func apply(_ name: String, for scene: SceneKind, to config: inout WallpaperConfig) -> Bool {
        let out = CoreConfig.with(config) { c in
            scene.rawValue.withCString { s in name.withCString { df_color_preset_apply(s, $0, c) } }
        }
        // as is: `decode` is for saved configs, and its migrations rewrite old values
        guard let applied = CoreCall.decode(WallpaperConfig.self, out, "config with \(name)", nullIsAnswer: true) else { return false }
        config = applied
        return true
    }
}
