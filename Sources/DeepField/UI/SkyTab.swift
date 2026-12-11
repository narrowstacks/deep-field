import DeepFieldKit
import SwiftUI

/// The background sky and its events, shared by every scene but one that draws the real sky.
struct SkyTab: View {
    @ObservedObject var store: ConfigStore

    private var scene: SceneKind { store.config.scene }

    var body: some View {
        Form {
            if scene.drawsRealSky {
                Section {
                    Text(tr("customize-real-sky-note", ["scene": scene.title]))
                        .foregroundStyle(.secondary)
                }
            } else {
                controls
            }
        }
        .formStyle(.grouped)
        .scrollContentBackground(.hidden)
        .sliderVisibility(for: store.config)
    }

    private func showMe(_ kind: EventSchedule.Kind, _ name: String) {
        if let reason = store.hiddenReason(kind) {
            StageStatus.shared.flash(reason)
        } else {
            store.demo(kind)
            StageStatus.shared.flash(tr("customize-demo-started", ["name": name]))
        }
    }

    @ViewBuilder private var controls: some View {
        Section {
            SliderRow("starDensity", value: $store.config.starDensity)
            SliderRow("nebula", value: $store.config.nebula)
            Toggle(tr("control-galaxies"), isOn: $store.config.galaxies)
            Toggle(tr("control-milkyWay"), isOn: $store.config.milkyWay)
                .help(tr("control-milkyWay.help"))
            LabeledContent(tr("mac-sky-tab-star-field")) {
                HStack {
                    TextField(tr("mac-scene-tab-seed"), value: $store.config.skySeed, format: .number.grouping(.never))
                        .labelsHidden()
                        .textFieldStyle(.roundedBorder)
                        .multilineTextAlignment(.trailing)
                        .frame(width: 80)
                        .fixedSize(horizontal: true, vertical: false)
                        .help(tr("mac-sky-tab-each-number-is-a-different"))
                    Button(tr("customize-randomize")) { store.config.skySeed = Int.random(in: 1...999_999) }
                    if store.config.skySeed != 0 {
                        Button(tr("customize-original")) { store.config.skySeed = 0 }
                    }
                }
            }
        } header: {
            GroupHeader(title: tr("customize-background"))
        }
        Section {
            SkyColors(store: store)
        } header: {
            GroupHeader(title: tr("customize-colors"))
        }
        Section {
            FrequencyRow(title: tr("control-twinkles"), value: $store.config.twinkles)
            SliderRow("twinkleBrightness", value: $store.config.twinkleBrightness)
            SliderRow("twinkleSpeed", value: $store.config.twinkleSpeed)
            Toggle(tr("control-pulsars"), isOn: $store.config.pulsars)
                .help(tr("control-pulsars.help"))
            FrequencyRow(title: tr("customize-supernovae"), value: $store.config.supernovae) {
                showMe(EventSchedule.supernova, tr("event-supernova"))
            }
            FrequencyRow(title: tr("customize-comets"), value: $store.config.comets) {
                showMe(EventSchedule.comet, tr("event-comet"))
            }
        } header: {
            GroupHeader(title: tr("customize-events"))
        } footer: {
            GroupFooter(tr("customize-sky-events-note"))
        }
    }
}
