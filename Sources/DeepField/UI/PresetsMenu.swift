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
                Text(tr("tray-no-presets"))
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
            Button(tr("preset-save-current")) { presets.promptToSave() }
            Button(tr("preset-import")) { presets.promptToImport() }
            Menu(tr("preset-export")) {
                Button(tr("preset-export-current")) { presets.promptToExport(nil) }
                if !presets.presets.isEmpty {
                    Divider()
                    ForEach(presets.presets) { p in Button(tr("preset-named-item", ["name": p.name])) { presets.promptToExport(p) } }
                }
            }
            if !presets.presets.isEmpty {
                Menu(tr("preset-rename")) {
                    ForEach(presets.presets) { p in Button(tr("preset-named-item", ["name": p.name])) { presets.promptToRename(p) } }
                }
                Menu(tr("preset-include-place-menu")) {
                    ForEach(presets.presets) { p in
                        Toggle(p.name, isOn: Binding(get: { p.includesPlace },
                                                     set: { presets.setIncludesPlace($0, for: p) }))
                    }
                }
                Menu(tr("preset-delete")) {
                    ForEach(presets.presets) { p in Button(tr("preset-named-item", ["name": p.name])) { presets.confirmDelete(p) } }
                }
            }
        } label: {
            Label(currentPreset?.name ?? tr("tray-presets"), systemImage: "square.stack")
                .lineLimit(1)
                .truncationMode(.tail)
                // on the label, since on the menu its icon's name is read instead
                .accessibilityLabel(tr("tray-presets"))
        }
        .menuStyle(.borderlessButton)
        .accessibilityValue(currentPreset?.name ?? "")
        // on the menu, since the label's don't reach it. Voice Control goes by the shown name first.
        .accessibilityInputLabels(currentPreset.map { [$0.name, tr("tray-presets")] } ?? [tr("tray-presets")])
        .help(tr("preset-menu.help"))
    }
}
