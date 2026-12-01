/// A color as saved: the sRGB color the element shows where it's typically lit (a pick), or for
/// a few faint tints the color used as is. The core turns picks into shader light
/// (`core/src/palette.rs`).
struct RGB: Codable, Equatable {
    var r: Float, g: Float, b: Float
    init(_ r: Float, _ g: Float, _ b: Float) { self.r = r; self.g = g; self.b = b }
}

struct PaletteConfig: Codable, Equatable {
    var receding: RGB       // disk side moving away (redshifted)
    var approaching: RGB    // disk side moving toward you (blueshifted)
    var core: RGB           // hottest inner disk
    var ring: RGB           // photon ring / wormhole rim
    var nebulaA: RGB
    var nebulaB: RGB
    var farA: RGB           // wormhole's other universe
    var farB: RGB
    var starWarm: RGB
    var starCool: RGB
    var galaxy: RGB
    // galaxy scene
    var galaxyCore: RGB     // old stars: bulge and smooth disk
    var galaxyArms: RGB     // young blue stars in the arms
    var galaxyNebula: RGB   // star-forming (H II) regions
    var galaxyDust: RGB     // dust lanes

    /// The presets, from the core, where they're tuned in shader light; Gargantua is the default.
    static var presets: [(String, PaletteConfig)] { Core.palettePresets }
}
