import Foundation

package struct WallpaperConfig: Codable, Equatable {
    /// The default settings, which the core holds (`WallpaperConfig::default` in
    /// crates/core/src/config.rs), with the colors tuned in shader light already turned into picks.
    package init() { self = Self.defaults }

    /// Read once. Nothing its decode reaches calls `WallpaperConfig()`: `ImageSettings` falls back
    /// to its own defaults, read from the same JSON.
    private static let defaults: WallpaperConfig = {
        guard let c = try? JSONDecoder().decode(WallpaperConfig.self, from: Core.defaultConfig()) else {
            fatalError("the core's default config doesn't decode")   // --check-core guards the keys
        }
        return c
    }()

    /// Switching scenes also swaps in that scene's tilt, and its own image settings if it has them:
    /// the core puts the old scene's back where they belong and brings in the new scene's
    /// (`WallpaperConfig::set_scene`, which Windows switches with too). If the core can't answer
    /// (logged), the scene stays as it was: changing it alone would hand the old scene's tilt and
    /// image settings to the new one, to be saved there.
    package var scene: SceneKind {
        didSet {
            guard scene != oldValue else { return }
            // Neither assignment runs this didSet again: replacing the whole config doesn't, and
            // nor does setting `scene` inside its own observer.
            if let switched = CustomizationCore.switchingScene(self, leaving: oldValue) {
                self = switched
            } else {
                scene = oldValue
            }
        }
    }

    // Look
    package var pixelSize: Int
    package var levels: Int
    package var dither: DitherPattern
    package var fps: Int
    package var saturation: Double
    package var brightness: Double         // the exposure: scales the scene's light before tone mapping
    package var palette: PaletteConfig

    // Image, applied to the scene's light before tone mapping and dithering. The defaults are
    // neutral apart from a light bloom.
    package var contrast: Double
    package var blackPoint: Double
    package var highlights: Double         // highlight rolloff: compresses the brightest light
    package var vignette: Double
    package var bloom: Double              // glow amount; 0 skips the bloom passes entirely
    package var bloomRadius: Double        // fraction of the frame's shorter side
    package var bloomThreshold: Double     // tone-mapped brightness where the glow starts

    /// Image settings for scenes that keep their own, by scene raw value. The flat fields above
    /// always hold the active scene's values, so the renderer never looks here.
    package var sceneImage: [String: ImageSettings]
    /// The shared image settings, parked here while the active scene uses its own.
    package var sharedImage: ImageSettings?

    /// Set a still of the scene as the desktop picture, so the lock and login screens match.
    package var lockScreenStill: Bool
    /// Render that still in smooth full color instead of the wallpaper's dithered pixel look.
    package var lockScreenSmooth: Bool
    /// What the wallpaper does while the system's Reduce motion setting is on.
    package var reduceMotion: ReduceMotion

    // Camera
    /// The active scene's, in degrees above the disk / orbital plane. A scene that doesn't use it
    /// holds `sharedTilt` here.
    package var tilt: Double
    /// Tilts of the other scenes, by scene raw value, where they differ from `sharedTilt`. The active
    /// scene's is only ever in `tilt`, so there's no second copy to go stale.
    package var sceneTilt: [String: Double]
    /// The tilt of every scene without one in `sceneTilt`. A save without this key is from when all
    /// scenes shared `tilt`, and loads with it as this.
    package var sharedTilt: Double
    /// Portrait phone framing (mobile export only). Never set on the saved config, and nil
    /// isn't encoded, so the saved format is unchanged.
    package var phoneFraming: PhoneFraming?

    // Black hole
    package var diskSize: Double           // outer radius
    package var diskSpeed: Double
    package var photonRing: Double

    // Wormhole
    package var throat: Double

    // Star systems
    package var binaryStars: [StarType]
    package var trinaryStars: [StarType]
    package var starOrbitMinutes: Double
    package var starSeparation: Double

    // Galaxy
    package var galaxyType: GalaxyType
    package var galaxyArms: Int
    package var galaxyPitch: Double            // spiral arm pitch angle, degrees
    package var galaxyView: Double             // viewing angle above the disk, degrees
    package var galaxyRotationMinutes: Double  // orbital period at the visible edge (with dark matter)
    package var darkMatter: Bool
    package var galaxySize: Double

    // Star meets black hole (tidal disruption)
    var tdeCycleMinutes: Double        // unused since the scene became a steady stream; kept so the key stays stable
    package var tdeStar: StarType
    package var tdeView: Double
    package var tdeStarSize: Double
    package var tdeStarDistance: Double        // from the hole, Schwarzschild radii
    package var tdeStreamBrightness: Double
    package var tdeDiskColors: TDEDiskColors
    package var tdeJets: Bool
    package var tdeJetColor: RGB

    // Pulsar
    package var pulsarPeriod: Double           // seconds per rotation
    package var pulsarInclination: Double      // magnetic axis vs spin axis, degrees
    package var pulsarAxisTilt: Double         // spin axis leaning toward you, degrees
    package var pulsarBeamWidth: Double        // degrees
    package var pulsarBeamColor: RGB
    package var pulsarNebulaColor: RGB
    package var pulsarNebula: Bool
    package var pulsarFieldLines: Bool             // the magnetic field on/off, drawn in pulsarFieldStyle
    package var pulsarBeams: PulsarBeams
    package var pulsarFieldStyle: PulsarFieldStyle
    package var pulsarRing: Bool                   // dust ring in the spin plane
    package var pulsarFieldColor: RGB
    package var pulsarRingColor: RGB
    package var pulsarBeamIntensity: Double
    package var pulsarFieldIntensity: Double
    package var pulsarRingIntensity: Double
    package var pulsarNebulaIntensity: Double
    package var pulsarBeamTrail: Double            // how far the beams wind back behind the rotation

    // Nebula
    package var nebulaType: NebulaType
    package var nebulaSeed: Int
    package var nebulaFlow: Double
    package var nebulaHa: RGB                       // hydrogen alpha
    package var nebulaOIII: RGB                     // doubly ionized oxygen
    package var nebulaSII: RGB                      // ionized sulfur

    // Planetary nebula
    package var planetarySize: Double
    package var planetaryElongation: Double    // the barrel's length over its width
    package var planetaryView: Double          // angle between its axis and our line of sight, degrees
    package var planetaryKnots: Double
    package var planetaryHalo: Bool
    package var planetaryInnerColor: RGB
    package var planetaryRimColor: RGB
    package var planetaryHaloColor: RGB
    package var planetaryEvents: Frequency

    // Ringed planet
    package var ringedSize: Double
    package var ringedTilt: Double             // how far open the rings are to us, degrees
    package var ringedRoll: Double             // the ring plane's slant across the screen, degrees
    package var ringedSun: Double              // angle between the sun and us, seen from the planet, degrees
    package var ringedSunHeight: Double        // the sun above the ring plane, degrees; below it (the default) we see
                                       // the rings' unlit side, and their shadow falls across the planet
    package var ringedBands: Double            // band scale: below 1 broader, above 1 finer
    package var ringedTurbulence: Double
    package var ringedWind: Double             // how fast the bands drift and shear
    package var ringedRingStyle: RingStyle
    package var ringedRingWidth: Double        // stretches the rings outward from their inner edge
    package var ringedRingDensity: Double
    package var ringedSpokes: Bool
    package var ringedMoonCount: Int
    package var ringedMoonSize: Double
    package var ringedMoonSpeed: Double
    package var ringedBandLight: RGB
    package var ringedBandDark: RGB
    package var ringedRingColor: RGB
    package var ringedEvents: Frequency

    // Aurora from orbit
    package var auroraBrightness: Double
    package var auroraActivity: Double         // how fast the curtains ripple and drift; 1 is the 0.4.5 pace
    package var auroraDistance: Double         // the magnetic pole, degrees of arc ahead of the point below us
    package var auroraOvalSize: Double         // the auroral oval's radius, degrees of arc
    package var auroraGreen: RGB
    package var auroraRed: RGB
    package var auroraFringe: RGB
    package var auroraCityLights: Double
    package var auroraCityColor: RGB
    package var auroraClouds: Double
    package var auroraMoonlight: Double
    package var auroraLightning: Frequency
    package var auroraAltitude: Double         // km
    package var auroraHorizon: Double          // where the top of the limb sits on screen, -1 bottom to 1 top
    package var auroraDrift: Double            // the ground sliding by below, relative to a calm default
    package var auroraSunrise: Double
    package var auroraEvents: Frequency

    // Live Earth
    package var earthDistance: Double          // the camera from Earth's center, Earth radii
    package var earthCenterX: Double           // where Earth's center sits, in screen half-widths
    package var earthCenterY: Double           // and half-heights
    package var earthClouds: Bool              // the latest cloud map (fetched, cached for offline)
    package var earthCloudAmount: Double
    package var earthAurora: Bool              // NOAA's aurora forecast (fetched, cached for offline)
    package var earthAuroraBrightness: Double
    package var earthAuroraSpeed: Double       // how fast the curtains ripple and drift; 1 is the 0.4.5 pace
    package var earthCityLights: Double
    package var earthMoonlight: Double
    package var earthMoonSize: Double          // 1 is true size
    package var earthAtmosphere: Double
    package var earthStars: Double             // the real night sky behind Earth
    package var earthMilkyWay: Double
    package var earthPlanets: Bool             // the real planets where they are
    package var earthPlanetSize: Double        // times their true size; 1 shows them as points of light
    package var earthPlanetLabels: Bool
    package var earthHideSunAtNight: Bool      // don't draw the sun's disk and glare while it's night below
    package var earthMarker: Bool              // a small ring round the chosen place
    package var earthFreezeTime: Bool          // hold the view at earthFrozenTime instead of now
    package var earthFrozenTime: Double             // seconds since 1970 (2026-06-21 00:00 UTC)

    // The place Live Earth keeps in view. Not part of the scene's Reset: it's where you are,
    // not a look.
    package var homeLatitude: Double
    package var homeLongitude: Double
    package var homeFromDevice: Bool           // follow this Mac's location

    // Gas giant storms
    package var gasWind: Double
    package var gasTurbulence: Double
    package var gasStormSize: Double
    package var gasDistance: Double            // from the planet's center, in planet radii
    var gasCenterX: Double             // where the planet's center sits, in screen half-widths
    var gasCenterY: Double             // and half-heights
    package var gasTilt: Double                // spin axis lean, degrees
    package var gasSun: Double                 // degrees round from behind us; higher puts more of it in night
    package var gasMoon: Bool
    package var gasLightning: Frequency
    package var gasZone: RGB
    package var gasBelt: RGB
    package var gasStorm: RGB
    package var gasEvents: Frequency

    // Protoplanetary disk
    package var protoView: Double              // angle between the disk's axis and our line of sight, degrees
    package var protoSlant: Double             // the disk's long axis slant across the screen, degrees
    package var protoSize: Double
    package var protoGaps: Int                 // gaps carved by forming planets, one planet in each
    package var protoGapWidth: Double
    package var protoFlaring: Double           // how fast the disk thickens outward
    package var protoOrbitSpeed: Double
    package var protoJets: Bool
    package var protoLook: ProtoDiskLook
    package var protoDustColor: RGB
    package var protoGasColor: RGB
    package var protoStarColor: RGB
    package var protoJetColor: RGB
    package var protoEvents: Frequency

    // Neutron star merger
    package var mergerCycleMinutes: Double     // one inspiral, merger and kilonova, then a fresh binary
    package var mergerView: Double             // angle between the orbit axis and our line of sight, degrees
    package var mergerBrightness: Double
    package var mergerGlow: Double
    package var mergerWaves: Double            // how strongly the gravitational waves ripple the sky
    package var mergerJet: Bool
    package var mergerStarColor: RGB
    package var mergerHot: RGB
    package var mergerCool: RGB

    // Black hole merger (the defaults are GW150914; see `Detection` in crates/core/src/catalog.rs)
    package var bbhModel: BlackHoleMergerModel
    package var bbhMassRatio: Double           // lighter over heavier
    package var bbhSpin: Double                // the remnant's spin, 0 to 1
    package var bbhPrecession: Double          // how far tilted spins make the orbit wobble
    package var bbhView: Double                // angle between the orbit axis and our line of sight, degrees
    package var bbhCycleMinutes: Double
    package var bbhSpeed: Double               // the scene's own speed, the cycle included
    package var bbhRingdown: Double            // how many times slower the last moments and ringdown play
    package var bbhWaves: Double               // how strongly the gravitational waves ripple the sky
    package var bbhLensing: Double             // how strongly each hole bends the light behind it
    package var bbhGalaxy: Bool                // a galaxy far behind the pair, lensed into a ring
    package var bbhEccentric: Bool             // plunge on an eccentric orbit instead of rounding out
    package var bbhKick: Double                // scales the remnant's recoil
    package var bbhChain: Bool                 // each remnant becomes the heavy partner of the next merger
    package var bbhTrace: Bool                 // the strain signal drawn along the bottom
    package var bbhRingColor: RGB
    package var bbhHot: RGB
    package var bbhCool: RGB

    // Dyson swarm
    package var dysonStar: StarType
    package var dysonDensity: Double           // 0 a few sparse rings, 1 nearly closed
    package var dysonRings: Int
    package var dysonOrbitSpeed: Double
    package var dysonGlint: Double
    package var dysonPanelA: RGB
    package var dysonPanelB: RGB
    package var dysonHeat: RGB
    package var dysonEvents: Frequency

    // Rogue planet
    package var rogueSize: Double              // planet radius, relative to the default framing
    package var rogueCenterX: Double           // where the planet's center sits, in screen half-widths
    package var rogueCenterY: Double           // and half-heights
    package var rogueSpin: Double              // how fast it turns
    package var rogueAurora: Double
    package var rogueAuroraLow: RGB
    package var rogueAuroraHigh: RGB
    package var rogueRift: Double              // geothermal glow in the rifts
    package var rogueRiftColor: RGB
    package var rogueMilkyWay: Double
    package var rogueMoon: Bool
    package var rogueEvents: Frequency

    // Eclipse
    package var eclipseCycleMinutes: Double    // one full pass of the occluder across the sun
    package var eclipseCoronaSize: Double
    package var eclipseCoronaBrightness: Double
    package var eclipseProminences: Double
    package var eclipseMotion: EclipseMotion
    package var eclipseLandscape: Bool
    package var eclipseWorld: EclipseWorld
    package var eclipseSkyBody: EclipseSkyBody
    package var eclipsePlanetSize: Double
    package var eclipsePlanetX: Double         // the body's center, in screen half-widths
    package var eclipsePlanetY: Double         // and half-heights
    package var eclipseAtmosphere: Bool
    package var eclipseAirColor: RGB                    // the sky's scattering color
    package var eclipseAirDensity: Double
    package var eclipseAirHaze: Double
    package var eclipseClouds: Double
    package var eclipseCoronaColor: RGB
    package var eclipseProminenceColor: RGB
    package var eclipseGroundColor: RGB
    package var eclipsePlanetColor: RGB
    package var eclipseEvents: Frequency

    // Comet
    package var cometTailLength: Double
    package var cometActivity: Double
    package var cometIonColor: RGB
    package var cometDustColor: RGB
    package var cometEvents: Frequency

    // Star close-up
    package var closeStar: StarType
    package var starSpots: Double
    package var starFlares: Frequency
    package var starRotation: Double
    package var starZoom: Double               // 1 = the limb close-up; about 0.45 shows the whole disk
    package var starCenterX: Double            // disk center, fraction of the half screen width
    package var starLimbY: Double              // top of the disk, fraction of the half screen height

    // Quasar
    package var quasarView: Double             // angle between the jet axis and our line of sight, degrees
    package var quasarJetAngle: Double         // the jets' direction on screen, degrees above horizontal
    package var quasarJetLength: Double
    package var quasarJetBrightness: Double
    package var quasarKnotSpeed: Double
    package var quasarGalaxy: Double           // host galaxy brightness; 0 hides it
    package var quasarJetColor: RGB
    package var quasarLobeColor: RGB
    package var quasarEvents: Frequency

    // Sky
    package var starDensity: Double
    package var nebula: Double
    package var galaxies: Bool
    package var milkyWay: Bool
    package var skySeed: Int                   // 0 is the original sky; any other value turns it to a new one

    // Planets
    package var planetCount: Int
    package var planetSize: Double
    package var planetOrbitMinutes: Double
    package var planetSeed: Int
    package var planetRings: Bool              // some giants get rings (around the black hole and wormhole)

    // Events
    package var twinkles: Frequency
    package var twinkleBrightness: Double      // how much a twinkling star brightens
    package var twinkleSpeed: Double           // how fast twinkles come and go, and how fast they flicker
    package var pulsars: Bool
    package var supernovae: Frequency
    package var comets: Frequency
    package var wormholeEvents: Frequency

    static let starZoomRange = 0.4...4.0
    package static let defaultTilt = 6.3

    /// Camera elevation for the current scene; the galaxy and tidal disruption have their own, and
    /// scenes that don't offer a tilt stay at the default (the core's `camera_tilt`). The default
    /// too if the core couldn't read the config, when the default look is drawn.
    package var cameraTilt: Double {
        CoreConfig.cameraTilt(self, fallback: Self.defaultTilt)
    }

    /// Anything that changes the precomputed ray lookups; other changes apply on the next frame.
    /// Settings only one scene's bake reads are left at a fixed value for the other scenes, so
    /// changing them doesn't re-trace a scene that ignores them. The sky pass runs for every
    /// scene, and the pixel size sets the bake's resolution.
    package struct BakeKey: Equatable {
        package var scene: SceneKind, tilt: Double, diskSize: Double, throat: Double
        package var starDensity: Double, galaxies: Bool, milkyWay: Bool, skySeed: Int, pixelSize: Int
        var nebulaType: NebulaType, nebulaSeed: Int
        var tdeStar: SIMD2<Double>          // star radius and distance (tidal disruption only)
        package var phoneFraming: PhoneFraming?
    }

    package var bakeKey: BakeKey {
        BakeKey(scene: scene, tilt: cameraTilt,
                diskSize: scene == .blackHole ? diskSize : 0,     // the tidal disruption bakes a fixed disk
                throat: scene == .wormhole ? throat : 0,
                starDensity: starDensity, galaxies: galaxies, milkyWay: milkyWay, skySeed: skySeed, pixelSize: pixelSize,
                nebulaType: scene == .nebula ? nebulaType : .pillars, nebulaSeed: scene == .nebula ? nebulaSeed : 0,
                tdeStar: scene == .tidalDisruption ? SIMD2(tdeStar.radius * tdeStarSize, tdeStarDistance) : .zero,
                phoneFraming: phoneFraming)
    }

    /// Loads a save through the core's saved-config loader (`WallpaperConfig::decode`): keys
    /// missing from older saves fall back to defaults, and so does any single key that no longer
    /// decodes, old colors and the old shared tilt are carried over, and values the renderer
    /// would choke on are clamped. Only for saves: its migrations would rewrite a color held in
    /// memory that happens to equal an old saved one. The core writes only the keys it knows, so a
    /// key only this model has would fail the decode below and every save would load as defaults;
    /// `--check-core` (CI) fails on any such key.
    package static func decode(_ data: Data) -> WallpaperConfig? {
        Core.normalized(data).flatMap { try? JSONDecoder().decode(WallpaperConfig.self, from: $0) }
    }

    /// The same loader for a config held in memory with some values changed (the command line's
    /// `set`): lenient and clamped, but colors are kept as given (`WallpaperConfig::decode_live`).
    package static func decodeLive(_ data: Data) -> WallpaperConfig? {
        Core.normalizedLive(data).flatMap { try? JSONDecoder().decode(WallpaperConfig.self, from: $0) }
    }
}

