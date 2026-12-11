/// A color as saved: the sRGB color the element shows where it's typically lit (a pick), or for
/// a few faint tints the color used as is. The core turns picks into shader light
/// (`crates/core/src/palette.rs`).
package struct RGB: Codable, Equatable {
    package var r: Float, g: Float, b: Float
    package init(_ r: Float, _ g: Float, _ b: Float) { self.r = r; self.g = g; self.b = b }
}

package struct PaletteConfig: Codable, Equatable {
    package var receding: RGB       // disk side moving away (redshifted)
    package var approaching: RGB    // disk side moving toward you (blueshifted)
    package var core: RGB           // hottest inner disk
    package var ring: RGB           // photon ring / wormhole rim
    package var nebulaA: RGB
    package var nebulaB: RGB
    package var farA: RGB           // wormhole's other universe
    package var farB: RGB
    package var starWarm: RGB
    package var starCool: RGB
    package var galaxy: RGB
    // galaxy scene
    package var galaxyCore: RGB     // old stars: bulge and smooth disk
    package var galaxyArms: RGB     // young blue stars in the arms
    package var galaxyNebula: RGB   // star-forming (H II) regions
    package var galaxyDust: RGB     // dust lanes

    /// The presets, from the core, where they're tuned in shader light; Gargantua is the default.
    package static var presets: [(String, PaletteConfig)] { Core.palettePresets }
}
