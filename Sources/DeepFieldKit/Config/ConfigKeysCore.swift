import CDeepFieldCore
import Foundation

package struct CLIError: Error {
    package let message: String
    package init(_ message: String) { self.message = message }
}

/// Settings by key for the command line, worked out by the Rust core (`crates/core/src/keys.rs`), which
/// the Windows port shares. Keys are the saved format's, and nested values take a dotted path
/// (`palette.core`). Configs, keys and values cross as JSON; a failed call brings back the message
/// to print.
package enum ConfigKeys {
    /// The keys `deepfield keys` lists: every one with `all`, else `c`'s scene's own and the image settings.
    static func names(_ c: WallpaperConfig, all: Bool) -> [String] {
        // the config is Codable with no failing values, so the core always reads it (--check-core)
        guard let data = call(c, "keys", { df_keys_names($0, all) }) else { return [] }
        guard let list = (try? JSONSerialization.jsonObject(with: data)) as? [String] else {
            Log.error("the core's keys didn't decode")
            return []
        }
        return list
    }

    static func json(_ v: Any, pretty: Bool) -> String {
        text(v, "value as JSON") { df_keys_json($0, pretty) } ?? "\(v)"
    }

    /// A number for people: whole numbers without a decimal point.
    package static func number(_ x: Double) -> String {
        CoreCall.optionalText(df_keys_number(x), "text for \(x)", fallback: "\(x)")
    }

    /// `config` with `KEY=VALUE` arguments applied, and notes on values that were clamped. `scene`
    /// goes through the scene switch, so the new scene brings its own tilt and image settings.
    package static func apply(_ args: [String], to c: WallpaperConfig,
                      listedScenesOnly: Bool = true) throws -> (config: WallpaperConfig, warnings: [String]) {
        try changed(call(c, args, "settings with the arguments applied") { df_keys_apply($0, $1, listedScenesOnly) })
    }

    // MARK: crossing to the core

    private static func jsonText(_ v: Any) -> String? {
        (try? JSONSerialization.data(withJSONObject: v, options: [.fragmentsAllowed])).map { String(decoding: $0, as: UTF8.self) }
    }

    // Each returns nil, logged as `what`, if the core couldn't answer.

    private static func text(_ v: Any, _ what: String, _ f: (UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>?) -> String? {
        guard let j = jsonText(v) else { return nil }
        return CoreCall.optionalText(j.withCString(f), what)
    }

    private static func call(_ c: WallpaperConfig, _ what: String,
                             _ f: (UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>?) -> Data? {
        guard let json = CoreCall.json(c) else { return nil }
        return CoreCall.optionalData(json.withCString(f), what)
    }

    private static func call(_ c: WallpaperConfig, _ list: [String], _ what: String,
                             _ f: (UnsafePointer<CChar>, UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>?) -> Data? {
        guard let l = jsonText(list) else { return nil }
        return call(c, what) { cfg in l.withCString { f(cfg, $0) } }
    }

    /// The core's answer as a dictionary, or its error thrown.
    private static func result(_ data: Data?) throws -> [String: Any] {
        guard let data, let r = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw CLIError("the settings couldn't be read")
        }
        if let e = r["error"] as? String { throw CLIError(e) }
        return r
    }

    private static func changed(_ data: Data?) throws -> (config: WallpaperConfig, warnings: [String]) {
        let r = try result(data)
        guard let c = r["config"], let cd = try? JSONSerialization.data(withJSONObject: c),
              let config = try? JSONDecoder().decode(WallpaperConfig.self, from: cd) else { throw CLIError("the settings couldn't be read") }
        return (config, r["warnings"] as? [String] ?? [])
    }
}
