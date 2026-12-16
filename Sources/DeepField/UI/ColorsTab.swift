import DeepFieldKit
import SwiftUI

/// One color per row: the inspector is too narrow for pickers side by side.
struct ColorRow: View {
    let title: String
    let selection: Binding<Color>

    init(_ title: String, _ selection: Binding<Color>) {
        self.title = title
        self.selection = selection
    }

    var body: some View {
        ColorPicker(title, selection: selection, supportsOpacity: false)
    }
}

extension ConfigStore {
    /// A color picker binding for a palette color.
    func color(palette kp: WritableKeyPath<PaletteConfig, RGB>) -> Binding<Color> {
        color((\WallpaperConfig.palette).appending(path: kp))
    }
}

/// Only the colors the selected scene actually draws with. Each color is what that part shows
/// where it's typically lit.
struct SceneColors: View {
    @ObservedObject var store: ConfigStore

    private var scene: SceneKind { store.config.scene }

    /// Scenes whose look comes from the shared palette, so its presets mean something there.
    private var usesPalette: Bool {
        switch scene {
        case .blackHole, .wormhole: true
        case .tidalDisruption: store.config.tdeDiskColors == .palette
        default: false
        }
    }

    /// False when the scene has no colors of its own to show, so the group can be left out.
    static func hasContent(_ c: WallpaperConfig) -> Bool {
        switch c.scene {
        case .binary, .trinary, .stellarSurface, .liveEarth, .earthFromMoon, .liveMoon: false
        case .pulsar: c.pulsarBeams != .none || c.pulsarFieldLines || c.pulsarRing || c.pulsarNebula
        default: true
        }
    }

    var body: some View {
        if usesPalette {
            PalettePresets(store: store)
        } else {
            let presets = ColorPreset.all(for: scene, in: store.config)
            if !presets.isEmpty {
                SwatchGrid(items: presets.map { preset in
                    .init(name: preset.name, swatches: preset.swatches, selected: preset.matches) {
                        ColorPreset.apply(preset.name, for: scene, to: &store.config)
                    }
                })
            }
        }
        sceneRows
    }

    @ViewBuilder private var diskRows: some View {
        ColorRow(tr("control-palette-receding"), store.color(palette: \.receding))
        ColorRow(tr("control-palette-approaching"), store.color(palette: \.approaching))
        ColorRow(tr("control-palette-core"), store.color(palette: \.core))
    }

    @ViewBuilder private var sceneRows: some View {
        switch scene {
        case .blackHole:
            diskRows
            ColorRow(tr("control-palette-ring"), store.color(palette: \.ring))
        case .tidalDisruption:
            Picker(tr("control-tdeDiskColors"), selection: $store.config.tdeDiskColors) {
                ForEach(TDEDiskColors.allCases) { Text($0.title).tag($0) }
            }
            if store.config.tdeDiskColors == .palette { diskRows }
            ColorRow(tr("control-palette-ring"), store.color(palette: \.ring))
            if store.config.tdeJets { ColorRow(tr("control-tdeJetColor"), store.color(\.tdeJetColor)) }
        case .wormhole:
            ColorRow(tr("control-palette-ring.wormhole"), store.color(palette: \.ring))
            ColorRow(tr("control-palette-farA"), store.color(palette: \.farA))
            ColorRow(tr("control-palette-farB"), store.color(palette: \.farB))
        case .galaxy:
            ColorRow(tr("control-palette-galaxyCore"), store.color(palette: \.galaxyCore))
            ColorRow(tr("control-palette-galaxyArms"), store.color(palette: \.galaxyArms))
            ColorRow(tr("control-palette-galaxyNebula"), store.color(palette: \.galaxyNebula))
            ColorRow(tr("control-palette-galaxyDust"), store.color(palette: \.galaxyDust))
        case .pulsar:
            let c = store.config
            if c.pulsarBeams != .none { ColorRow(tr("control-pulsarBeamColor"), store.color(\.pulsarBeamColor)) }
            if c.pulsarFieldLines { ColorRow(tr("control-pulsarFieldColor"), store.color(\.pulsarFieldColor)) }
            if c.pulsarRing { ColorRow(tr("control-pulsarRingColor"), store.color(\.pulsarRingColor)) }
            if c.pulsarNebula { ColorRow(tr("control-pulsarNebulaColor"), store.color(\.pulsarNebulaColor)) }
        case .gasGiant:
            ColorRow(tr("control-gasZone"), store.color(\.gasZone))
            ColorRow(tr("control-gasBelt"), store.color(\.gasBelt))
            ColorRow(tr("control-gasStorm"), store.color(\.gasStorm))
        case .protoplanetaryDisk:
            ColorRow(tr("control-protoDustColor"), store.color(\.protoDustColor))
            ColorRow(tr("control-protoGasColor"), store.color(\.protoGasColor))
            ColorRow(tr("control-protoStarColor"), store.color(\.protoStarColor))
            if store.config.protoJets { ColorRow(tr("control-protoJetColor"), store.color(\.protoJetColor)) }
        case .blackHoleMerger:
            ColorRow(tr("control-bbhRingColor"), store.color(\.bbhRingColor))
            if store.config.bbhModel != .stellar {
                let gas = store.config.bbhModel != .intermediate
                ColorRow(gas ? tr("control-bbhHot") : tr("control-bbhHot.stars"), store.color(\.bbhHot))
                ColorRow(gas ? tr("control-bbhCool") : tr("control-bbhCool.stars"), store.color(\.bbhCool))
            }
        case .neutronMerger:
            ColorRow(tr("control-mergerStarColor"), store.color(\.mergerStarColor))
            ColorRow(tr("control-mergerHot"), store.color(\.mergerHot))
            ColorRow(tr("control-mergerCool"), store.color(\.mergerCool))
        case .dysonSwarm:
            ColorRow(tr("control-dysonPanelA"), store.color(\.dysonPanelA))
            ColorRow(tr("control-dysonPanelB"), store.color(\.dysonPanelB))
            ColorRow(tr("control-dysonHeat"), store.color(\.dysonHeat))
        case .roguePlanet:
            ColorRow(tr("control-rogueAuroraLow"), store.color(\.rogueAuroraLow))
            ColorRow(tr("control-rogueAuroraHigh"), store.color(\.rogueAuroraHigh))
            ColorRow(tr("control-rogueRiftColor"), store.color(\.rogueRiftColor))
        case .eclipse:
            ColorRow(tr("control-eclipseCoronaColor"), store.color(\.eclipseCoronaColor))
            ColorRow(tr("control-eclipseProminenceColor"), store.color(\.eclipseProminenceColor))
            if store.config.eclipseLandscape { ColorRow(tr("control-eclipseGroundColor"), store.color(\.eclipseGroundColor)) }
            if store.config.eclipseSkyBody != .none { ColorRow(tr("control-eclipsePlanetColor"), store.color(\.eclipsePlanetColor)) }
        case .auroraOrbit:
            ColorRow(tr("control-auroraGreen"), store.color(\.auroraGreen))
            ColorRow(tr("control-auroraRed"), store.color(\.auroraRed))
            ColorRow(tr("control-auroraFringe"), store.color(\.auroraFringe))
            ColorRow(tr("control-auroraCityColor"), store.color(\.auroraCityColor))
        case .ringedPlanet:
            ColorRow(tr("control-ringedBandLight"), store.color(\.ringedBandLight))
            ColorRow(tr("control-ringedBandDark"), store.color(\.ringedBandDark))
            if store.config.ringedRingStyle != .none { ColorRow(tr("control-ringedRingColor"), store.color(\.ringedRingColor)) }
        case .planetaryNebula:
            ColorRow(tr("control-planetaryInnerColor"), store.color(\.planetaryInnerColor))
            ColorRow(tr("control-planetaryRimColor"), store.color(\.planetaryRimColor))
            if store.config.planetaryHalo { ColorRow(tr("control-planetaryHaloColor"), store.color(\.planetaryHaloColor)) }
        case .comet:
            ColorRow(tr("control-cometIonColor"), store.color(\.cometIonColor))
            ColorRow(tr("control-cometDustColor"), store.color(\.cometDustColor))
        case .nebula:
            ColorRow(tr("control-nebulaHa"), store.color(\.nebulaHa))
            ColorRow(tr("control-nebulaOIII"), store.color(\.nebulaOIII))
            ColorRow(tr("control-nebulaSII"), store.color(\.nebulaSII))
        case .quasar:
            ColorRow(tr("control-quasarJetColor"), store.color(\.quasarJetColor))
            ColorRow(tr("control-quasarLobeColor"), store.color(\.quasarLobeColor))
        case .binary, .trinary, .stellarSurface, .liveEarth, .earthFromMoon, .liveMoon:
            EmptyView()
        }
    }
}

