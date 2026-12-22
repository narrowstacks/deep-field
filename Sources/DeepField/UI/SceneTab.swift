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
                    StarPicker(title: tr("customize-star-a"), star: $store.config.binaryStars[0])
                    StarPicker(title: tr("customize-star-b"), star: $store.config.binaryStars[1])
                    SliderRow("starSeparation", value: $store.config.starSeparation)
                    SliderRow("starOrbitMinutes", value: $store.config.starOrbitMinutes)
                case .trinary:
                    StarPicker(title: tr("customize-inner-star-a"), star: $store.config.trinaryStars[0])
                    StarPicker(title: tr("customize-inner-star-b"), star: $store.config.trinaryStars[1])
                    StarPicker(title: tr("customize-outer-star"), star: $store.config.trinaryStars[2])
                    SliderRow("starSeparation", value: $store.config.starSeparation)
                    SliderRow("trinary.starOrbitMinutes", value: $store.config.starOrbitMinutes)
                case .tidalDisruption:
                    StarPicker(title: tr("customize-star"), star: $store.config.tdeStar)
                    SliderRow("tdeStarSize", value: $store.config.tdeStarSize)
                    SliderRow("tdeStarDistance", value: $store.config.tdeStarDistance)
                    SliderRow("tdeStreamBrightness", value: $store.config.tdeStreamBrightness)
                    SliderRow("diskSpeed", value: $store.config.diskSpeed)
                    Toggle(tr("control-tdeJets"), isOn: $store.config.tdeJets)
                case .pulsar:
                    SliderRow("pulsarPeriod", value: $store.config.pulsarPeriod)
                    SliderRow("pulsarInclination", value: $store.config.pulsarInclination)
                    SliderRow("pulsarAxisTilt", value: $store.config.pulsarAxisTilt)
                    Picker(tr("control-pulsarBeams"), selection: $store.config.pulsarBeams) {
                        ForEach(PulsarBeams.allCases) { Text($0.title).tag($0) }
                    }
                    SliderRow("pulsarBeamWidth", value: $store.config.pulsarBeamWidth)
                    SliderRow("pulsarBeamIntensity", value: $store.config.pulsarBeamIntensity)
                    SliderRow("pulsarBeamTrail", value: $store.config.pulsarBeamTrail)
                    Toggle(tr("control-pulsarFieldLines"), isOn: $store.config.pulsarFieldLines)
                    if store.config.pulsarFieldLines {
                        Picker(tr("control-pulsarFieldStyle"), selection: $store.config.pulsarFieldStyle) {
                            ForEach(PulsarFieldStyle.allCases) { Text($0.title).tag($0) }
                        }
                    }
                    SliderRow("pulsarFieldIntensity", value: $store.config.pulsarFieldIntensity)
                    Toggle(tr("control-pulsarRing"), isOn: $store.config.pulsarRing)
                    SliderRow("pulsarRingIntensity", value: $store.config.pulsarRingIntensity)
                    Toggle(tr("control-pulsarNebula"), isOn: $store.config.pulsarNebula)
                        .help(tr("control-pulsarNebula.help"))
                    SliderRow("pulsarNebulaIntensity", value: $store.config.pulsarNebulaIntensity)
                case .nebula:
                    Picker(tr("mac-scene-tab-type"), selection: $store.config.nebulaType) {
                        ForEach(NebulaType.allCases) { Text($0.title).tag($0) }
                    }
                    LabeledContent {
                        HStack {
                            TextField(value: $store.config.nebulaSeed, format: .number) {
                                Text(tr("mac-scene-tab-seed")).accessibilityHidden(true)
                            }
                            .frame(width: 80)
                            .accessibilityLabel(tr("mac-scene-tab-shape-seed"))
                            .accessibilityInputLabels([tr("mac-scene-tab-shape-seed"), tr("mac-scene-tab-seed")])   // "Seed" shows when it's empty
                            Button(tr("mac-scene-tab-new-shape")) { store.config.nebulaSeed = Int.random(in: 1...99_999) }
                        }
                    } label: {
                        Text(tr("mac-scene-tab-shape-seed")).accessibilityHidden(true)   // the field says it
                    }
                    SliderRow("nebulaFlow", value: $store.config.nebulaFlow)
                case .planetaryNebula:
                    SliderRow("planetarySize", value: $store.config.planetarySize)
                    SliderRow("planetaryElongation", value: $store.config.planetaryElongation)
                    SliderRow("planetaryView", value: $store.config.planetaryView)
                    SliderRow("planetaryKnots", value: $store.config.planetaryKnots)
                    Toggle(tr("control-planetaryHalo"), isOn: $store.config.planetaryHalo)
                        .help(tr("control-planetaryHalo.help"))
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
                    Toggle(tr("control-earthPlanets"), isOn: $store.config.earthPlanets)
                        .help(tr("control-earthPlanets.help"))
                    SliderRow("earthPlanetSize", value: $store.config.earthPlanetSize)
                    if store.config.earthPlanets {
                        Toggle(tr("control-earthPlanetLabels"), isOn: $store.config.earthPlanetLabels)
                    }
                    Toggle(tr("control-earthHideSunAtNight"), isOn: $store.config.earthHideSunAtNight)
                        .help(tr("control-earthHideSunAtNight.help"))
                    Toggle(tr("control-earthMarker"), isOn: $store.config.earthMarker)
                case .liveMoon:
                    SliderRow("liveMoonSize", value: $store.config.liveMoonSize)
                    SliderRow("liveMoonX", value: $store.config.liveMoonX)
                    Toggle(tr("control-liveMoonSouthern"), isOn: $store.config.liveMoonSouthern)
                        .help(tr("control-liveMoonSouthern.help"))
                    SliderRow("liveMoonEarthshine", value: $store.config.liveMoonEarthshine)
                    SliderRow("liveMoonRelief", value: $store.config.liveMoonRelief)
                    SliderRow("earthStars", value: $store.config.earthStars)
                    SliderRow("earthMilkyWay", value: $store.config.earthMilkyWay)
                    Toggle(tr("control-earthPlanets"), isOn: $store.config.earthPlanets)
                        .help(tr("control-earthPlanets.help"))
                    if store.config.earthPlanets {
                        Toggle(tr("control-earthPlanetLabels"), isOn: $store.config.earthPlanetLabels)
                    }
                case .earthFromMoon:
                    SliderRow("moonViewZoom", value: $store.config.moonViewZoom)
                    SliderRow("moonViewEarthX", value: $store.config.moonViewEarthX)
                    SliderRow("moonViewEarthshine", value: $store.config.moonViewEarthshine)
                    SliderRow("earthAtmosphere", value: $store.config.earthAtmosphere)
                    SliderRow("earthStars", value: $store.config.earthStars)
                    SliderRow("earthMilkyWay", value: $store.config.earthMilkyWay)
                    Toggle(tr("control-earthPlanets"), isOn: $store.config.earthPlanets)
                        .help(tr("control-earthPlanets.help"))
                    SliderRow("earthPlanetSize", value: $store.config.earthPlanetSize)
                    if store.config.earthPlanets {
                        Toggle(tr("control-earthPlanetLabels"), isOn: $store.config.earthPlanetLabels)
                    }
                    Toggle(tr("control-earthMarker"), isOn: $store.config.earthMarker)
                case .gasGiant:
                    SliderRow("gasWind", value: $store.config.gasWind)
                    SliderRow("gasTurbulence", value: $store.config.gasTurbulence)
                    SliderRow("gasStormSize", value: $store.config.gasStormSize)
                    SliderRow("gasDistance", value: $store.config.gasDistance)
                    SliderRow("gasSun", value: $store.config.gasSun)
                    SliderRow("gasTilt", value: $store.config.gasTilt)
                    Toggle(tr("control-gasMoon"), isOn: $store.config.gasMoon)
                    FrequencyRow(title: tr("control-gasLightning"), value: $store.config.gasLightning)
                case .protoplanetaryDisk:
                    Picker(tr("control-protoLook"), selection: $store.config.protoLook) {
                        ForEach(ProtoDiskLook.allCases) { Text($0.title).tag($0) }
                    }
                    .help(tr("control-protoLook.help"))
                    SliderRow("protoView", value: $store.config.protoView)
                    SliderRow("protoSlant", value: $store.config.protoSlant)
                    SliderRow("protoSize", value: $store.config.protoSize)
                    Stepper(tr("customize-gaps", ["count": store.config.protoGaps]), value: $store.config.protoGaps, in: UICatalog.shared.stepper("protoGaps"))
                        .help(tr("customize-gaps.help"))
                    SliderRow("protoGapWidth", value: $store.config.protoGapWidth)
                    SliderRow("protoFlaring", value: $store.config.protoFlaring)
                    SliderRow("protoOrbitSpeed", value: $store.config.protoOrbitSpeed)
                    Toggle(tr("control-protoJets"), isOn: $store.config.protoJets)
                        .help(tr("control-protoJets.help"))
                case .neutronMerger:
                    SliderRow("mergerCycleMinutes", value: $store.config.mergerCycleMinutes)
                    SliderRow("mergerBrightness", value: $store.config.mergerBrightness)
                    SliderRow("mergerGlow", value: $store.config.mergerGlow)
                    SliderRow("mergerWaves", value: $store.config.mergerWaves)
                    SliderRow("mergerView", value: $store.config.mergerView)
                    Toggle(tr("control-mergerJet"), isOn: $store.config.mergerJet)
                        .help(tr("control-mergerJet.help"))
                case .blackHoleMerger:
                    Picker(tr("customize-detection"), selection: bbhDetection) {
                        ForEach(UICatalog.shared.detections, id: \.name) { Text($0.name).tag($0.name) }
                        // listed only while current: it has nothing to apply, so choosing it would snap back
                        if bbhDetection.wrappedValue == tr("customize-custom") { Text(tr("customize-custom")).tag(tr("customize-custom")) }
                    }
                    .help(tr("customize-detection.help"))
                    Picker(tr("control-bbhModel"), selection: $store.config.bbhModel) {
                        ForEach(BlackHoleMergerModel.allCases) { Text($0.title).tag($0) }
                    }
                    .help(tr("control-bbhModel.help"))
                    SliderRow("bbhMassRatio", value: $store.config.bbhMassRatio)
                    SliderRow("bbhSpin", value: $store.config.bbhSpin)
                    SliderRow("bbhPrecession", value: $store.config.bbhPrecession)
                    SliderRow("bbhKick", value: $store.config.bbhKick)
                    Toggle(tr("control-bbhEccentric"), isOn: $store.config.bbhEccentric)
                        .help(tr("control-bbhEccentric.help"))
                    Toggle(tr("control-bbhChain"), isOn: $store.config.bbhChain)
                        .help(tr("control-bbhChain.help"))
                    SliderRow("bbhSpeed", value: $store.config.bbhSpeed)
                    SliderRow("bbhCycleMinutes", value: $store.config.bbhCycleMinutes)
                    SliderRow("bbhRingdown", value: $store.config.bbhRingdown)
                    SliderRow("bbhLensing", value: $store.config.bbhLensing)
                    Toggle(tr("control-bbhGalaxy"), isOn: $store.config.bbhGalaxy)
                        .help(tr("control-bbhGalaxy.help"))
                    Toggle(tr("control-bbhTrace"), isOn: $store.config.bbhTrace)
                        .help(tr("control-bbhTrace.help"))
                    SliderRow("bbhWaves", value: $store.config.bbhWaves)
                    SliderRow("bbhView", value: $store.config.bbhView)
                case .dysonSwarm:
                    StarPicker(title: tr("customize-star"), star: $store.config.dysonStar)
                    SliderRow("dysonDensity", value: $store.config.dysonDensity)
                    Stepper(tr("customize-dyson-rings", ["count": store.config.dysonRings]), value: $store.config.dysonRings, in: UICatalog.shared.stepper("dysonRings"))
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
                    Toggle(tr("control-rogueMoon"), isOn: $store.config.rogueMoon)
                case .eclipse:
                    Picker(tr("control-eclipseMotion"), selection: $store.config.eclipseMotion) {
                        ForEach(EclipseMotion.allCases) { Text($0.title).tag($0) }
                    }
                    .help(tr("control-eclipseMotion.help"))
                    SliderRow("eclipseCycleMinutes", value: $store.config.eclipseCycleMinutes)
                    SliderRow("eclipseCoronaSize", value: $store.config.eclipseCoronaSize)
                    SliderRow("eclipseCoronaBrightness", value: $store.config.eclipseCoronaBrightness)
                    SliderRow("eclipseProminences", value: $store.config.eclipseProminences)
                case .comet:
                    SliderRow("cometTailLength", value: $store.config.cometTailLength)
                    SliderRow("cometActivity", value: $store.config.cometActivity)
                case .stellarSurface:
                    StarPicker(title: tr("customize-star"), star: $store.config.closeStar)
                    SliderRow("starSpots", value: $store.config.starSpots)
                    SliderRow("starRotation", value: $store.config.starRotation)
                case .quasar:
                    SliderRow("quasarJetLength", value: $store.config.quasarJetLength)
                    SliderRow("quasarJetBrightness", value: $store.config.quasarJetBrightness)
                    SliderRow("quasarJetAngle", value: $store.config.quasarJetAngle)
                    SliderRow("quasarKnotSpeed", value: $store.config.quasarKnotSpeed)
                    SliderRow("quasarGalaxy", value: $store.config.quasarGalaxy)
                case .galaxy:
                    Picker(tr("control-galaxyType"), selection: $store.config.galaxyType) {
                        ForEach(GalaxyType.allCases) { Text($0.title).tag($0) }
                    }
                    if store.config.galaxyType == .spiral || store.config.galaxyType == .barred {
                        Stepper(tr("customize-spiral-arms", ["count": store.config.galaxyArms]), value: $store.config.galaxyArms, in: UICatalog.shared.stepper("galaxyArms"))
                    }
                    SliderRow("galaxyPitch", value: $store.config.galaxyPitch)
                    SliderRow("galaxySize", value: $store.config.galaxySize)
                    SliderRow("galaxyRotationMinutes", value: $store.config.galaxyRotationMinutes)
                    Toggle(tr("control-darkMatter"), isOn: $store.config.darkMatter)
                        .help(store.config.darkMatter
                              ? tr("control-darkMatter.help")
                              : tr("control-darkMatter.help-off"))
                }
            } header: {
                // the scene itself heads its first group
                VStack(alignment: .leading, spacing: 2) {
                    HStack(alignment: .firstTextBaseline) {
                        Text(scene.title).font(.title3.weight(.semibold)).foregroundStyle(.primary)
                        Spacer()
                        Button(tr("customize-reset")) { store.config = store.config.resettingScene(scene) }
                            .controlSize(.small)
                            .disabled(!store.config.isCustomized(scene))
                            .accessibilityLabel(tr("customize-reset-scene", ["scene": scene.title]))
                            .accessibilityInputLabels([tr("customize-reset"), tr("customize-reset-scene", ["scene": scene.title])])   // the shown word first, for Voice Control
                            .help(scene.sharedNote.map { tr("customize-reset-scene-help-shared", ["note": $0]) } ?? tr("customize-reset-scene-help"))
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
            // the place on Earth only matters for its marker
            if scene == .earthFromMoon { LiveEarthSections(store: store, showsPlace: store.config.earthMarker) }
            if scene == .liveMoon { LiveEarthSections(store: store, showsPlace: false, showsEarth: false) }
            if scene == .eclipse { eclipseSections }
            if scene == .stellarSurface {
                Section {
                    SliderRow("starZoom", value: $store.config.starZoom)
                    SliderRow("starCenterX", value: $store.config.starCenterX)
                    SliderRow("starLimbY", value: $store.config.starLimbY)
                    LabeledContent(tr("customize-framing")) {
                        HStack {
                            Button(tr("customize-framing-whole-star")) { frameStar(zoom: 0.45, x: 0, top: 0.8) }
                            Button(tr("customize-framing-limb")) { frameStar(zoom: 1, x: -0.15, top: 0.12) }
                            Button(tr("customize-framing-close-up")) { frameStar(zoom: 3, x: -0.1, top: -0.2) }
                        }
                    }
                } header: {
                    GroupHeader(title: tr("customize-framing"))
                }
            }
            if SceneColors.hasContent(store.config) {
                Section {
                    SceneColors(store: store)
                } header: {
                    GroupHeader(title: tr("customize-colors"))
                }
            }
            events
            if scene.hasPlanets {
                Section {
                    if !planetsCollapsed { PlanetsGroup(store: store) }
                } header: {
                    CollapsibleHeader(title: tr("customize-planets"), collapsed: $planetsCollapsed)
                } footer: {
                    if !planetsCollapsed { GroupFooter(PlanetsGroup.footer) }
                }
            }
            // its camera only goes where its own place and distance put it
            if !scene.drawsRealSky {
                Section {
                    if !cameraCollapsed { camera }
                } header: {
                    CollapsibleHeader(title: tr("customize-camera"), collapsed: $cameraCollapsed)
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
                FrequencyRow(title: tr("control-cometEvents"), value: $store.config.cometEvents)
                DemoGrid(store: store, demos: [(tr("event-outburst"), EventSchedule.cometOutburst),
                                               (tr("event-tail-disconnection"), EventSchedule.tailDisconnect)])
            } header: {
                GroupHeader(title: tr("customize-events"))
            }
        case .stellarSurface:
            Section {
                FrequencyRow(title: tr("control-starFlares"), value: $store.config.starFlares)
                DemoGrid(store: store, demos: [(tr("event-flare"), EventSchedule.stellarFlare),
                                               (tr("event-surge"), EventSchedule.surge),
                                               (tr("event-prominence-eruption"), EventSchedule.prominenceEruption),
                                               (tr("event-coronal-mass-ejection"), EventSchedule.coronalEjection)])
            } header: {
                GroupHeader(title: tr("customize-events"))
            }
        case .gasGiant:
            Section {
                FrequencyRow(title: tr("control-gasEvents"), value: $store.config.gasEvents)
                DemoGrid(store: store, demos: [(tr("event-comet-impact"), EventSchedule.cometImpact)])
            } header: {
                GroupHeader(title: tr("customize-events"))
            }
        case .protoplanetaryDisk:
            Section {
                FrequencyRow(title: tr("control-protoEvents"), value: $store.config.protoEvents)
                DemoGrid(store: store, demos: [(tr("event-outburst"), EventSchedule.accretionOutburst)])
            } header: {
                GroupHeader(title: tr("customize-events"))
            }
        case .blackHoleMerger:
            Section {
                DemoGrid(store: store, demos: [(tr("event-merger"), EventSchedule.blackHoleMerger)])
            } header: {
                GroupHeader(title: tr("customize-events"))
            } footer: {
                GroupFooter(tr("customize-merger-cycle-note"))
            }
        case .neutronMerger:
            Section {
                DemoGrid(store: store, demos: [(tr("event-merger"), EventSchedule.neutronMerger)])
            } header: {
                GroupHeader(title: tr("customize-events"))
            } footer: {
                GroupFooter(tr("customize-merger-cycle-note"))
            }
        case .dysonSwarm:
            Section {
                FrequencyRow(title: tr("control-dysonEvents"), value: $store.config.dysonEvents)
                DemoGrid(store: store, demos: [(tr("event-reorientation-wave"), EventSchedule.swarmWave)])
            } header: {
                GroupHeader(title: tr("customize-events"))
            }
        case .roguePlanet:
            Section {
                FrequencyRow(title: tr("control-rogueEvents"), value: $store.config.rogueEvents)
                    .help(tr("control-rogueEvents.help"))
                DemoGrid(store: store, demos: [(tr("event-star-glint"), EventSchedule.starGlint)])
            } header: {
                GroupHeader(title: tr("customize-events"))
            }
        case .eclipse:
            Section {
                FrequencyRow(title: tr("control-eclipseEvents"), value: $store.config.eclipseEvents)
                DemoGrid(store: store, demos: [(tr("event-eruption"), EventSchedule.eclipseEruption)])
            } header: {
                GroupHeader(title: tr("customize-events"))
            } footer: {
                GroupFooter(store.config.eclipseMotion == .cycle
                            ? tr("customize-eclipse-cycle-note")
                            : tr("customize-eclipse-held-note"))
            }
        case .auroraOrbit:
            Section {
                FrequencyRow(title: tr("control-auroraEvents"), value: $store.config.auroraEvents)
                DemoGrid(store: store, demos: [(tr("event-substorm"), EventSchedule.substorm)])
            } header: {
                GroupHeader(title: tr("customize-events"))
            }
        case .ringedPlanet:
            Section {
                FrequencyRow(title: tr("control-ringedEvents"), value: $store.config.ringedEvents)
                DemoGrid(store: store, demos: [(tr("event-white-storm"), EventSchedule.whiteStorm)])
            } header: {
                GroupHeader(title: tr("customize-events"))
            }
        case .planetaryNebula:
            Section {
                FrequencyRow(title: tr("control-planetaryEvents"), value: $store.config.planetaryEvents)
                DemoGrid(store: store, demos: [(tr("event-shell-ejection"), EventSchedule.shellEjection)])
            } header: {
                GroupHeader(title: tr("customize-events"))
            }
        case .quasar:
            Section {
                FrequencyRow(title: tr("control-quasarEvents"), value: $store.config.quasarEvents)
                DemoGrid(store: store, demos: [(tr("event-flare"), EventSchedule.quasarFlare)])
            } header: {
                GroupHeader(title: tr("customize-events"))
            }
        case .wormhole:
            Section {
                FrequencyRow(title: tr("control-wormholeEvents"), value: $store.config.wormholeEvents)
                DemoGrid(store: store, demos: [(tr("event-infall"), EventSchedule.infall),
                                               (tr("event-emergence"), EventSchedule.emergence),
                                               (tr("event-rim-flare"), EventSchedule.throatFlare),
                                               (tr("event-far-side-supernova"), EventSchedule.farSupernova)])
            } header: {
                GroupHeader(title: tr("customize-events"))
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
            FrequencyRow(title: tr("control-auroraLightning"), value: $store.config.auroraLightning)
        } header: {
            GroupHeader(title: tr("customize-earth"))
        }
        Section {
            SliderRow("auroraAltitude", value: $store.config.auroraAltitude)
            SliderRow("auroraHorizon", value: $store.config.auroraHorizon)
            SliderRow("auroraDrift", value: $store.config.auroraDrift)
            SliderRow("auroraSunrise", value: $store.config.auroraSunrise)
        } header: {
            GroupHeader(title: tr("customize-view"))
        }
    }

    /// The eclipse scene's ground, sky body and air.
    @ViewBuilder private var eclipseSections: some View {
        Section {
            Toggle(tr("control-eclipseLandscape"), isOn: $store.config.eclipseLandscape)
            if store.config.eclipseLandscape {
                Picker(tr("control-eclipseWorld"), selection: $store.config.eclipseWorld) {
                    ForEach(EclipseWorld.allCases) { Text($0.title).tag($0) }
                }
            }
        } header: {
            GroupHeader(title: tr("customize-ground"))
        }
        Section {
            Picker(tr("control-eclipseSkyBody"), selection: $store.config.eclipseSkyBody) {
                ForEach(EclipseSkyBody.allCases) { Text($0.title).tag($0) }
            }
            SliderRow("eclipsePlanetSize", value: $store.config.eclipsePlanetSize)
            SliderRow("eclipsePlanetX", value: $store.config.eclipsePlanetX)
            SliderRow("eclipsePlanetY", value: $store.config.eclipsePlanetY)
        } header: {
            GroupHeader(title: tr("customize-in-the-sky"))
        }
        Section {
            Toggle(tr("control-eclipseAtmosphere"), isOn: $store.config.eclipseAtmosphere)
                .help(tr("control-eclipseAtmosphere.help"))
            if store.config.eclipseAtmosphere {
                Picker(tr("customize-composition"), selection: airPreset) {
                    ForEach(UICatalog.shared.airPresets, id: \.name) { Text($0.name).tag($0.name) }
                    // listed only while current, as for Detection
                    if airPreset.wrappedValue == tr("customize-custom") { Text(tr("customize-custom")).tag(tr("customize-custom")) }
                }
                ColorRow(tr("control-eclipseAirColor"), store.color(\.eclipseAirColor))
            }
            SliderRow("eclipseAirDensity", value: $store.config.eclipseAirDensity)
            SliderRow("eclipseAirHaze", value: $store.config.eclipseAirHaze)
            SliderRow("eclipseClouds", value: $store.config.eclipseClouds)
        } header: {
            GroupHeader(title: tr("customize-air"))
        }
    }

    /// The black hole merger's detection, by name; editing anything after picking one makes it Custom.
    private var bbhDetection: Binding<String> {
        Binding(
            get: { UICatalog.namedChoice("detection", in: store.config) ?? tr("customize-custom") },
            set: { store.config = UICatalog.applyingNamedChoice("detection", $0, to: store.config) }
        )
    }

    /// The air composition, by preset name; editing anything after picking one makes it Custom.
    private var airPreset: Binding<String> {
        Binding(
            get: { UICatalog.namedChoice("air", in: store.config) ?? tr("customize-custom") },
            set: { store.config = UICatalog.applyingNamedChoice("air", $0, to: store.config) }
        )
    }

    /// The ringed planet's rings, lighting and moons, each in its own group.
    @ViewBuilder private var ringedSections: some View {
        Section {
            Picker(tr("control-ringedRingStyle"), selection: $store.config.ringedRingStyle) {
                ForEach(RingStyle.allCases) { Text($0.title).tag($0) }
            }
            SliderRow("ringedRingWidth", value: $store.config.ringedRingWidth)
            SliderRow("ringedRingDensity", value: $store.config.ringedRingDensity)
            if store.config.ringedRingStyle != .none && store.config.ringedRingStyle != .narrow {
                Toggle(tr("control-ringedSpokes"), isOn: $store.config.ringedSpokes)
                    .help(tr("control-ringedSpokes.help"))
            }
            SliderRow("ringedTilt", value: $store.config.ringedTilt)
            SliderRow("ringedRoll", value: $store.config.ringedRoll)
        } header: {
            GroupHeader(title: tr("customize-rings"))
        }
        Section {
            SliderRow("ringedSun", value: $store.config.ringedSun)
            SliderRow("ringedSunHeight", value: $store.config.ringedSunHeight)
        } header: {
            GroupHeader(title: tr("customize-lighting"))
        }
        Section {
            Stepper(tr("customize-moons-count", ["count": store.config.ringedMoonCount]), value: $store.config.ringedMoonCount, in: UICatalog.shared.stepper("ringedMoonCount"))
            SliderRow("ringedMoonSize", value: $store.config.ringedMoonSize)
            SliderRow("ringedMoonSpeed", value: $store.config.ringedMoonSpeed)
        } header: {
            GroupHeader(title: tr("customize-moons"))
        }
    }

    private func frameStar(zoom: Double, x: Double, top: Double) {
        store.config.starZoom = zoom
        store.config.starCenterX = x
        store.config.starLimbY = top
    }
}
