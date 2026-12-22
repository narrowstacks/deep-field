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

    // BEGIN generated fields: edit crates/core/src/config.rs, then run scripts/generate-config-fields.py
    // Look
    package var pixelSize: Int
    package var levels: Int
    package var dither: DitherPattern
    package var fps: Int
    package var saturation: Double
    /// the exposure: scales the scene's light before tone mapping
    package var brightness: Double
    package var palette: PaletteConfig

    // Image, applied to the scene's light before tone mapping and dithering. The defaults are
    // neutral apart from a light bloom.
    package var contrast: Double
    package var blackPoint: Double
    /// highlight rolloff: compresses the brightest light
    package var highlights: Double
    package var vignette: Double
    /// glow amount; 0 skips the bloom passes entirely
    package var bloom: Double
    /// fraction of the frame's shorter side
    package var bloomRadius: Double
    /// tone-mapped brightness where the glow starts
    package var bloomThreshold: Double

    /// Image settings for scenes that keep their own, by scene raw value. The flat fields above
    /// always hold the active scene's values, so the renderer never looks here.
    package var sceneImage: [String: ImageSettings]
    /// The shared image settings, parked here while the active scene uses its own.
    package var sharedImage: ImageSettings?

    /// Set a still of the scene as the desktop picture, so the lock and login screens match.
    package var lockScreenStill: Bool
    /// Render that still in smooth full color instead of the wallpaper's dithered pixel look.
    package var lockScreenSmooth: Bool
    /// What the wallpaper does while the system's Reduce motion setting is on (the core's
    /// `motion::effective`).
    package var reduceMotion: ReduceMotion

    // Camera
    /// The active scene's, in degrees above the disk / orbital plane. A scene that doesn't use it
    /// holds `sharedTilt` here.
    package var tilt: Double
    /// Tilts of the other scenes, by scene raw value, where they differ from `sharedTilt`. The
    /// active scene's is only ever in `tilt`, so there's no second copy to go stale.
    package var sceneTilt: [String: Double]
    /// The tilt of every scene without one in `sceneTilt`. A save without this key is from when
    /// all scenes shared `tilt`, and loads with it as this.
    package var sharedTilt: Double
    /// Portrait phone framing (mobile export only). Never set on the saved config, and an empty one
    /// isn't saved, so the saved format is unchanged.
    package var phoneFraming: PhoneFraming?

    // Black hole
    /// outer radius
    package var diskSize: Double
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
    /// spiral arm pitch angle, degrees
    package var galaxyPitch: Double
    /// viewing angle above the disk, degrees
    package var galaxyView: Double
    /// orbital period at the visible edge (with dark matter)
    package var galaxyRotationMinutes: Double
    package var darkMatter: Bool
    package var galaxySize: Double

    // Star meets black hole (tidal disruption)
    /// unused since the scene became a steady stream; kept so the key stays stable
    var tdeCycleMinutes: Double
    package var tdeStar: StarType
    package var tdeView: Double
    package var tdeStarSize: Double
    /// from the hole, Schwarzschild radii
    package var tdeStarDistance: Double
    package var tdeStreamBrightness: Double
    package var tdeDiskColors: TDEDiskColors
    package var tdeJets: Bool
    package var tdeJetColor: RGB

    // Pulsar
    /// seconds per rotation
    package var pulsarPeriod: Double
    /// magnetic axis vs spin axis, degrees
    package var pulsarInclination: Double
    /// spin axis leaning toward you, degrees
    package var pulsarAxisTilt: Double
    /// degrees
    package var pulsarBeamWidth: Double
    package var pulsarBeamColor: RGB
    package var pulsarNebulaColor: RGB
    package var pulsarNebula: Bool
    /// the magnetic field on/off, drawn in `pulsarFieldStyle`
    package var pulsarFieldLines: Bool
    package var pulsarBeams: PulsarBeams
    package var pulsarFieldStyle: PulsarFieldStyle
    /// dust ring in the spin plane
    package var pulsarRing: Bool
    package var pulsarFieldColor: RGB
    package var pulsarRingColor: RGB
    package var pulsarBeamIntensity: Double
    package var pulsarFieldIntensity: Double
    package var pulsarRingIntensity: Double
    package var pulsarNebulaIntensity: Double
    /// how far the beams wind back behind the rotation
    package var pulsarBeamTrail: Double

    // Nebula
    package var nebulaType: NebulaType
    package var nebulaSeed: Int
    package var nebulaFlow: Double
    /// hydrogen alpha
    package var nebulaHa: RGB
    /// doubly ionized oxygen
    package var nebulaOIII: RGB
    /// ionized sulfur
    package var nebulaSII: RGB

    // Planetary nebula
    package var planetarySize: Double
    /// the barrel's length over its width
    package var planetaryElongation: Double
    /// angle between its axis and our line of sight, degrees
    package var planetaryView: Double
    package var planetaryKnots: Double
    package var planetaryHalo: Bool
    package var planetaryInnerColor: RGB
    package var planetaryRimColor: RGB
    package var planetaryHaloColor: RGB
    package var planetaryEvents: Frequency

    // Ringed planet
    package var ringedSize: Double
    /// how far open the rings are to us, degrees
    package var ringedTilt: Double
    /// the ring plane's slant across the screen, degrees
    package var ringedRoll: Double
    /// angle between the sun and us, seen from the planet, degrees
    package var ringedSun: Double
    /// the sun above the ring plane, degrees; below it (the default) we see the rings' unlit side,
    /// and their shadow falls across the planet
    package var ringedSunHeight: Double
    /// band scale: below 1 broader, above 1 finer
    package var ringedBands: Double
    package var ringedTurbulence: Double
    /// how fast the bands drift and shear
    package var ringedWind: Double
    package var ringedRingStyle: RingStyle
    /// stretches the rings outward from their inner edge
    package var ringedRingWidth: Double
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
    /// how fast the curtains ripple and drift; 1 is the 0.4.5 pace
    package var auroraActivity: Double
    /// the magnetic pole, degrees of arc ahead of the point below us
    package var auroraDistance: Double
    /// the auroral oval's radius, degrees of arc
    package var auroraOvalSize: Double
    package var auroraGreen: RGB
    package var auroraRed: RGB
    package var auroraFringe: RGB
    package var auroraCityLights: Double
    package var auroraCityColor: RGB
    package var auroraClouds: Double
    package var auroraMoonlight: Double
    package var auroraLightning: Frequency
    /// km
    package var auroraAltitude: Double
    /// where the top of the limb sits on screen, -1 bottom to 1 top
    package var auroraHorizon: Double
    /// the ground sliding by below, relative to a calm default
    package var auroraDrift: Double
    package var auroraSunrise: Double
    package var auroraEvents: Frequency

    // Live Earth
    /// the camera from Earth's center, Earth radii
    package var earthDistance: Double
    /// where Earth's center sits, in screen half-widths
    package var earthCenterX: Double
    /// and half-heights
    package var earthCenterY: Double
    /// the latest cloud map (fetched, cached for offline)
    package var earthClouds: Bool
    package var earthCloudAmount: Double
    /// NOAA's aurora forecast (fetched, cached for offline)
    package var earthAurora: Bool
    package var earthAuroraBrightness: Double
    /// how fast the curtains ripple and drift; 1 is the 0.4.5 pace
    package var earthAuroraSpeed: Double
    package var earthCityLights: Double
    package var earthMoonlight: Double
    /// 1 is true size
    package var earthMoonSize: Double
    package var earthAtmosphere: Double
    /// the real night sky behind Earth
    package var earthStars: Double
    package var earthMilkyWay: Double
    /// the real planets where they are
    package var earthPlanets: Bool
    /// times their true size; 1 shows them as points of light
    package var earthPlanetSize: Double
    package var earthPlanetLabels: Bool
    /// don't draw the sun's disk and glare while it's night below
    package var earthHideSunAtNight: Bool
    /// a small ring round the chosen place
    package var earthMarker: Bool
    /// hold the view at `earthFrozenTime` instead of now
    package var earthFreezeTime: Bool
    /// seconds since 1970 (2026-06-21 00:00 UTC)
    package var earthFrozenTime: Double

    // The place Live Earth keeps in view. Not part of the scene's Reset: it's where you are,
    // not a look.
    package var homeLatitude: Double
    package var homeLongitude: Double
    /// follow this Mac's location
    package var homeFromDevice: Bool

    // Earth from the Moon, which shares Live Earth's Earth settings
    /// how much closer than the default framing, which fits Earth and the horizon
    package var moonViewZoom: Double
    /// where Earth sits across the screen, in half-widths
    package var moonViewEarthX: Double
    /// how brightly Earth lights the ground, most of all while the sun is down
    package var moonViewEarthshine: Double

    // Live Moon, which shares Live Earth's star, planet and time settings
    /// the Moon's height on screen, 1 for three quarters of it
    package var liveMoonSize: Double
    /// where the Moon sits across the screen, in half-widths
    package var liveMoonX: Double
    /// south up, as from the southern hemisphere, not north up
    package var liveMoonSouthern: Bool
    /// how brightly Earth lights the Moon's night side
    package var liveMoonEarthshine: Double
    /// how strongly the mountains and craters show, most of all near the line between day and night
    package var liveMoonRelief: Double

    // Gas giant storms
    package var gasWind: Double
    package var gasTurbulence: Double
    package var gasStormSize: Double
    /// from the planet's center, in planet radii
    package var gasDistance: Double
    /// where the planet's center sits, in screen half-widths
    var gasCenterX: Double
    /// and half-heights
    var gasCenterY: Double
    /// spin axis lean, degrees
    package var gasTilt: Double
    /// degrees round from behind us; higher puts more of the planet in night
    package var gasSun: Double
    package var gasMoon: Bool
    package var gasLightning: Frequency
    package var gasZone: RGB
    package var gasBelt: RGB
    package var gasStorm: RGB
    package var gasEvents: Frequency

    // Protoplanetary disk
    /// angle between the disk's axis and our line of sight, degrees
    package var protoView: Double
    /// the disk's long axis slant across the screen, degrees
    package var protoSlant: Double
    package var protoSize: Double
    /// gaps carved by forming planets, one planet in each
    package var protoGaps: Int
    package var protoGapWidth: Double
    /// how fast the disk thickens outward
    package var protoFlaring: Double
    package var protoOrbitSpeed: Double
    package var protoJets: Bool
    package var protoLook: ProtoDiskLook
    package var protoDustColor: RGB
    package var protoGasColor: RGB
    package var protoStarColor: RGB
    package var protoJetColor: RGB
    package var protoEvents: Frequency

    // Neutron star merger
    /// one inspiral, merger and kilonova, then a fresh binary
    package var mergerCycleMinutes: Double
    /// angle between the orbit axis and our line of sight, degrees
    package var mergerView: Double
    package var mergerBrightness: Double
    package var mergerGlow: Double
    /// how strongly the gravitational waves ripple the sky
    package var mergerWaves: Double
    package var mergerJet: Bool
    package var mergerStarColor: RGB
    package var mergerHot: RGB
    package var mergerCool: RGB

    // Black hole merger (the defaults are GW150914; see `Detection` in crates/core/src/catalog.rs)
    package var bbhModel: BlackHoleMergerModel
    /// lighter over heavier
    package var bbhMassRatio: Double
    /// the remnant's spin, 0 to 1
    package var bbhSpin: Double
    /// how far tilted spins make the orbit wobble
    package var bbhPrecession: Double
    /// angle between the orbit axis and our line of sight, degrees
    package var bbhView: Double
    package var bbhCycleMinutes: Double
    /// the scene's own speed, the cycle included
    package var bbhSpeed: Double
    /// how many times slower the last moments and ringdown play
    package var bbhRingdown: Double
    /// how strongly the gravitational waves ripple the sky
    package var bbhWaves: Double
    /// how strongly each hole bends the light behind it
    package var bbhLensing: Double
    /// a galaxy far behind the pair, lensed into a ring
    package var bbhGalaxy: Bool
    /// plunge on an eccentric orbit instead of rounding out
    package var bbhEccentric: Bool
    /// scales the remnant's recoil
    package var bbhKick: Double
    /// each remnant becomes the heavy partner of the next merger
    package var bbhChain: Bool
    /// the strain signal drawn along the bottom
    package var bbhTrace: Bool
    package var bbhRingColor: RGB
    package var bbhHot: RGB
    package var bbhCool: RGB

    // Dyson swarm
    package var dysonStar: StarType
    /// 0 a few sparse rings, 1 nearly closed
    package var dysonDensity: Double
    package var dysonRings: Int
    package var dysonOrbitSpeed: Double
    package var dysonGlint: Double
    package var dysonPanelA: RGB
    package var dysonPanelB: RGB
    package var dysonHeat: RGB
    package var dysonEvents: Frequency

    // Rogue planet
    /// planet radius, relative to the default framing
    package var rogueSize: Double
    /// where the planet's center sits, in screen half-widths
    package var rogueCenterX: Double
    /// and half-heights
    package var rogueCenterY: Double
    /// how fast it turns
    package var rogueSpin: Double
    package var rogueAurora: Double
    package var rogueAuroraLow: RGB
    package var rogueAuroraHigh: RGB
    /// geothermal glow in the rifts
    package var rogueRift: Double
    package var rogueRiftColor: RGB
    package var rogueMilkyWay: Double
    package var rogueMoon: Bool
    package var rogueEvents: Frequency

    // Eclipse
    /// one full pass of the occluder across the sun
    package var eclipseCycleMinutes: Double
    package var eclipseCoronaSize: Double
    package var eclipseCoronaBrightness: Double
    package var eclipseProminences: Double
    package var eclipseMotion: EclipseMotion
    package var eclipseLandscape: Bool
    package var eclipseWorld: EclipseWorld
    package var eclipseSkyBody: EclipseSkyBody
    package var eclipsePlanetSize: Double
    /// the body's center, in screen half-widths
    package var eclipsePlanetX: Double
    /// and half-heights
    package var eclipsePlanetY: Double
    package var eclipseAtmosphere: Bool
    /// the sky's scattering color
    package var eclipseAirColor: RGB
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
    /// 1 = the limb close-up; about 0.45 shows the whole disk
    package var starZoom: Double
    /// disk center, fraction of the half screen width
    package var starCenterX: Double
    /// top of the disk, fraction of the half screen height
    package var starLimbY: Double

    // Quasar
    /// angle between the jet axis and our line of sight, degrees
    package var quasarView: Double
    /// the jets' direction on screen, degrees above horizontal
    package var quasarJetAngle: Double
    package var quasarJetLength: Double
    package var quasarJetBrightness: Double
    package var quasarKnotSpeed: Double
    /// host galaxy brightness; 0 hides it
    package var quasarGalaxy: Double
    package var quasarJetColor: RGB
    package var quasarLobeColor: RGB
    package var quasarEvents: Frequency

    // Sky
    package var starDensity: Double
    package var nebula: Double
    package var galaxies: Bool
    package var milkyWay: Bool
    /// 0 is the original sky; any other value turns it to a new one
    package var skySeed: Int

    // Planets
    package var planetCount: Int
    package var planetSize: Double
    package var planetOrbitMinutes: Double
    package var planetSeed: Int
    /// some giants get rings (around the black hole and wormhole)
    package var planetRings: Bool

    // Events
    package var twinkles: Frequency
    /// how much a twinkling star brightens
    package var twinkleBrightness: Double
    /// how fast twinkles come and go, and how fast they flicker
    package var twinkleSpeed: Double
    package var pulsars: Bool
    package var supernovae: Frequency
    package var comets: Frequency
    package var wormholeEvents: Frequency
    // END generated fields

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
