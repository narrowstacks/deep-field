import Foundation

struct WallpaperConfig: Codable, Equatable {
    /// The default settings, which the core holds (`WallpaperConfig::default` in
    /// core/src/config.rs), with the colors tuned in shader light already turned into picks.
    init() { self = Self.defaults }

    /// Read once. The default has no scene image settings, so decoding it never asks for
    /// `WallpaperConfig()` (as `ImageSettings`' decode does) while this is being made.
    private static let defaults: WallpaperConfig = {
        guard let c = try? JSONDecoder().decode(WallpaperConfig.self, from: Core.defaultConfig()) else {
            fatalError("the core's default config doesn't decode")   // --check-core guards the keys
        }
        return c
    }()

    /// Switching scenes also swaps in that scene's tilt, and its own image settings if it has them.
    var scene: SceneKind {
        didSet {
            guard scene != oldValue else { return }
            swapImage(leaving: oldValue)
            swapTilt(leaving: oldValue)
        }
    }

    // Look
    var pixelSize: Int
    var levels: Int
    var dither: DitherPattern
    var fps: Int
    var saturation: Double
    var brightness: Double         // the exposure: scales the scene's light before tone mapping
    var palette: PaletteConfig

    // Image, applied to the scene's light before tone mapping and dithering. The defaults are
    // neutral apart from a light bloom.
    var contrast: Double
    var blackPoint: Double
    var highlights: Double         // highlight rolloff: compresses the brightest light
    var vignette: Double
    var bloom: Double              // glow amount; 0 skips the bloom passes entirely
    var bloomRadius: Double        // fraction of the frame's shorter side
    var bloomThreshold: Double     // tone-mapped brightness where the glow starts

    /// Image settings for scenes that keep their own, by scene raw value. The flat fields above
    /// always hold the active scene's values, so the renderer never looks here.
    var sceneImage: [String: ImageSettings]
    /// The shared image settings, parked here while the active scene uses its own.
    var sharedImage: ImageSettings?

    /// Set a still of the scene as the desktop picture, so the lock and login screens match.
    var lockScreenStill: Bool
    /// Render that still in smooth full color instead of the wallpaper's dithered pixel look.
    var lockScreenSmooth: Bool

    // Camera
    /// The active scene's, in degrees above the disk / orbital plane. A scene that doesn't use it
    /// holds `sharedTilt` here.
    var tilt: Double
    /// Tilts of the other scenes, by scene raw value, where they differ from `sharedTilt`. The active
    /// scene's is only ever in `tilt`, so there's no second copy to go stale.
    var sceneTilt: [String: Double]
    /// The tilt of every scene without one in `sceneTilt`. A save without this key is from when all
    /// scenes shared `tilt`, and loads with it as this.
    var sharedTilt: Double
    /// Portrait phone framing (mobile export only). Never set on the saved config, and nil
    /// isn't encoded, so the saved format is unchanged.
    var phoneFraming: PhoneFraming?

    // Black hole
    var diskSize: Double           // outer radius
    var diskSpeed: Double
    var photonRing: Double

    // Wormhole
    var throat: Double

    // Star systems
    var binaryStars: [StarType]
    var trinaryStars: [StarType]
    var starOrbitMinutes: Double
    var starSeparation: Double

    // Galaxy
    var galaxyType: GalaxyType
    var galaxyArms: Int
    var galaxyPitch: Double            // spiral arm pitch angle, degrees
    var galaxyView: Double             // viewing angle above the disk, degrees
    var galaxyRotationMinutes: Double  // orbital period at the visible edge (with dark matter)
    var darkMatter: Bool
    var galaxySize: Double

    // Star meets black hole (tidal disruption)
    var tdeCycleMinutes: Double        // unused since the scene became a steady stream; kept so the key stays stable
    var tdeStar: StarType
    var tdeView: Double
    var tdeStarSize: Double
    var tdeStarDistance: Double        // from the hole, Schwarzschild radii
    var tdeStreamBrightness: Double
    var tdeDiskColors: TDEDiskColors
    var tdeJets: Bool
    var tdeJetColor: RGB

    // Pulsar
    var pulsarPeriod: Double           // seconds per rotation
    var pulsarInclination: Double      // magnetic axis vs spin axis, degrees
    var pulsarAxisTilt: Double         // spin axis leaning toward you, degrees
    var pulsarBeamWidth: Double        // degrees
    var pulsarBeamColor: RGB
    var pulsarNebulaColor: RGB
    var pulsarNebula: Bool
    var pulsarFieldLines: Bool             // the magnetic field on/off, drawn in pulsarFieldStyle
    var pulsarBeams: PulsarBeams
    var pulsarFieldStyle: PulsarFieldStyle
    var pulsarRing: Bool                   // dust ring in the spin plane
    var pulsarFieldColor: RGB
    var pulsarRingColor: RGB
    var pulsarBeamIntensity: Double
    var pulsarFieldIntensity: Double
    var pulsarRingIntensity: Double
    var pulsarNebulaIntensity: Double
    var pulsarBeamTrail: Double            // how far the beams wind back behind the rotation

