import AppKit
import DeepFieldKit
import Metal

// The parts of the log only the Mac app uses (starting the file, Finder, the clipboard, the GPU
// list), kept apart so Log itself has no AppKit.
extension Log {
    /// Starts the file. Only the app itself calls this, so the command line and the dev flags
    /// don't add to someone's log.
    static func start() {
        _ = Core.logStart("app", verbose: verbose)
        event("Deep Field \(CLI.version) started on \(system)")
    }

    /// Opens the log folder in Finder with the current file selected.
    static func show() {
        guard let folder else { return }
        let file = folder.appendingPathComponent("deepfield.log")
        if FileManager.default.fileExists(atPath: file.path) {
            NSWorkspace.shared.activateFileViewerSelecting([file])
        } else {
            NSWorkspace.shared.open(folder)
        }
    }

    /// "macOS Version 26.1 (Build 25B78), Mac16,10"
    static var system: String {
        var size = 0
        sysctlbyname("hw.model", nil, &size, nil, 0)
        var model = [CChar](repeating: 0, count: max(size, 1))
        sysctlbyname("hw.model", &model, &size, nil, 0)
        return "macOS \(ProcessInfo.processInfo.operatingSystemVersionString), \(String(cString: model))"
    }

    /// Copy Diagnostics: the version, system, GPUs, `facts` (the app's state), a settings summary
    /// and the recent log, on the clipboard.
    static func copyDiagnostics(facts: [(String, String)], config: WallpaperConfig) {
        let gpus = MTLCopyAllDevices().map(\.name)
        var info: [String: Any] = [
            "app": "Deep Field \(CLI.version)",
            "system": system,
            "gpu": gpus.isEmpty ? "none found" : gpus.joined(separator: ", "),
            "facts": facts.map { [$0.0, $0.1] },
        ]
        if let data = try? JSONEncoder().encode(config), let object = try? JSONSerialization.jsonObject(with: data) {
            info["config"] = object
        }
        guard let json = try? JSONSerialization.data(withJSONObject: info) else {
            warning("couldn't make the diagnostics")
            return
        }
        // nil is logged by the call
        guard let text = Core.logDiagnostics(String(decoding: json, as: UTF8.self)) else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }
}
