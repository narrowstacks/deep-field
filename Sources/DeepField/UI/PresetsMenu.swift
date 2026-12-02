import DeepFieldKit
import SwiftUI

/// The Customize window's Presets menu: apply a saved preset, save the current settings,
/// import and export `.deepfield` files, rename or delete.
struct PresetsMenu: View {
    @ObservedObject private var presets = PresetStore.shared
    @ObservedObject private var store = ConfigStore.shared

    var body: some View {
        let current = presets.current
        ViewThatFits(in: .horizontal) {
            presetsMenuContent(current)
                .fixedSize()
            presetsMenuContent(current)
        }
        .id(current?.name ?? "")
    }

    @ViewBuilder
    private func presetsMenuContent(_ currentPreset: UserPreset?) -> some View {
        Menu {
            if presets.presets.isEmpty {
                Text("No saved presets yet")
            } else {
                ForEach(presets.presets) { preset in
                    Button { presets.apply(preset) } label: {
                        if preset.id == currentPreset?.id {
                            Label(preset.name, systemImage: "checkmark")
                        } else {
                            Text(preset.name)
                        }
                    }
                }
            }
            // entries or a whole list that didn't load, which saving leaves as they are, or a failed save
            if let note = presets.note { Text(note) }
            Divider()
            Button("Save Current Settings as Preset…") { presets.promptToSave() }
            Button("Import Preset…") { presets.promptToImport() }
            Menu("Export") {
                Button("Current Settings…") { presets.promptToExport(nil) }
                if !presets.presets.isEmpty {
                    Divider()
                    ForEach(presets.presets) { p in Button("\(p.name)…") { presets.promptToExport(p) } }
                }
            }
            if !presets.presets.isEmpty {
                Menu("Rename") {
                    ForEach(presets.presets) { p in Button("\(p.name)…") { presets.promptToRename(p) } }
                }
                Menu("Include Live Earth's Place") {
                    ForEach(presets.presets) { p in
                        Toggle(p.name, isOn: Binding(get: { p.includesPlace },
                                                     set: { presets.setIncludesPlace($0, for: p) }))
                    }
                }
                Menu("Delete") {
                    ForEach(presets.presets) { p in Button("\(p.name)…") { presets.confirmDelete(p) } }
                }
            }
        } label: {
            Label(currentPreset?.name ?? "Presets", systemImage: "square.stack")
                .lineLimit(1)
                .truncationMode(.tail)
                // on the label, since on the menu its icon's name is read instead
                .accessibilityLabel("Presets")
        }
        .menuStyle(.borderlessButton)
        .accessibilityValue(currentPreset?.name ?? "")
        // on the menu, since the label's don't reach it. Voice Control goes by the shown name first.
        .accessibilityInputLabels(currentPreset.map { [$0.name, "Presets"] } ?? ["Presets"])
        .help("Save, apply, import and export your customizations")
    }
}
