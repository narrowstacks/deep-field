import CDeepFieldCore
import Foundation

/// The log for bug reports, written by the core (core/src/log.rs) to
/// ~/Library/Logs/DeepField/deepfield.log, where the core's own panics go too. Simple logging
/// keeps errors, warnings and notable events; Verbose Logging adds detail. Errors, warnings and
/// events also go to the system log, as they always have.
///
/// Every line has the home folder shortened to ~ and latitude and longitude values hidden, and
/// nothing here logs Live Earth's place.
package enum Log {
    package enum Level: Int32 { case error = 1, warning, event, detail }

    private static let verboseKey = "verboseLogging"

    /// Troubleshooting's Verbose Logging, kept across launches.
    package static var verbose: Bool {
        get { UserDefaults.standard.bool(forKey: verboseKey) }
        set {
            UserDefaults.standard.set(newValue, forKey: verboseKey)
            df_log_set_verbose(newValue)
            event("verbose logging \(newValue ? "on" : "off")")
        }
    }

    /// Whether a message at `level` would be kept, for code that would do work to make one.
    package static func isOn(_ level: Level) -> Bool { df_log_enabled(level.rawValue) }

    package static func error(_ message: @autoclosure () -> String, file: String = #fileID, line: Int = #line) {
        write(.error, message, file, line)
    }

    package static func warning(_ message: @autoclosure () -> String, file: String = #fileID, line: Int = #line) {
        write(.warning, message, file, line)
    }

    /// Something notable: kept in the simple log.
    package static func event(_ message: @autoclosure () -> String, file: String = #fileID, line: Int = #line) {
        write(.event, message, file, line)
    }

    /// Detail, kept only with Verbose Logging on.
    package static func detail(_ message: @autoclosure () -> String, file: String = #fileID, line: Int = #line) {
        write(.detail, message, file, line)
    }

    private static func write(_ level: Level, _ message: () -> String, _ file: String, _ line: Int) {
        guard isOn(level) else { return }
        let text = message()
        if level != .detail { NSLog("DeepField: %@", text) }
        df_log(level.rawValue, "\(file):\(line)", text)
    }

    // MARK: Troubleshooting

    package static var folder: URL? { CoreCall.text(df_log_dir()).map { URL(fileURLWithPath: $0, isDirectory: true) } }
}
