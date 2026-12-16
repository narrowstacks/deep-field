import Foundation

package enum SceneKind: String, Codable, CaseIterable, Identifiable, CatalogTitled {
    case blackHole, tidalDisruption, wormhole, binary, trinary, galaxy, pulsar, nebula, planetaryNebula, ringedPlanet, auroraOrbit, liveEarth, gasGiant, protoplanetaryDisk, neutronMerger, blackHoleMerger, dysonSwarm, roguePlanet, eclipse, quasar, comet, stellarSurface, earthFromMoon, liveMoon
    package var id: String { rawValue }
    package static let catalogKey = "sceneKind"

    // The traits below are the core's (`SceneKind` in crates/core/src/config.rs), read once as
    // `SceneTraits` (Core.swift).

    /// Scenes offered in the Customize window. The nebula scene is parked for now (its code is
    /// kept).
    package var isListed: Bool { traits.listed }
    package static var listed: [SceneKind] { allCases.filter(\.isListed) }

    /// Glow added to the global bloom setting for scenes whose look leans on it.
    package var extraBloom: Double { traits.extraBloom }

    /// Draws the real sky, from a camera held over a place on Earth, standing on the Moon or locked
    /// on the Moon, so the Sky section, the shared sky events and the camera tilt have nothing to
    /// act on.
    package var drawsRealSky: Bool { traits.drawsRealSky }

    /// Draws the real Earth now, with Live Earth's maps, live layers, stars and planets.
    package var showsLiveEarth: Bool { traits.showsLiveEarth }

    /// Scenes with a Tilt slider, which keep their own tilt.
    package var hasTilt: Bool { traits.hasTilt }

    /// The settings a per-scene reset puts back for other scenes too, for its help.
    package var sharedNote: String? { UICatalog.shared.scene(self).sharedNote }

    /// Scenes that show the orbiting planets.
    package var hasPlanets: Bool { traits.hasPlanets }
}
