import DeepFieldKit
import SwiftUI

/// How every scene's light becomes pixels: tone and glow before the dither, then the dither.
struct ImageTab: View {
    @ObservedObject var store: ConfigStore

    var body: some View {
        let c = $store.config
        let scene = store.config.scene
        let own = store.config.sceneHasOwnImage
        Form {
            Section {
                Toggle("Separate settings for \(scene.title)", isOn: $store.config.sceneHasOwnImage)
                    .help("Give this scene its own tone, glow and pixel look. Turning it off goes back to the shared settings.")
            } footer: {
                GroupFooter(own
                    ? "These settings apply only to \(scene.title). Other scenes keep the shared ones."
                    : "These settings are shared by every scene that doesn't have its own.")
            }
            Section {
                SliderRow("saturation", value: c.saturation)
                SliderRow("brightness", value: c.brightness)
                SliderRow("contrast", value: c.contrast)
                SliderRow("blackPoint", value: c.blackPoint)
                SliderRow("highlights", value: c.highlights)
                SliderRow("vignette", value: c.vignette)
            } header: {
                HStack {
                    GroupHeader(title: "Tone")
                    Spacer()
                    Button("Reset") { store.config.resetImage() }
                        .controlSize(.small)
                        .accessibilityLabel("Reset tone and glow")
                        .accessibilityInputLabels(["Reset", "Reset tone and glow"])   // the shown word first, for Voice Control
                        .help("Puts tone and glow back to their defaults")
                }
            } footer: {
                GroupFooter("Applied before the dither, so the result stays pixel-dithered.")
            }
            Section {
                SliderRow("bloom", value: c.bloom)
                SliderRow("bloomRadius", value: c.bloomRadius)
                SliderRow("bloomThreshold", value: c.bloomThreshold)
            } header: {
                GroupHeader(title: "Glow")
            } footer: {
                GroupFooter("Adds a glow around bright light. Off uses no extra power.")
            }
            Section {
                // label plus seven segments doesn't fit one row here, so the titles sit above, hidden
                // from VoiceOver since the pickers say them too
                VStack(alignment: .leading, spacing: 6) {
                    Text("Pixel size").accessibilityHidden(true)
                    Picker("Pixel size", selection: $store.config.pixelSize) {
                        ForEach(WallpaperConfig.pixelSizes.including(store.config.pixelSize), id: \.self) { Text("\($0) px").tag($0) }
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                }
                VStack(alignment: .leading, spacing: 6) {
                    Text("Color levels per channel").accessibilityHidden(true)
                    Picker("Color levels per channel", selection: $store.config.levels) {
                        // 32 and 64 match the welcome guide's Smooth look. The current value is
                        // always listed so a level set elsewhere (a preset, Shortcuts) stays selectable.
                        ForEach([2, 3, 4, 5, 6, 8, 16, 32, 64].including(store.config.levels), id: \.self) {
                            Text("\($0)").tag($0)
                        }
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                }
                Picker("Dither pattern", selection: $store.config.dither) {
                    ForEach(DitherPattern.allCases) { Text($0.title).tag($0) }
                }
            } header: {
                GroupHeader(title: "Pixels")
            }
        }
        .formStyle(.grouped)
        .scrollContentBackground(.hidden)
        .sliderVisibility(for: store.config)
    }
}
