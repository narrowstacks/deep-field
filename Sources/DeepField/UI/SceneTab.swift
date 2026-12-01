import DeepFieldKit
import SwiftUI

/// Everything about the selected scene: its parameters, framing, colors, events, planets and
/// camera. The scene itself is picked in the stage's gallery.
struct SceneTab: View {
    @ObservedObject var store: ConfigStore

    // UI state only, stored beside (not inside) the saved config
    @AppStorage("ui.collapsed.planets") private var planetsCollapsed = false
    @AppStorage("ui.collapsed.camera") private var cameraCollapsed = false

    private var scene: SceneKind { store.config.scene }

    /// A short note under the scene's own controls, where one helps.
    private var note: String? { UICatalog.sceneNote(store.config) }

    var body: some View {
        Form {
            Section {
                switch store.config.scene {
                case .blackHole:
                    SliderRow("diskSize", value: $store.config.diskSize)
                    SliderRow("diskSpeed", value: $store.config.diskSpeed)
                    SliderRow("photonRing", value: $store.config.photonRing)
                case .wormhole:
                    SliderRow("throat", value: $store.config.throat)
                    SliderRow("wormhole.photonRing", value: $store.config.photonRing)
                case .binary:
                    StarPicker(title: "Star A", star: $store.config.binaryStars[0])
                    StarPicker(title: "Star B", star: $store.config.binaryStars[1])
                    SliderRow("starSeparation", value: $store.config.starSeparation)
                    SliderRow("starOrbitMinutes", value: $store.config.starOrbitMinutes)
                case .trinary:
                    StarPicker(title: "Inner star A", star: $store.config.trinaryStars[0])
                    StarPicker(title: "Inner star B", star: $store.config.trinaryStars[1])
                    StarPicker(title: "Outer star", star: $store.config.trinaryStars[2])
                    SliderRow("starSeparation", value: $store.config.starSeparation)
                    SliderRow("trinary.starOrbitMinutes", value: $store.config.starOrbitMinutes)
                case .tidalDisruption:
                    StarPicker(title: "Star", star: $store.config.tdeStar)
                    SliderRow("tdeStarSize", value: $store.config.tdeStarSize)
                    SliderRow("tdeStarDistance", value: $store.config.tdeStarDistance)
                    SliderRow("tdeStreamBrightness", value: $store.config.tdeStreamBrightness)
                    SliderRow("diskSpeed", value: $store.config.diskSpeed)
                    Toggle("Jets", isOn: $store.config.tdeJets)
                case .pulsar:
                    SliderRow("pulsarPeriod", value: $store.config.pulsarPeriod)
                    SliderRow("pulsarInclination", value: $store.config.pulsarInclination)
                    SliderRow("pulsarAxisTilt", value: $store.config.pulsarAxisTilt)
                    Picker("Beams", selection: $store.config.pulsarBeams) {
                        ForEach(PulsarBeams.allCases) { Text($0.title).tag($0) }
                    }
                    SliderRow("pulsarBeamWidth", value: $store.config.pulsarBeamWidth)
                    SliderRow("pulsarBeamIntensity", value: $store.config.pulsarBeamIntensity)
                    SliderRow("pulsarBeamTrail", value: $store.config.pulsarBeamTrail)
                    Toggle("Magnetic field", isOn: $store.config.pulsarFieldLines)
                    if store.config.pulsarFieldLines {
                        Picker("Field style", selection: $store.config.pulsarFieldStyle) {
                            ForEach(PulsarFieldStyle.allCases) { Text($0.title).tag($0) }
                        }
                    }
                    SliderRow("pulsarFieldIntensity", value: $store.config.pulsarFieldIntensity)
                    Toggle("Dust ring", isOn: $store.config.pulsarRing)
                    SliderRow("pulsarRingIntensity", value: $store.config.pulsarRingIntensity)
                    Toggle("Wind nebula", isOn: $store.config.pulsarNebula)
                        .help("The torus and jets around the pulsar")
                    SliderRow("pulsarNebulaIntensity", value: $store.config.pulsarNebulaIntensity)
                case .nebula:
                    Picker("Type", selection: $store.config.nebulaType) {
                        ForEach(NebulaType.allCases) { Text($0.title).tag($0) }
                    }
                    LabeledContent {
                        HStack {
                            TextField(value: $store.config.nebulaSeed, format: .number) {
                                Text("Seed").accessibilityHidden(true)
                            }
                            .frame(width: 80)
                            .accessibilityLabel("Shape seed")
                            .accessibilityInputLabels(["Shape seed", "Seed"])   // "Seed" shows when it's empty
                            Button("New Shape") { store.config.nebulaSeed = Int.random(in: 1...99_999) }
                        }
                    } label: {
                        Text("Shape seed").accessibilityHidden(true)   // the field says it
                    }
                    SliderRow("nebulaFlow", value: $store.config.nebulaFlow)
                case .planetaryNebula:
                    SliderRow("planetarySize", value: $store.config.planetarySize)
                    SliderRow("planetaryElongation", value: $store.config.planetaryElongation)
                    SliderRow("planetaryView", value: $store.config.planetaryView)
                    SliderRow("planetaryKnots", value: $store.config.planetaryKnots)
                    Toggle("Halo", isOn: $store.config.planetaryHalo)
                        .help("Faint older shells from earlier puffs, drifting outward")
                case .ringedPlanet:
                    SliderRow("ringedSize", value: $store.config.ringedSize)
                    SliderRow("ringedBands", value: $store.config.ringedBands)
                    SliderRow("ringedTurbulence", value: $store.config.ringedTurbulence)
                    SliderRow("ringedWind", value: $store.config.ringedWind)
                case .auroraOrbit:
                    SliderRow("auroraBrightness", value: $store.config.auroraBrightness)
                    SliderRow("auroraActivity", value: $store.config.auroraActivity)
                    SliderRow("auroraDistance", value: $store.config.auroraDistance)
                    SliderRow("auroraOvalSize", value: $store.config.auroraOvalSize)
                case .liveEarth:
                    SliderRow("earthDistance", value: $store.config.earthDistance)
                    SliderRow("earthCenterX", value: $store.config.earthCenterX)
                    SliderRow("earthCenterY", value: $store.config.earthCenterY)
                    SliderRow("earthAtmosphere", value: $store.config.earthAtmosphere)
                    SliderRow("earthMoonSize", value: $store.config.earthMoonSize)
                    SliderRow("earthStars", value: $store.config.earthStars)
                    SliderRow("earthMilkyWay", value: $store.config.earthMilkyWay)
                    Toggle("Planets", isOn: $store.config.earthPlanets)
                        .help("Mercury to Neptune where they really are, at their real brightness")
                    SliderRow("earthPlanetSize", value: $store.config.earthPlanetSize)
                    if store.config.earthPlanets {
                        Toggle("Label planets", isOn: $store.config.earthPlanetLabels)
                    }
                    Toggle("Hide the sun at night", isOn: $store.config.earthHideSunAtNight)
                        .help("While it's night at the chosen place the sun sits behind Earth; this hides its disk and glare but keeps its light")
                    Toggle("Mark the place", isOn: $store.config.earthMarker)
                case .gasGiant:
                    SliderRow("gasWind", value: $store.config.gasWind)
                    SliderRow("gasTurbulence", value: $store.config.gasTurbulence)
                    SliderRow("gasStormSize", value: $store.config.gasStormSize)
                    SliderRow("gasDistance", value: $store.config.gasDistance)
                    SliderRow("gasSun", value: $store.config.gasSun)
                    SliderRow("gasTilt", value: $store.config.gasTilt)
                    Toggle("Moon", isOn: $store.config.gasMoon)
                    FrequencyRow(title: "Lightning", value: $store.config.gasLightning)
                case .protoplanetaryDisk:
                    Picker("Look", selection: $store.config.protoLook) {
                        ForEach(ProtoDiskLook.allCases) { Text($0.title).tag($0) }
                    }
                    .help("Scattered light shows the disk's surface lit by the star; the ALMA glow shows the dust's own warmth at millimeter wavelengths, rings and gaps seen right through")
                    SliderRow("protoView", value: $store.config.protoView)
                    SliderRow("protoSlant", value: $store.config.protoSlant)
                    SliderRow("protoSize", value: $store.config.protoSize)
                    Stepper("Gaps: \(store.config.protoGaps)", value: $store.config.protoGaps, in: UICatalog.shared.stepper("protoGaps"))
                        .help("Each gap is cleared by a forming planet orbiting inside it")
                    SliderRow("protoGapWidth", value: $store.config.protoGapWidth)
                    SliderRow("protoFlaring", value: $store.config.protoFlaring)
                    SliderRow("protoOrbitSpeed", value: $store.config.protoOrbitSpeed)
                    Toggle("Jets", isOn: $store.config.protoJets)
                        .help("Thin jets from the star's poles, with knots of shocked gas moving outward")
                case .neutronMerger:
                    SliderRow("mergerCycleMinutes", value: $store.config.mergerCycleMinutes)
                    SliderRow("mergerBrightness", value: $store.config.mergerBrightness)
                    SliderRow("mergerGlow", value: $store.config.mergerGlow)
                    SliderRow("mergerWaves", value: $store.config.mergerWaves)
                    SliderRow("mergerView", value: $store.config.mergerView)
                    Toggle("Jet", isOn: $store.config.mergerJet)
                        .help("A short jet punching out along the orbit's axis just after the merger")
                case .blackHoleMerger:
                    Picker("Detection", selection: bbhDetection) {
                        ForEach(UICatalog.shared.detections, id: \.name) { Text($0.name).tag($0.name) }
                        // listed only while current: it has nothing to apply, so choosing it would snap back
                        if bbhDetection.wrappedValue == "Custom" { Text("Custom").tag("Custom") }
                    }
                    .help("Load the masses, spins and viewing angle of a merger LIGO, Virgo and KAGRA heard")
                    Picker("Black holes", selection: $store.config.bbhModel) {
                        ForEach(BlackHoleMergerModel.allCases) { Text($0.title).tag($0) }
                    }
                    .help("Stellar pairs merge in empty space, or in a quasar's gas disk where the kicked remnant sets off a flare. Intermediate ones sit in a dense star cluster. Supermassive ones, brought together by colliding galaxies, clear a hole in their gas disk and feed on streams from its edge")
                    SliderRow("bbhMassRatio", value: $store.config.bbhMassRatio)
                    SliderRow("bbhSpin", value: $store.config.bbhSpin)
                    SliderRow("bbhPrecession", value: $store.config.bbhPrecession)
                    SliderRow("bbhKick", value: $store.config.bbhKick)
                    Toggle("Eccentric orbit", isOn: $store.config.bbhEccentric)
                        .help("The pair stays eccentric to the end: the companion dives in, whirls round and swings back out, sending a burst of waves at each close pass")
                    Toggle("Hierarchical chain", isOn: $store.config.bbhChain)
                        .help("Each remnant becomes the heavy partner of the next merger, three times over, so it grows and each new companion is relatively smaller")
                    SliderRow("bbhSpeed", value: $store.config.bbhSpeed)
                    SliderRow("bbhCycleMinutes", value: $store.config.bbhCycleMinutes)
                    SliderRow("bbhRingdown", value: $store.config.bbhRingdown)
                    SliderRow("bbhLensing", value: $store.config.bbhLensing)
                    Toggle("Background galaxy", isOn: $store.config.bbhGalaxy)
                        .help("A distant galaxy almost straight behind the pair, bent into a ring that breaks into arcs as they move")
                    Toggle("Strain trace", isOn: $store.config.bbhTrace)
                        .help("The waves as a detector records them, drawn along the bottom: a rising chirp, the merger, the ringdown")
                    SliderRow("bbhWaves", value: $store.config.bbhWaves)
                    SliderRow("bbhView", value: $store.config.bbhView)
                case .dysonSwarm:
                    StarPicker(title: "Star", star: $store.config.dysonStar)
                    SliderRow("dysonDensity", value: $store.config.dysonDensity)
                    Stepper("Rings: \(store.config.dysonRings)", value: $store.config.dysonRings, in: UICatalog.shared.stepper("dysonRings"))
                    SliderRow("dysonOrbitSpeed", value: $store.config.dysonOrbitSpeed)
                    SliderRow("dysonGlint", value: $store.config.dysonGlint)
                case .roguePlanet:
                    SliderRow("rogueSize", value: $store.config.rogueSize)
                    SliderRow("rogueCenterX", value: $store.config.rogueCenterX)
                    SliderRow("rogueCenterY", value: $store.config.rogueCenterY)
                    SliderRow("rogueSpin", value: $store.config.rogueSpin)
                    SliderRow("rogueAurora", value: $store.config.rogueAurora)
                    SliderRow("rogueRift", value: $store.config.rogueRift)
                    SliderRow("rogueMilkyWay", value: $store.config.rogueMilkyWay)
                    Toggle("Moon", isOn: $store.config.rogueMoon)
                case .eclipse:
                    Picker("Motion", selection: $store.config.eclipseMotion) {
                        ForEach(EclipseMotion.allCases) { Text($0.title).tag($0) }
                    }
                    .help("Hold at totality parks the moon over the sun, so the corona, prominences and eruptions are always out")
                    SliderRow("eclipseCycleMinutes", value: $store.config.eclipseCycleMinutes)
                    SliderRow("eclipseCoronaSize", value: $store.config.eclipseCoronaSize)
                    SliderRow("eclipseCoronaBrightness", value: $store.config.eclipseCoronaBrightness)
                    SliderRow("eclipseProminences", value: $store.config.eclipseProminences)
                case .comet:
                    SliderRow("cometTailLength", value: $store.config.cometTailLength)
                    SliderRow("cometActivity", value: $store.config.cometActivity)
                case .stellarSurface:
                    StarPicker(title: "Star", star: $store.config.closeStar)
                    SliderRow("starSpots", value: $store.config.starSpots)
                    SliderRow("starRotation", value: $store.config.starRotation)
                case .quasar:
                    SliderRow("quasarJetLength", value: $store.config.quasarJetLength)
                    SliderRow("quasarJetBrightness", value: $store.config.quasarJetBrightness)
                    SliderRow("quasarJetAngle", value: $store.config.quasarJetAngle)
                    SliderRow("quasarKnotSpeed", value: $store.config.quasarKnotSpeed)
                    SliderRow("quasarGalaxy", value: $store.config.quasarGalaxy)
                case .galaxy:
                    Picker("Type", selection: $store.config.galaxyType) {
                        ForEach(GalaxyType.allCases) { Text($0.title).tag($0) }
                    }
                    if store.config.galaxyType == .spiral || store.config.galaxyType == .barred {
                        Stepper("Spiral arms: \(store.config.galaxyArms)", value: $store.config.galaxyArms, in: UICatalog.shared.stepper("galaxyArms"))
                    }
                    SliderRow("galaxyPitch", value: $store.config.galaxyPitch)
                    SliderRow("galaxySize", value: $store.config.galaxySize)
                    SliderRow("galaxyRotationMinutes", value: $store.config.galaxyRotationMinutes)
                    Toggle("Dark matter halo", isOn: $store.config.darkMatter)
                        .help(store.config.darkMatter
                              ? "A flat rotation curve: stars at the edge orbit as fast as those near the middle, as observed in real galaxies. The unseen halo supplies the extra gravity."
                              : "Visible mass only: orbital speed falls off like v ∝ 1/√r, so the outer disk lags far behind. Real galaxies don't do this.")
                }
            } header: {
                // the scene itself heads its first group
                VStack(alignment: .leading, spacing: 2) {
                    HStack(alignment: .firstTextBaseline) {
                        Text(scene.title).font(.title3.weight(.semibold)).foregroundStyle(.primary)
                        Spacer()
                        Button("Reset") { store.config = store.config.resettingScene(scene) }
                            .controlSize(.small)
                            .disabled(!store.config.isCustomized(scene))
                            .accessibilityLabel("Reset \(scene.title)")
                            .accessibilityInputLabels(["Reset", "Reset \(scene.title)"])   // the shown word first, for Voice Control
                            .help("Puts this scene's settings and colors back to their defaults" + (scene.sharedNote.map { ". \($0)" } ?? ""))
                    }
                    Text(scene.blurb).font(.callout).foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .textCase(nil)
                .padding(.bottom, 4)
                .help(scene.details ?? "")
            } footer: {
                if let note { GroupFooter(note) }
            }
            if scene == .ringedPlanet { ringedSections }
            if scene == .auroraOrbit { auroraSections }
            if scene == .liveEarth { LiveEarthSections(store: store) }
            if scene == .eclipse { eclipseSections }
            if scene == .stellarSurface {
                Section {
                    SliderRow("starZoom", value: $store.config.starZoom)
                    SliderRow("starCenterX", value: $store.config.starCenterX)
                    SliderRow("starLimbY", value: $store.config.starLimbY)
                    LabeledContent("Framing") {
                        HStack {
                            Button("Whole Star") { frameStar(zoom: 0.45, x: 0, top: 0.8) }
                            Button("Limb") { frameStar(zoom: 1, x: -0.15, top: 0.12) }
                            Button("Close-Up") { frameStar(zoom: 3, x: -0.1, top: -0.2) }
                        }
                    }
                } header: {
                    GroupHeader(title: "Framing")
                }
            }
            if SceneColors.hasContent(store.config) {
                Section {
                    SceneColors(store: store)
                } header: {
                    GroupHeader(title: "Colors")
                }
            }
            events
            if scene.hasPlanets {
                Section {
                    if !planetsCollapsed { PlanetsGroup(store: store) }
                } header: {
                    CollapsibleHeader(title: "Planets", collapsed: $planetsCollapsed)
                } footer: {
                    if !planetsCollapsed { GroupFooter(PlanetsGroup.footer) }
                }
            }
            // its camera only goes where its own place and distance put it
            if !scene.drawsRealSky {
                Section {
                    if !cameraCollapsed { camera }
                } header: {
                    CollapsibleHeader(title: "Camera", collapsed: $cameraCollapsed)
                }
            }
        }
        .formStyle(.grouped)
        .scrollContentBackground(.hidden)
        .sliderVisibility(for: store.config)
    }

    @ViewBuilder private var camera: some View {
        switch scene {
        case .galaxy:
            SliderRow("galaxyView", value: $store.config.galaxyView)
        case .quasar:
            SliderRow("quasarView", value: $store.config.quasarView)
        case .tidalDisruption:
            SliderRow("tdeView", value: $store.config.tdeView)
        default:
            SliderRow("tilt", value: $store.config.tilt)
        }
    }

    /// The scene's own occasional events, for the scenes that have them.
    @ViewBuilder private var events: some View {
        switch scene {
        case .comet:
            Section {
                FrequencyRow(title: "Outbursts and tail breaks", value: $store.config.cometEvents)
                DemoGrid(store: store, demos: [("Outburst", EventSchedule.cometOutburst),
                                               ("Tail Disconnection", EventSchedule.tailDisconnect)])
            } header: {
                GroupHeader(title: "Events")
            }
        case .stellarSurface:
            Section {
                FrequencyRow(title: "Flares and eruptions", value: $store.config.starFlares)
                DemoGrid(store: store, demos: [("Flare", EventSchedule.stellarFlare),
                                               ("Surge", EventSchedule.surge),
                                               ("Prominence Eruption", EventSchedule.prominenceEruption),
                                               ("Coronal Mass Ejection", EventSchedule.coronalEjection)])
            } header: {
                GroupHeader(title: "Events")
            }
        case .gasGiant:
            Section {
                FrequencyRow(title: "Comet impacts", value: $store.config.gasEvents)
                DemoGrid(store: store, demos: [("Comet Impact", EventSchedule.cometImpact)])
            } header: {
                GroupHeader(title: "Events")
            }
        case .protoplanetaryDisk:
            Section {
                FrequencyRow(title: "Accretion outbursts", value: $store.config.protoEvents)
                DemoGrid(store: store, demos: [("Outburst", EventSchedule.accretionOutburst)])
            } header: {
                GroupHeader(title: "Events")
            }
        case .blackHoleMerger:
            Section {
                DemoGrid(store: store, demos: [("Merger", EventSchedule.blackHoleMerger)])
            } header: {
                GroupHeader(title: "Events")
            } footer: {
                GroupFooter("The merger ends every cycle; set how often with Cycle length.")
            }
        case .neutronMerger:
            Section {
                DemoGrid(store: store, demos: [("Merger", EventSchedule.neutronMerger)])
            } header: {
                GroupHeader(title: "Events")
            } footer: {
                GroupFooter("The merger ends every cycle; set how often with Cycle length.")
            }
        case .dysonSwarm:
            Section {
                FrequencyRow(title: "Reorientation waves", value: $store.config.dysonEvents)
                DemoGrid(store: store, demos: [("Reorientation Wave", EventSchedule.swarmWave)])
            } header: {
                GroupHeader(title: "Events")
            }
        case .roguePlanet:
            Section {
                FrequencyRow(title: "Star glints", value: $store.config.rogueEvents)
                    .help("A bright star passing behind the planet, its light bent round the limb by the thin atmosphere")
                DemoGrid(store: store, demos: [("Star Glint", EventSchedule.starGlint)])
            } header: {
                GroupHeader(title: "Events")
            }
        case .eclipse:
            Section {
                FrequencyRow(title: "Eruptions", value: $store.config.eclipseEvents)
                DemoGrid(store: store, demos: [("Eruption", EventSchedule.eclipseEruption)])
            } header: {
                GroupHeader(title: "Events")
            } footer: {
                GroupFooter(store.config.eclipseMotion == .cycle
                            ? "Eruptions wait for totality, when the corona is out."
                            : "Held at totality, eruptions come every few minutes, with small jets in between.")
            }
        case .auroraOrbit:
            Section {
                FrequencyRow(title: "Substorms", value: $store.config.auroraEvents)
                DemoGrid(store: store, demos: [("Substorm", EventSchedule.substorm)])
            } header: {
                GroupHeader(title: "Events")
            }
        case .ringedPlanet:
            Section {
                FrequencyRow(title: "Great white storms", value: $store.config.ringedEvents)
                DemoGrid(store: store, demos: [("White Storm", EventSchedule.whiteStorm)])
            } header: {
                GroupHeader(title: "Events")
            }
        case .planetaryNebula:
            Section {
                FrequencyRow(title: "Shell ejections", value: $store.config.planetaryEvents)
                DemoGrid(store: store, demos: [("Shell Ejection", EventSchedule.shellEjection)])
            } header: {
                GroupHeader(title: "Events")
            }
        case .quasar:
            Section {
                FrequencyRow(title: "Flares", value: $store.config.quasarEvents)
                DemoGrid(store: store, demos: [("Flare", EventSchedule.quasarFlare)])
            } header: {
                GroupHeader(title: "Events")
            }
        case .wormhole:
            Section {
                FrequencyRow(title: "Wormhole events", value: $store.config.wormholeEvents)
                DemoGrid(store: store, demos: [("Infall", EventSchedule.infall),
                                               ("Emergence", EventSchedule.emergence),
                                               ("Rim Flare", EventSchedule.throatFlare),
                                               ("Far-Side Supernova", EventSchedule.farSupernova)])
            } header: {
                GroupHeader(title: "Events")
            }
        default:
            EmptyView()
        }
    }

    /// The aurora scene's Earth and view groups.
    @ViewBuilder private var auroraSections: some View {
        Section {
            SliderRow("auroraCityLights", value: $store.config.auroraCityLights)
            SliderRow("auroraClouds", value: $store.config.auroraClouds)
            SliderRow("auroraMoonlight", value: $store.config.auroraMoonlight)
            FrequencyRow(title: "Lightning", value: $store.config.auroraLightning)
        } header: {
            GroupHeader(title: "Earth")
        }
        Section {
            SliderRow("auroraAltitude", value: $store.config.auroraAltitude)
            SliderRow("auroraHorizon", value: $store.config.auroraHorizon)
            SliderRow("auroraDrift", value: $store.config.auroraDrift)
            SliderRow("auroraSunrise", value: $store.config.auroraSunrise)
        } header: {
            GroupHeader(title: "View")
        }
    }

    /// The eclipse scene's ground, sky body and air.
    @ViewBuilder private var eclipseSections: some View {
        Section {
            Toggle("Landscape", isOn: $store.config.eclipseLandscape)
            if store.config.eclipseLandscape {
                Picker("Surface", selection: $store.config.eclipseWorld) {
                    ForEach(EclipseWorld.allCases) { Text($0.title).tag($0) }
                }
            }
        } header: {
            GroupHeader(title: "Ground")
        }
        Section {
            Picker("Body", selection: $store.config.eclipseSkyBody) {
                ForEach(EclipseSkyBody.allCases) { Text($0.title).tag($0) }
            }
            SliderRow("eclipsePlanetSize", value: $store.config.eclipsePlanetSize)
            SliderRow("eclipsePlanetX", value: $store.config.eclipsePlanetX)
            SliderRow("eclipsePlanetY", value: $store.config.eclipsePlanetY)
        } header: {
            GroupHeader(title: "In the sky")
        }
        Section {
            Toggle("Atmosphere", isOn: $store.config.eclipseAtmosphere)
                .help("Off is an airless world with a black sky. With air the sky darkens as the sun goes, and at totality a sunset glow rings the horizon")
            if store.config.eclipseAtmosphere {
                Picker("Composition", selection: airPreset) {
                    ForEach(UICatalog.shared.airPresets, id: \.name) { Text($0.name).tag($0.name) }
                    // listed only while current, as for Detection
                    if airPreset.wrappedValue == "Custom" { Text("Custom").tag("Custom") }
                }
                ColorRow("Sky color", store.color(\.eclipseAirColor))
            }
            SliderRow("eclipseAirDensity", value: $store.config.eclipseAirDensity)
            SliderRow("eclipseAirHaze", value: $store.config.eclipseAirHaze)
            SliderRow("eclipseClouds", value: $store.config.eclipseClouds)
        } header: {
            GroupHeader(title: "Air")
        }
    }

    /// The black hole merger's detection, by name; editing anything after picking one makes it Custom.
    private var bbhDetection: Binding<String> {
        Binding(
            get: { UICatalog.namedChoice("detection", in: store.config) ?? "Custom" },
            set: { store.config = UICatalog.applyingNamedChoice("detection", $0, to: store.config) }
        )
    }

    /// The air composition, by preset name; editing anything after picking one makes it Custom.
    private var airPreset: Binding<String> {
        Binding(
            get: { UICatalog.namedChoice("air", in: store.config) ?? "Custom" },
            set: { store.config = UICatalog.applyingNamedChoice("air", $0, to: store.config) }
        )
    }

    /// The ringed planet's rings, lighting and moons, each in its own group.
    @ViewBuilder private var ringedSections: some View {
        Section {
            Picker("Style", selection: $store.config.ringedRingStyle) {
                ForEach(RingStyle.allCases) { Text($0.title).tag($0) }
            }
            SliderRow("ringedRingWidth", value: $store.config.ringedRingWidth)
            SliderRow("ringedRingDensity", value: $store.config.ringedRingDensity)
            if store.config.ringedRingStyle != .none && store.config.ringedRingStyle != .narrow {
                Toggle("Spokes", isOn: $store.config.ringedSpokes)
                    .help("Faint wisps of dust over the dense ring, turning with the planet's magnetic field")
            }
            SliderRow("ringedTilt", value: $store.config.ringedTilt)
            SliderRow("ringedRoll", value: $store.config.ringedRoll)
        } header: {
            GroupHeader(title: "Rings")
        }
        Section {
            SliderRow("ringedSun", value: $store.config.ringedSun)
            SliderRow("ringedSunHeight", value: $store.config.ringedSunHeight)
        } header: {
            GroupHeader(title: "Lighting")
        }
        Section {
            Stepper("Moons: \(store.config.ringedMoonCount)", value: $store.config.ringedMoonCount, in: UICatalog.shared.stepper("ringedMoonCount"))
            SliderRow("ringedMoonSize", value: $store.config.ringedMoonSize)
            SliderRow("ringedMoonSpeed", value: $store.config.ringedMoonSpeed)
        } header: {
            GroupHeader(title: "Moons")
        }
    }

    private func frameStar(zoom: Double, x: Double, top: Double) {
        store.config.starZoom = zoom
        store.config.starCenterX = x
        store.config.starLimbY = top
    }
}
