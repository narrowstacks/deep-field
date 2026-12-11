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
                Toggle(tr("customize-separate", ["scene": scene.title]), isOn: $store.config.sceneHasOwnImage)
                    .help(tr("customize-separate.help"))
            } footer: {
                GroupFooter(own
                    ? tr("customize-separate-on", ["scene": scene.title])
                    : tr("customize-separate-off"))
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
                    GroupHeader(title: tr("customize-tone"))
                    Spacer()
                    Button(tr("customize-reset")) { store.config.resetImage() }
                        .controlSize(.small)
                        .accessibilityLabel(tr("customize-reset-image"))
                        .accessibilityInputLabels([tr("customize-reset"), tr("customize-reset-image")])   // the shown word first, for Voice Control
                        .help(tr("customize-reset-image.help"))
                }
            } footer: {
                GroupFooter(tr("customize-tone-note"))
            }
            Section {
                SliderRow("bloom", value: c.bloom)
                SliderRow("bloomRadius", value: c.bloomRadius)
                SliderRow("bloomThreshold", value: c.bloomThreshold)
            } header: {
                GroupHeader(title: tr("customize-glow"))
            } footer: {
                GroupFooter(tr("customize-glow-note"))
            }
            Section {
                // label plus seven segments doesn't fit one row here, so the titles sit above, hidden
                // from VoiceOver since the pickers say them too
                VStack(alignment: .leading, spacing: 6) {
                    Text(tr("phone-pixel-size")).accessibilityHidden(true)
                    Picker(tr("phone-pixel-size"), selection: $store.config.pixelSize) {
                        ForEach(WallpaperConfig.pixelSizes.including(store.config.pixelSize), id: \.self) { Text(tr("tray-pixels", ["size": $0])).tag($0) }
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                }
                VStack(alignment: .leading, spacing: 6) {
                    Text(tr("customize-levels")).accessibilityHidden(true)
                    Picker(tr("customize-levels"), selection: $store.config.levels) {
                        // 32 and 64 match the welcome guide's Smooth look. The current value is
                        // always listed so a level set elsewhere (a preset, Shortcuts) stays selectable.
                        ForEach([2, 3, 4, 5, 6, 8, 16, 32, 64].including(store.config.levels), id: \.self) {
                            Text("\($0)").tag($0)
                        }
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                }
                Picker(tr("control-dither"), selection: $store.config.dither) {
                    ForEach(DitherPattern.allCases) { Text($0.title).tag($0) }
                }
            } header: {
                GroupHeader(title: tr("customize-pixels"))
            }
        }
        .formStyle(.grouped)
        .scrollContentBackground(.hidden)
        .sliderVisibility(for: store.config)
    }
}
