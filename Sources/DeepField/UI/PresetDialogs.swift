import AppKit
import DeepFieldKit

// The preset dialogs and file panels, shared by the menu bar and the Customize window. Kept out
// of PresetStore so the store itself has no AppKit.
extension PresetStore {
    /// Asks for a name, then saves the current settings under it. Asks again before replacing one.
    func promptToSave() {
        let alert = NSAlert()
        alert.messageText = "Save Preset"
        alert.informativeText = "Save the current scene and its look under a name. Frame rate and lock screen settings aren't included."
        let field = NSTextField(frame: NSRect(x: 0, y: 0, width: 260, height: 24))
        field.placeholderString = "Preset name"
        field.stringValue = unusedName(ConfigStore.shared.config.scene.title)
        let place = Self.placeCheckbox
        field.frame.origin.y = 28
        let box = NSView(frame: NSRect(x: 0, y: 0, width: 260, height: 52))
        box.addSubview(field)
        box.addSubview(place)
        alert.accessoryView = box
        alert.addButton(withTitle: "Save")
        alert.addButton(withTitle: "Cancel")
        alert.window.initialFirstResponder = field
        NSApp.activate(ignoringOtherApps: true)
        while alert.runModal() == .alertFirstButtonReturn {
            let name = field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
            let final = name.isEmpty ? unusedName("Untitled") : name
            if let existing = named(final), !confirmReplace(existing) { continue }
            saveCurrent(as: final, includePlace: place.state == .on)
            return
        }
    }

    /// Off to start with, since the place can be this Mac's location.
    private static var placeCheckbox: NSButton {
        let box = NSButton(checkboxWithTitle: "Include Live Earth's place", target: nil, action: nil)
        box.frame = NSRect(x: 0, y: 0, width: 260, height: 20)
        box.toolTip = "The latitude and longitude Live Earth is centered on, which can be where you are"
        return box
    }

    private func confirmReplace(_ preset: UserPreset) -> Bool {
        let alert = NSAlert()
        alert.messageText = "Replace \u{201C}\(preset.name)\u{201D}?"
        alert.informativeText = "A preset with this name already exists. Replacing it can't be undone."
        // Cancel is the default button, so pressing Return twice never replaces a preset
        alert.addButton(withTitle: "Cancel")
        alert.addButton(withTitle: "Replace").hasDestructiveAction = true
        return alert.runModal() == .alertSecondButtonReturn
    }

    func promptToImport() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [Self.fileType, .json]
        panel.allowsMultipleSelection = true
        panel.message = "Choose Deep Field preset files to add."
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
            alert.messageText = "Couldn't import \(failed.joined(separator: ", "))"
            alert.informativeText = "That file isn't a Deep Field preset."
            alert.runModal()
        }
    }

    /// Exports a preset, or the current settings when `preset` is nil.
    func promptToExport(_ preset: UserPreset?) {
        let p = preset ?? UserPreset(name: current?.name ?? ConfigStore.shared.config.scene.title, config: ConfigStore.shared.config)
        let panel = NSSavePanel()
        panel.allowedContentTypes = [Self.fileType]
        panel.nameFieldStringValue = "\(p.name).\(Self.fileExtension)"
        panel.message = "Anyone with Deep Field can import this file."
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
        alert.messageText = "Delete \u{201C}\(preset.name)\u{201D}?"
        alert.informativeText = "Your current settings stay as they are."
        alert.addButton(withTitle: "Delete")
        alert.addButton(withTitle: "Cancel")
        alert.buttons.first?.hasDestructiveAction = true
        NSApp.activate(ignoringOtherApps: true)
        if alert.runModal() == .alertFirstButtonReturn { delete(preset) }
    }

    func promptToRename(_ preset: UserPreset) {
        let alert = NSAlert()
        alert.messageText = "Rename Preset"
        let field = NSTextField(frame: NSRect(x: 0, y: 0, width: 260, height: 24))
        field.stringValue = preset.name
        alert.accessoryView = field
        alert.addButton(withTitle: "Rename")
        alert.addButton(withTitle: "Cancel")
        alert.window.initialFirstResponder = field
        NSApp.activate(ignoringOtherApps: true)
        while alert.runModal() == .alertFirstButtonReturn {
            if rename(preset, to: field.stringValue) { return }
            let problem = NSAlert()
            problem.messageText = "That name can't be used"
            problem.informativeText = named(field.stringValue) == nil
                ? "Enter a name for the preset." : "Another preset already has that name."
            problem.runModal()
        }
    }
}