extension WallpaperConfig {
    package static let pixelSizes = [1, 2, 3, 4, 6, 8]
    static let exposureRange = 0.3...3.0
    static let contrastRange = 0.5...2.0
    static let blackPointRange = 0.0...0.3
    static let bloomRange = 0.0...3.0
    static let bloomRadiusRange = 0.005...0.12

    /// The image controls Reset Image puts back, with the saturation.
    static let imageKeys: [WritableKeyPath<WallpaperConfig, Double>] = [
        \.brightness, \.contrast, \.blackPoint, \.highlights, \.vignette, \.bloom, \.bloomRadius, \.bloomThreshold,
    ]

    static let latitudeRange = -90.0...90.0
    package static func keptLatitude(_ x: Double) -> Double { min(max(x, latitudeRange.lowerBound), latitudeRange.upperBound) }
    /// Wrapped, because going around keeps the same place (200 is -160, on maps numbered 0 to 360)
    /// and clamping would move it. Adding 0 turns -0 into 0.
    package static func keptLongitude(_ x: Double) -> Double { abs(x) <= 180 ? x : x.remainder(dividingBy: 360) + 0 }

    /// Puts the image controls back to their neutral defaults.
    package mutating func resetImage() {
        let d = WallpaperConfig()
        for kp in Self.imageKeys { self[keyPath: kp] = d[keyPath: kp] }
        saturation = d.saturation
    }
}