    // Nebula
    var nebulaType: NebulaType
    var nebulaSeed: Int
    var nebulaFlow: Double
    var nebulaHa: RGB                       // hydrogen alpha
    var nebulaOIII: RGB                     // doubly ionized oxygen
    var nebulaSII: RGB                      // ionized sulfur

    // Planetary nebula
    var planetarySize: Double
    var planetaryElongation: Double    // the barrel's length over its width
    var planetaryView: Double          // angle between its axis and our line of sight, degrees
    var planetaryKnots: Double
    var planetaryHalo: Bool
    var planetaryInnerColor: RGB
    var planetaryRimColor: RGB
    var planetaryHaloColor: RGB
    var planetaryEvents: Frequency

    // Ringed planet
    var ringedSize: Double
    var ringedTilt: Double             // how far open the rings are to us, degrees
    var ringedRoll: Double             // the ring plane's slant across the screen, degrees
    var ringedSun: Double              // angle between the sun and us, seen from the planet, degrees
    var ringedSunHeight: Double        // the sun above the ring plane, degrees; below it (the default) we see
                                       // the rings' unlit side, and their shadow falls across the planet
    var ringedBands: Double            // band scale: below 1 broader, above 1 finer
    var ringedTurbulence: Double
    var ringedWind: Double             // how fast the bands drift and shear
    var ringedRingStyle: RingStyle
    var ringedRingWidth: Double        // stretches the rings outward from their inner edge
    var ringedRingDensity: Double
    var ringedSpokes: Bool
    var ringedMoonCount: Int
    var ringedMoonSize: Double
    var ringedMoonSpeed: Double
    var ringedBandLight: RGB
    var ringedBandDark: RGB
    var ringedRingColor: RGB
    var ringedEvents: Frequency

    // Aurora from orbit
    var auroraBrightness: Double
    var auroraActivity: Double         // how fast the curtains ripple and drift; 1 is the 0.4.5 pace
    var auroraDistance: Double         // the magnetic pole, degrees of arc ahead of the point below us
    var auroraOvalSize: Double         // the auroral oval's radius, degrees of arc
    var auroraGreen: RGB
    var auroraRed: RGB
    var auroraFringe: RGB
    var auroraCityLights: Double
    var auroraCityColor: RGB
    var auroraClouds: Double
    var auroraMoonlight: Double
    var auroraLightning: Frequency
    var auroraAltitude: Double         // km
    var auroraHorizon: Double          // where the top of the limb sits on screen, -1 bottom to 1 top
    var auroraDrift: Double            // the ground sliding by below, relative to a calm default
    var auroraSunrise: Double
    var auroraEvents: Frequency

    // Live Earth
    var earthDistance: Double          // the camera from Earth's center, Earth radii
    var earthCenterX: Double           // where Earth's center sits, in screen half-widths
    var earthCenterY: Double           // and half-heights
    var earthClouds: Bool              // the latest cloud map (fetched, cached for offline)
    var earthCloudAmount: Double
    var earthAurora: Bool              // NOAA's aurora forecast (fetched, cached for offline)
    var earthAuroraBrightness: Double
    var earthAuroraSpeed: Double       // how fast the curtains ripple and drift; 1 is the 0.4.5 pace
    var earthCityLights: Double
    var earthMoonlight: Double
    var earthMoonSize: Double          // 1 is true size
    var earthAtmosphere: Double
    var earthStars: Double             // the real night sky behind Earth
    var earthMilkyWay: Double
    var earthPlanets: Bool             // the real planets where they are
    var earthPlanetSize: Double        // times their true size; 1 shows them as points of light
    var earthPlanetLabels: Bool
    var earthHideSunAtNight: Bool      // don't draw the sun's disk and glare while it's night below
    var earthMarker: Bool              // a small ring round the chosen place
    var earthFreezeTime: Bool          // hold the view at earthFrozenTime instead of now
    var earthFrozenTime: Double             // seconds since 1970 (2026-06-21 00:00 UTC)

    // The place Live Earth keeps in view. Not part of the scene's Reset: it's where you are,
    // not a look.
    var homeLatitude: Double
    var homeLongitude: Double
    var homeFromDevice: Bool           // follow this Mac's location

