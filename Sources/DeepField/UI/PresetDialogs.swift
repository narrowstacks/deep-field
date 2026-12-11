import AppKit
import DeepFieldKit

// The preset dialogs and file panels, shared by the menu bar and the Customize window. Kept out
// of PresetStore so the store itself has no AppKit.
extension PresetStore {
    /// Asks for a name, then saves the current settings under it. Asks again before replacing one.
    func promptToSave() {
        let alert = NSAlert()
        alert.messageText = tr("preset-save-title")
        alert.informativeText = tr("preset-save-note")
        let field = NSTextField(frame: NSRect(x: 0, y: 0, width: 260, height: 24))
        field.placeholderString = tr("preset-name")
        field.stringValue = unusedName(ConfigStore.shared.config.scene.title)
        let place = Self.placeCheckbox
        field.frame.origin.y = 28
        let box = NSView(frame: NSRect(x: 0, y: 0, width: 260, height: 52))
        box.addSubview(field)
        box.addSubview(place)
        alert.accessoryView = box
        alert.addButton(withTitle: tr("preset-save"))
        alert.addButton(withTitle: tr("customize-cancel"))
        alert.window.initialFirstResponder = field
        NSApp.activate(ignoringOtherApps: true)
        while alert.runModal() == .alertFirstButtonReturn {
            let name = field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
            let final = name.isEmpty ? unusedName(tr("preset-untitled")) : name
            if let existing = named(final), !confirmReplace(existing) { continue }
            saveCurrent(as: final, includePlace: place.state == .on)
            return
        }
    }

    /// Off to start with, since the place can be this Mac's location.
    private static var placeCheckbox: NSButton {
        let box = NSButton(checkboxWithTitle: tr("preset-include-place"), target: nil, action: nil)
        box.frame = NSRect(x: 0, y: 0, width: 260, height: 20)
        box.toolTip = tr("preset-include-place.help")
        return box
    }

    private func confirmReplace(_ preset: UserPreset) -> Bool {
        let alert = NSAlert()
        alert.messageText = tr("preset-replace-title", ["name": preset.name])
        alert.informativeText = tr("preset-replace-note")
        // Cancel is the default button, so pressing Return twice never replaces a preset
        alert.addButton(withTitle: tr("customize-cancel"))
        alert.addButton(withTitle: tr("preset-replace")).hasDestructiveAction = true
        return alert.runModal() == .alertSecondButtonReturn
    }

    func promptToImport() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [Self.fileType, .json]
        panel.allowsMultipleSelection = true
        panel.message = tr("preset-import-prompt")
        NSApp.activate(ignoringOtherApps: true)
        guard panel.runModal() == .OK else { return }
        var failed: [String] = []
        var last: UserPreset?
        for url in panel.urls {
            do { last = try importFile(url) } catch { failed.append(url.lastPathComponent) }
        }
        if panel.urls.count == 1, let last { apply(last) }
        if !failed.isEmpty {
            let alert = NSAlert()
            alert.messageText = tr("mac-import-failed", ["files": failed.joined(separator: ", ")])
            alert.informativeText = tr("mac-preset-dialogs-that-file-isn-t-a")
            alert.runModal()
        }
    }

    /// Exports a preset, or the current settings when `preset` is nil.
    func promptToExport(_ preset: UserPreset?) {
        let p = preset ?? UserPreset(name: current?.name ?? ConfigStore.shared.config.scene.title, config: ConfigStore.shared.config)
        let panel = NSSavePanel()
        panel.allowedContentTypes = [Self.fileType]
        panel.nameFieldStringValue = "\(p.name).\(Self.fileExtension)"
        panel.message = tr("preset-export-note")
        let place = Self.placeCheckbox
        place.setFrameOrigin(NSPoint(x: 20, y: 10))
        let box = NSView(frame: NSRect(x: 0, y: 0, width: 300, height: 40))
        box.addSubview(place)
        panel.accessoryView = box
        NSApp.activate(ignoringOtherApps: true)
        guard panel.runModal() == .OK, let url = panel.url,
              let data = Self.fileData(for: p, includePlace: place.state == .on) else { return }
        do {
            try data.write(to: url, options: .atomic)
        } catch {
            NSAlert(error: error).runModal()
        }
    }

    func confirmDelete(_ preset: UserPreset) {
        let alert = NSAlert()
        alert.messageText = tr("preset-delete-title", ["name": preset.name])
        alert.informativeText = tr("preset-delete-note")
        alert.addButton(withTitle: tr("preset-delete"))
        alert.addButton(withTitle: tr("customize-cancel"))
        alert.buttons.first?.hasDestructiveAction = true
        NSApp.activate(ignoringOtherApps: true)
        if alert.runModal() == .alertFirstButtonReturn { delete(preset) }
    }

    func promptToRename(_ preset: UserPreset) {
        let alert = NSAlert()
        alert.messageText = tr("preset-rename-title")
        let field = NSTextField(frame: NSRect(x: 0, y: 0, width: 260, height: 24))
        field.stringValue = preset.name
        alert.accessoryView = field
        alert.addButton(withTitle: tr("preset-rename"))
        alert.addButton(withTitle: tr("customize-cancel"))
        alert.window.initialFirstResponder = field
        NSApp.activate(ignoringOtherApps: true)
        while alert.runModal() == .alertFirstButtonReturn {
            if rename(preset, to: field.stringValue) { return }
            let problem = NSAlert()
            problem.messageText = tr("mac-preset-dialogs-that-name-can-t-be")
            problem.informativeText = named(field.stringValue) == nil
                ? tr("preset-name-empty") : tr("preset-name-taken")
            problem.runModal()
        }
    }
}
