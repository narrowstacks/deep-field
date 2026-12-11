import Foundation

package enum GalaxyType: String, Codable, CaseIterable, Identifiable, CatalogTitled {
    case spiral, barred, elliptical, irregular, ring
    package var id: String { rawValue }
    package static let catalogKey = "galaxyType"
}

package enum NebulaType: String, Codable, CaseIterable, Identifiable, CatalogTitled {
    case pillars, dark, emission, planetary, remnant
    package var id: String { rawValue }
    package static let catalogKey = "nebulaType"
}

package enum RingStyle: String, Codable, CaseIterable, Identifiable, CatalogTitled {
    case classic, broad, narrow, none
    package var id: String { rawValue }
    package static let catalogKey = "ringStyle"
}

package enum DitherPattern: String, Codable, CaseIterable, Identifiable, CatalogTitled {
    case bayer8, bayer4, bayer2, blueNoise, halftone, lines, noise, none
    package var id: String { rawValue }
    package static let catalogKey = "ditherPattern"
    /// The pattern's case in the shader's `ditherAt`. Saved settings use the raw value, so these
    /// stay fixed when cases are added or reordered.
    package var shaderIndex: Float {
        switch self {
        case .bayer8: 0
        case .bayer4: 1
        case .none: 2
        case .bayer2: 3
        case .blueNoise: 4
        case .halftone: 5
        case .lines: 6
        case .noise: 7
        }
    }
}

package enum Frequency: String, Codable, CaseIterable, Identifiable, CatalogTitled {
    case off, rare, normal, often
    package var id: String { rawValue }
    package static let catalogKey = "frequency"
    /// Events per unit time relative to normal.
    var rate: Double {
        switch self {
        case .off: 0
        case .rare: 0.4
        case .normal: 1
        case .often: 2.5
        }
    }
}

/// What the wallpaper does while the system asks apps to reduce motion (`ReduceMotion` in
/// crates/core/src/config.rs; what each does is the core's, `Motion::effective` in crates/core/src/motion.rs).
package enum ReduceMotion: String, Codable, CaseIterable, Identifiable, CatalogTitled {
    case calm, still, ignore
    package var id: String { rawValue }
    package static let catalogKey = "reduceMotion"
}

/// How the protoplanetary disk is seen: starlight scattered off its surface, the dust's own
/// millimeter glow (as ALMA sees it), or both.
package enum ProtoDiskLook: String, Codable, CaseIterable, Identifiable, CatalogTitled {
    case scattered, blend, alma
    package var id: String { rawValue }
    package static let catalogKey = "protoDiskLook"
}

/// The eclipse scene: whether the occluder keeps crossing the sun or stays parked on it.
package enum EclipseMotion: String, Codable, CaseIterable, Identifiable, CatalogTitled {
    case cycle, hold
    package var id: String { rawValue }
    package static let catalogKey = "eclipseMotion"
}

/// The world you stand on in the eclipse scene.
package enum EclipseWorld: String, Codable, CaseIterable, Identifiable, CatalogTitled {
    case rock, ice, desert, basalt
    package var id: String { rawValue }
    package static let catalogKey = "eclipseWorld"
}

/// The body hanging in the eclipse scene's sky.
package enum EclipseSkyBody: String, Codable, CaseIterable, Identifiable, CatalogTitled {
    case tealGiant, bandedGiant, ringedGiant, iceGiant, rockyMoon, none
    package var id: String { rawValue }
    package static let catalogKey = "eclipseSkyBody"
}

/// How big the black holes in the black hole merger are, which sets what surrounds them. Stellar
/// pairs (tens of suns, what LIGO hears) merge in empty space, or inside a quasar's gas disk where
/// the kicked remnant can set off a flare; intermediate ones sit in the crowded core of a star
/// cluster; supermassive pairs, brought together by a galaxy merger, are fed by a gas disk whose
/// middle the binary clears.
package enum BlackHoleMergerModel: String, Codable, CaseIterable, Identifiable, CatalogTitled {
    case stellar, agnDisk, intermediate, supermassive
    package var id: String { rawValue }
    package static let catalogKey = "blackHoleMergerModel"
}

/// Portrait framing for phone wallpapers: each scene is recomposed for a tall frame, with the
/// subject below the lock screen clock. `zoom` and `shift` adjust the scene's defaults.
package struct PhoneFraming: Codable, Equatable {
    package var zoom = 1.0      // > 1 moves in closer
    package var shift = 0.0     // moves the subject up (+) or down (-), as a fraction of the screen height

    package init(zoom: Double = 1.0, shift: Double = 0.0) {
        self.zoom = zoom
        self.shift = shift
    }

    /// What Reset Framing sets in `scene`. The shift is hidden where the real sky is drawn, so it's
    /// kept there for the scenes that use it.
    package func reset(in scene: SceneKind) -> PhoneFraming {
        PhoneFraming(shift: scene.drawsRealSky ? shift : 0)
    }
}

/// Disk colors for the tidal disruption scene.
package enum TDEDiskColors: String, Codable, CaseIterable, Identifiable, CatalogTitled {
    case palette, fiery, blueWhite
    package var id: String { rawValue }
    package static let catalogKey = "tdeDiskColors"
}