    // Gas giant storms
    var gasWind: Double
    var gasTurbulence: Double
    var gasStormSize: Double
    var gasDistance: Double            // from the planet's center, in planet radii
    var gasCenterX: Double             // where the planet's center sits, in screen half-widths
    var gasCenterY: Double             // and half-heights
    var gasTilt: Double                // spin axis lean, degrees
    var gasSun: Double                 // degrees round from behind us; higher puts more of it in night
    var gasMoon: Bool
    var gasLightning: Frequency
    var gasZone: RGB
    var gasBelt: RGB
    var gasStorm: RGB
    var gasEvents: Frequency

    // Protoplanetary disk
    var protoView: Double              // angle between the disk's axis and our line of sight, degrees
    var protoSlant: Double             // the disk's long axis slant across the screen, degrees
    var protoSize: Double
    var protoGaps: Int                 // gaps carved by forming planets, one planet in each
    var protoGapWidth: Double
    var protoFlaring: Double           // how fast the disk thickens outward
    var protoOrbitSpeed: Double
    var protoJets: Bool
    var protoLook: ProtoDiskLook
    var protoDustColor: RGB
    var protoGasColor: RGB
    var protoStarColor: RGB
    var protoJetColor: RGB
    var protoEvents: Frequency

    // Neutron star merger
    var mergerCycleMinutes: Double     // one inspiral, merger and kilonova, then a fresh binary
    var mergerView: Double             // angle between the orbit axis and our line of sight, degrees
    var mergerBrightness: Double
    var mergerGlow: Double
    var mergerWaves: Double            // how strongly the gravitational waves ripple the sky
    var mergerJet: Bool
    var mergerStarColor: RGB
    var mergerHot: RGB
    var mergerCool: RGB

    // Black hole merger (the defaults are GW150914; see BlackHoleDetection)
    var bbhModel: BlackHoleMergerModel
    var bbhMassRatio: Double           // lighter over heavier
    var bbhSpin: Double                // the remnant's spin, 0 to 1
    var bbhPrecession: Double          // how far tilted spins make the orbit wobble
    var bbhView: Double                // angle between the orbit axis and our line of sight, degrees
    var bbhCycleMinutes: Double
    var bbhSpeed: Double               // the scene's own speed, the cycle included
    var bbhRingdown: Double            // how many times slower the last moments and ringdown play
    var bbhWaves: Double               // how strongly the gravitational waves ripple the sky
    var bbhLensing: Double             // how strongly each hole bends the light behind it
    var bbhGalaxy: Bool                // a galaxy far behind the pair, lensed into a ring
    var bbhEccentric: Bool             // plunge on an eccentric orbit instead of rounding out
    var bbhKick: Double                // scales the remnant's recoil
    var bbhChain: Bool                 // each remnant becomes the heavy partner of the next merger
    var bbhTrace: Bool                 // the strain signal drawn along the bottom
    var bbhRingColor: RGB
    var bbhHot: RGB
    var bbhCool: RGB

    // Dyson swarm
    var dysonStar: StarType
    var dysonDensity: Double           // 0 a few sparse rings, 1 nearly closed
    var dysonRings: Int
    var dysonOrbitSpeed: Double
    var dysonGlint: Double
    var dysonPanelA: RGB
    var dysonPanelB: RGB
    var dysonHeat: RGB
    var dysonEvents: Frequency

    // Rogue planet
    var rogueSize: Double              // planet radius, relative to the default framing
    var rogueCenterX: Double           // where the planet's center sits, in screen half-widths
    var rogueCenterY: Double           // and half-heights
    var rogueSpin: Double              // how fast it turns
    var rogueAurora: Double
    var rogueAuroraLow: RGB
    var rogueAuroraHigh: RGB
    var rogueRift: Double              // geothermal glow in the rifts
    var rogueRiftColor: RGB
    var rogueMilkyWay: Double
    var rogueMoon: Bool
    var rogueEvents: Frequency

    // Eclipse
    var eclipseCycleMinutes: Double    // one full pass of the occluder across the sun
    var eclipseCoronaSize: Double
    var eclipseCoronaBrightness: Double
    var eclipseProminences: Double
    var eclipseMotion: EclipseMotion
    var eclipseLandscape: Bool
    var eclipseWorld: EclipseWorld
    var eclipseSkyBody: EclipseSkyBody
    var eclipsePlanetSize: Double
    var eclipsePlanetX: Double         // the body's center, in screen half-widths
    var eclipsePlanetY: Double         // and half-heights
    var eclipseAtmosphere: Bool
    var eclipseAirColor: RGB                    // the sky's scattering color
    var eclipseAirDensity: Double
    var eclipseAirHaze: Double
    var eclipseClouds: Double
    var eclipseCoronaColor: RGB
    var eclipseProminenceColor: RGB
    var eclipseGroundColor: RGB
    var eclipsePlanetColor: RGB
    var eclipseEvents: Frequency

