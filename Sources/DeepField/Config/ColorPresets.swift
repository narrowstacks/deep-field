import Foundation

/// A named color look for one scene, from the Rust core (`core/src/color_presets.rs`), which the
/// Windows port shares. The black hole, wormhole and disk-colored TDE use the shared palette
/// presets instead (`PaletteConfig.presets`).
struct ColorPreset: Decodable {
    let name: String
    /// The first few colors, for the preset's button.
    let swatches: [RGB]
    /// Whether the config the list was made for wears this look.
    let matches: Bool

    /// The scene's presets, its default look first; empty for scenes without their own colors.
    static func all(for scene: SceneKind, in config: WallpaperConfig = WallpaperConfig()) -> [ColorPreset] {
        guard let data = try? JSONEncoder().encode(config),
              let list = Core.colorPresets(scene.rawValue, data) else { return [] }
        return (try? JSONDecoder().decode([ColorPreset].self, from: list)) ?? []
    }

    /// Applies the scene's preset called `name`; false when there's none.
    @discardableResult
    static func apply(_ name: String, for scene: SceneKind, to config: inout WallpaperConfig) -> Bool {
        guard let data = try? JSONEncoder().encode(config),
              let out = Core.applyColorPreset(scene.rawValue, name, data),
              // as is: `decode` is for saved configs, and its migrations rewrite old values
              let applied = try? JSONDecoder().decode(WallpaperConfig.self, from: out) else { return false }
        config = applied
        return true
    }
}
