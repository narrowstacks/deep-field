import CDeepFieldCore
import Foundation

/// The Rust core (ffi/ in the repo), shared with the Windows port. Data crosses as JSON in the
/// saved config's format; each call here wraps one function of `deepfield_core.h`.
enum Core {
    static var version: String { String(cString: df_core_version()) }

    /// The config as the core reads it: its saved JSON, loaded and written back out by Rust.
    static func normalized(_ configJSON: Data) -> Data? {
        call(configJSON, df_config_normalize)
    }

    /// The scene's color presets for a config, as JSON (`ColorPreset`).
    static func colorPresets(_ scene: String, _ configJSON: Data) -> Data? {
        guard let config = String(data: configJSON, encoding: .utf8) else { return nil }
        return scene.withCString { s in config.withCString { c in take(df_color_presets(s, c)) } }
    }

    /// The config with the scene's preset `name` applied; nil when there's no such preset.
    static func applyColorPreset(_ scene: String, _ name: String, _ configJSON: Data) -> Data? {
        guard let config = String(data: configJSON, encoding: .utf8) else { return nil }
        return scene.withCString { s in name.withCString { n in config.withCString { c in take(df_color_preset_apply(s, n, c)) } } }
    }

    /// Passes `input` as a C string and takes ownership of the string the core returns.
    private static func call(_ input: Data, _ f: (UnsafePointer<CChar>?) -> UnsafeMutablePointer<CChar>?) -> Data? {
        guard let text = String(data: input, encoding: .utf8) else { return nil }
        return text.withCString { take(f($0)) }
    }

    /// Copies out a string the core returned and frees it.
    private static func take(_ out: UnsafeMutablePointer<CChar>?) -> Data? {
        guard let out else { return nil }
        defer { df_string_free(out) }
        return Data(bytes: out, count: strlen(out))
    }
}
