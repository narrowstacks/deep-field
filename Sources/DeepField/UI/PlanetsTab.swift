import DeepFieldKit
import SwiftUI

/// The planet rows of the Scene section, for the scenes that have planets. The caller wraps
/// them in a section.
struct PlanetsGroup: View {
    @ObservedObject var store: ConfigStore

    var body: some View {
        Stepper("Planets: \(store.config.planetCount)", value: $store.config.planetCount, in: UICatalog.shared.stepper("planetCount"))
        SliderRow("planetSize", value: $store.config.planetSize)
        SliderRow("planetOrbitMinutes", value: $store.config.planetOrbitMinutes)
        LabeledContent("Arrangement") {
            Button("Shuffle") { store.config.planetSeed += 1 }
        }
        Toggle("Rings on some giants", isOn: $store.config.planetRings)
    }

    static let footer = "Around the black hole and wormhole, planets bend as they pass behind. Rings show only in those two scenes."
}