/// The palette presets. They leave the galaxy scene's colors alone, which have presets of their own.
struct PalettePresets: View {
    @ObservedObject var store: ConfigStore

    var body: some View {
        SwatchGrid(items: PaletteConfig.presets.map { name, preset in
            var palette = preset
            let current = store.config.palette
            palette.galaxyCore = current.galaxyCore
            palette.galaxyArms = current.galaxyArms
            palette.galaxyNebula = current.galaxyNebula
            palette.galaxyDust = current.galaxyDust
            return .init(name: name, swatches: [preset.receding, preset.core, preset.approaching, preset.nebulaA],
                         selected: current == palette) { store.config.palette = palette }
        })
    }
}

/// Color presets as swatch buttons, three to a row.
struct SwatchGrid: View {
    struct Item {
        let name: String
        let swatches: [RGB]
        let selected: Bool
        let apply: () -> Void
    }

    let items: [Item]

    var body: some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 6), count: 3), spacing: 6) {
            ForEach(items, id: \.name) { item in
                Button(action: item.apply) {
                    HStack(spacing: 6) {
                        HStack(spacing: 0) {
                            ForEach(item.swatches.indices, id: \.self) { i in
                                Rectangle().fill(Color(nsColor: item.swatches[i].nsColor)).frame(width: 10, height: 10)
                            }
                        }
                        Text(item.name).font(.caption).lineLimit(1).minimumScaleFactor(0.8)
                        Spacer(minLength: 0)
                    }
                    .padding(6)
                    .background(Color.white.opacity(0.06))
                    .overlay(Rectangle().stroke(item.selected ? Color.accentColor : Theme.hairline,
                                                lineWidth: item.selected ? 2 : 1))
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(tr("customize-swatch-label", ["name": item.name]))
                .accessibilityInputLabels([item.name, tr("customize-swatch-label", ["name": item.name])])   // the shown name first, for Voice Control
                .accessibilityAddTraits(item.selected ? [.isSelected] : [])
            }
        }
    }
}

/// The background sky every scene shares.
struct SkyColors: View {
    @ObservedObject var store: ConfigStore

    var body: some View {
        ColorRow(tr("control-palette-nebulaA"), store.color(palette: \.nebulaA))
        ColorRow(tr("control-palette-nebulaB"), store.color(palette: \.nebulaB))
        ColorRow(tr("control-palette-galaxy"), store.color(palette: \.galaxy))
        ColorRow(tr("control-palette-starWarm"), store.color(palette: \.starWarm))
        ColorRow(tr("control-palette-starCool"), store.color(palette: \.starCool))
    }
}
