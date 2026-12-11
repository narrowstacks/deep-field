import DeepFieldKit
import SwiftUI

/// The planet rows of the Scene section, for the scenes that have planets. The caller wraps
/// them in a section.
struct PlanetsGroup: View {
    @ObservedObject var store: ConfigStore

    var body: some View {
        Stepper(tr("customize-planet-count", ["count": store.config.planetCount]), value: $store.config.planetCount, in: UICatalog.shared.stepper("planetCount"))
        SliderRow("planetSize", value: $store.config.planetSize)
        SliderRow("planetOrbitMinutes", value: $store.config.planetOrbitMinutes)
        LabeledContent(tr("customize-arrangement")) {
            Button(tr("customize-shuffle")) { store.config.planetSeed += 1 }
        }
        Toggle(tr("control-planetRings"), isOn: $store.config.planetRings)
    }

    static let footer = tr("customize-planets-note")
}
