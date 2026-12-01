import AppKit
import CDeepFieldCore
import Metal

/// The log for bug reports, written by the core (core/src/log.rs) to
/// ~/Library/Logs/DeepField/deepfield.log, where the core's own panics go too. Simple logging
/// keeps errors, warnings and notable events; Verbose Logging adds detail. Errors, warnings and
/// events also go to the system log, as they always have.
///
/// Every line has the home folder shortened to ~ and latitude and longitude values hidden, and
/// nothing here logs Live Earth's place.
enum Log {
    enum Level: Int32 { case error = 1, warning, event, detail }

    private static let verboseKey = "verboseLogging"

    /// Troubleshooting's Verbose Logging, kept across launches.
    static var verbose: Bool {
        get { UserDefaults.standard.bool(forKey: verboseKey) }
        set {
            UserDefaults.standard.set(newValue, forKey: verboseKey)
            df_log_set_verbose(newValue)
            event("verbose logging \(newValue ? "on" : "off")")
        }
    }

    /// Whether a message at `level` would be kept, for code that would do work to make one.
    static func isOn(_ level: Level) -> Bool { df_log_enabled(level.rawValue) }

    /// Starts the file. Only the app itself calls this, so the command line and the dev flags
    /// don't add to someone's log.
    static func start() {
        _ = CoreCall.text(df_log_start("app", verbose))
        event("Deep Field \(CLI.version) started on \(system)")
    }

    static func error(_ message: @autoclosure () -> String, file: String = #fileID, line: Int = #line) {
        write(.error, message, file, line)
    }

    static func warning(_ message: @autoclosure () -> String, file: String = #fileID, line: Int = #line) {
        write(.warning, message, file, line)
    }

    /// Something notable: kept in the simple log.
    static func event(_ message: @autoclosure () -> String, file: String = #fileID, line: Int = #line) {
        write(.event, message, file, line)
    }

    /// Detail, kept only with Verbose Logging on.
    static func detail(_ message: @autoclosure () -> String, file: String = #fileID, line: Int = #line) {
        write(.detail, message, file, line)
    }

    private static func write(_ level: Level, _ message: () -> String, _ file: String, _ line: Int) {
        guard isOn(level) else { return }
        let text = message()
        if level != .detail { NSLog("DeepField: %@", text) }
        df_log(level.rawValue, "\(file):\(line)", text)
    }

    // MARK: Troubleshooting

    static var folder: URL? { CoreCall.text(df_log_dir()).map { URL(fileURLWithPath: $0, isDirectory: true) } }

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
        guard let json = try? JSONSerialization.data(withJSONObject: info),
              let text = CoreCall.text(df_log_diagnostics(String(decoding: json, as: UTF8.self))) else {
            warning("couldn't make the diagnostics")
            return
        }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }
}
