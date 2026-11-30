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

    /// Passes `input` as a C string and takes ownership of the string the core returns.
    private static func call(_ input: Data, _ f: (UnsafePointer<CChar>?) -> UnsafeMutablePointer<CChar>?) -> Data? {
        guard let text = String(data: input, encoding: .utf8) else { return nil }
        return text.withCString { arg in
            guard let out = f(arg) else { return nil }
            defer { df_string_free(out) }
            return Data(bytes: out, count: strlen(out))
        }
    }
}
