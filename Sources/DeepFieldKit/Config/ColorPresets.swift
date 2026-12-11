import Foundation

/// A named color look for one scene, from the Rust core (`crates/core/src/color_presets.rs`), which the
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
        CustomizationCore.colorPresets(scene, config)
    }

    /// Applies the scene's preset called `name`; false when there's none.
    @discardableResult
    package static func apply(_ name: String, for scene: SceneKind, to config: inout WallpaperConfig) -> Bool {
        // as is: `decode` is for saved configs, and its migrations rewrite old values
        guard let applied = CustomizationCore.applyingColorPreset(name, scene, config) else { return false }
        config = applied
        return true
    }
}
