import Foundation

enum SceneKind: String, Codable, CaseIterable, Identifiable, CatalogTitled {
    case blackHole, tidalDisruption, wormhole, binary, trinary, galaxy, pulsar, nebula, planetaryNebula, ringedPlanet, auroraOrbit, liveEarth, gasGiant, protoplanetaryDisk, neutronMerger, blackHoleMerger, dysonSwarm, roguePlanet, eclipse, quasar, comet, stellarSurface
    var id: String { rawValue }
    static let catalogKey = "sceneKind"
    /// Scenes offered in the Customize window. The nebula scene is parked for now (its code is
    /// kept; flip this to bring it back).
    var isListed: Bool { self != .nebula }
    static var listed: [SceneKind] { allCases.filter(\.isListed) }

    /// Glow added to the global bloom setting for scenes whose look leans on it.
    /// The eclipse takes most of it back: its bright inner corona would otherwise glow across the
    /// moon's black disk.
    var extraBloom: Double {
        switch self {
        case .auroraOrbit: 0.4
        case .protoplanetaryDisk, .dysonSwarm: 0.2
        case .eclipse: -0.22
        default: 0
        }
    }

    /// Draws the real sky, from a camera held over a place on Earth, so the Sky section, the shared
    /// sky events and the camera tilt have nothing to act on.
    var drawsRealSky: Bool { self == .liveEarth }

    /// Scenes with a Tilt slider, which keep their own tilt. The galaxy, tidal disruption and quasar
    /// have viewing angles instead.
    var hasTilt: Bool { !drawsRealSky && ![.galaxy, .tidalDisruption, .quasar].contains(self) }

    /// The settings a per-scene reset puts back for other scenes too, for its help.
    var sharedNote: String? { UICatalog.shared.scene(self).sharedNote }

    /// Scenes that show the orbiting planets.
    var hasPlanets: Bool { [.blackHole, .wormhole, .binary, .trinary].contains(self) }
}