    // Comet
    var cometTailLength: Double
    var cometActivity: Double
    var cometIonColor: RGB
    var cometDustColor: RGB
    var cometEvents: Frequency

    // Star close-up
    var closeStar: StarType
    var starSpots: Double
    var starFlares: Frequency
    var starRotation: Double
    var starZoom: Double               // 1 = the limb close-up; about 0.45 shows the whole disk
    var starCenterX: Double            // disk center, fraction of the half screen width
    var starLimbY: Double              // top of the disk, fraction of the half screen height

    // Quasar
    var quasarView: Double             // angle between the jet axis and our line of sight, degrees
    var quasarJetAngle: Double         // the jets' direction on screen, degrees above horizontal
    var quasarJetLength: Double
    var quasarJetBrightness: Double
    var quasarKnotSpeed: Double
    var quasarGalaxy: Double           // host galaxy brightness; 0 hides it
    var quasarJetColor: RGB
    var quasarLobeColor: RGB
    var quasarEvents: Frequency

    // Sky
    var starDensity: Double
    var nebula: Double
    var galaxies: Bool
    var milkyWay: Bool
    var skySeed: Int                   // 0 is the original sky; any other value turns it to a new one

    // Planets
    var planetCount: Int
    var planetSize: Double
    var planetOrbitMinutes: Double
    var planetSeed: Int
    var planetRings: Bool              // some giants get rings (around the black hole and wormhole)

    // Events
    var twinkles: Frequency
    var twinkleBrightness: Double      // how much a twinkling star brightens
    var twinkleSpeed: Double           // how fast twinkles come and go, and how fast they flicker
    var pulsars: Bool
    var supernovae: Frequency
    var comets: Frequency
    var wormholeEvents: Frequency

    static let starZoomRange = 0.4...4.0
    static let defaultTilt = 6.3

    /// Camera elevation for the current scene; the galaxy and tidal disruption have their own, and
    /// scenes that don't offer a tilt stay at the default.
    var cameraTilt: Double {
        switch scene {
        case .galaxy: galaxyView
        case .tidalDisruption: tdeView
        default: scene.hasTilt ? tilt : Self.defaultTilt
        }
    }

    /// Anything that changes the precomputed ray lookups; other changes apply on the next frame.
    /// Settings only one scene's bake reads are left at a fixed value for the other scenes, so
    /// changing them doesn't re-trace a scene that ignores them. The sky pass runs for every
    /// scene, and the pixel size sets the bake's resolution.
    struct BakeKey: Equatable {
        var scene: SceneKind, tilt: Double, diskSize: Double, throat: Double
        var starDensity: Double, galaxies: Bool, milkyWay: Bool, skySeed: Int, pixelSize: Int
        var nebulaType: NebulaType, nebulaSeed: Int
        var tdeStar: SIMD2<Double>          // star radius and distance (tidal disruption only)
        var phoneFraming: PhoneFraming?
    }

    var bakeKey: BakeKey {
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
    static func decode(_ data: Data) -> WallpaperConfig? {
        Core.normalized(data).flatMap { try? JSONDecoder().decode(WallpaperConfig.self, from: $0) }
    }

    /// The same loader for a config held in memory with some values changed (the command line's
    /// `set`): lenient and clamped, but colors are kept as given (`WallpaperConfig::decode_live`).
    static func decodeLive(_ data: Data) -> WallpaperConfig? {
        Core.normalizedLive(data).flatMap { try? JSONDecoder().decode(WallpaperConfig.self, from: $0) }
    }
}

extension WallpaperConfig {
    static let pixelSizes = [1, 2, 3, 4, 6, 8]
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
    static func keptLatitude(_ x: Double) -> Double { min(max(x, latitudeRange.lowerBound), latitudeRange.upperBound) }
    /// Wrapped, because going around keeps the same place (200 is -160, on maps numbered 0 to 360)
    /// and clamping would move it. Adding 0 turns -0 into 0.
    static func keptLongitude(_ x: Double) -> Double { abs(x) <= 180 ? x : x.remainder(dividingBy: 360) + 0 }

    /// Puts the image controls back to their neutral defaults.
    mutating func resetImage() {
        let d = WallpaperConfig()
        for kp in Self.imageKeys { self[keyPath: kp] = d[keyPath: kp] }
        saturation = d.saturation
    }
}
