import CDeepFieldCore
import Foundation

struct CLIError: Error {
    let message: String
    init(_ message: String) { self.message = message }
}

/// Settings by key for the command line, worked out by the Rust core (`core/src/keys.rs`), which
/// the Windows port shares. Keys are the saved format's, and nested values take a dotted path
/// (`palette.core`). Configs, keys and values cross as JSON; a failed call brings back the message
/// to print.
enum ConfigKeys {
    /// The settings as the command line prints them, `internal` adding the per-scene storage.
    static func settings(_ c: WallpaperConfig, withInternal: Bool) -> String? {
        call(c) { cfg in df_keys_settings(cfg, withInternal) }.map { String(decoding: $0, as: UTF8.self) }
    }

    /// The values of `keys`, in order.
    static func get(_ c: WallpaperConfig, _ keys: [String]) throws -> [(key: String, value: Any)] {
        let r = try result(call(c, keys) { df_keys_get($0, $1) })
        return (r["values"] as? [[Any]] ?? []).compactMap { pair in
            guard pair.count == 2, let k = pair[0] as? String else { return nil }
            return (k, pair[1])
        }
    }

    /// The keys `deepfield keys` lists: every one with `all`, else `c`'s scene's own and the image settings.
    static func names(_ c: WallpaperConfig, all: Bool) -> [String] {
        // the config is Codable with no failing values, so the core always reads it (--check-core)
        guard let list = call(c, { df_keys_names($0, all) }).flatMap({ try? JSONSerialization.jsonObject(with: $0) as? [String] }) else {
            fatalError("the core couldn't read the config")
        }
        return list
    }

    /// Each key's value as shown and its type, for `deepfield keys`.
    static func rows(_ c: WallpaperConfig, _ keys: [String]) -> [(key: String, value: String, type: String)] {
        guard let list = call(c, keys, { df_keys_rows($0, $1) }).flatMap({ try? JSONSerialization.jsonObject(with: $0) as? [[String: String]] }) else {
            fatalError("the core couldn't read the config")
        }
        return list.map { ($0["key"] ?? "", $0["value"] ?? "", $0["type"] ?? "") }
    }

    /// A value as `get` shows one: colors as hex, scalars bare, everything else compact JSON.
    static func display(_ v: Any) -> String {
        text(v) { df_keys_display($0) } ?? "\(v)"
    }

    static func json(_ v: Any, pretty: Bool) -> String {
        text(v) { df_keys_json($0, pretty) } ?? "\(v)"
    }

    /// JSON text the core wrote, laid out for printing.
    static func json(text: String, pretty: Bool) -> String {
        take(text.withCString { df_keys_json($0, pretty) }).map { String(decoding: $0, as: UTF8.self) } ?? text
    }

    /// A number for people: whole numbers without a decimal point.
    static func number(_ x: Double) -> String {
        take(df_keys_number(x)).map { String(decoding: $0, as: UTF8.self) } ?? "\(x)"
    }

    /// `config` with `KEY=VALUE` arguments applied, and notes on values that were clamped. `scene`
    /// goes through the scene switch, so the new scene brings its own tilt and image settings.
    static func apply(_ args: [String], to c: WallpaperConfig,
                      listedScenesOnly: Bool = true) throws -> (config: WallpaperConfig, warnings: [String]) {
        try changed(call(c, args) { df_keys_apply($0, $1, listedScenesOnly) })
    }

    /// `config` with saved-format values applied by key, as `apply` does.
    static func apply(values: [String: Any], to c: WallpaperConfig,
                      listedScenesOnly: Bool = true) throws -> (config: WallpaperConfig, warnings: [String]) {
        guard let v = jsonText(values) else { throw CLIError("those settings aren't JSON") }
        return try changed(call(c) { cfg in v.withCString { df_keys_apply_values(cfg, $0, listedScenesOnly) } })
    }

    /// `config` with `keys` put back to their defaults.
    static func reset(_ keys: [String], in c: WallpaperConfig) throws -> WallpaperConfig {
        try changed(call(c, keys) { df_keys_reset($0, $1) }).config
    }

    // MARK: crossing to the core

    private static func jsonText(_ v: Any) -> String? {
        (try? JSONSerialization.data(withJSONObject: v, options: [.fragmentsAllowed])).map { String(decoding: $0, as: UTF8.self) }
    }

    fileprivate static func take(_ s: UnsafeMutablePointer<CChar>?) -> Data? {
        guard let s else { return nil }
        defer { df_string_free(s) }
        return Data(bytes: s, count: strlen(s))
    }

    private static func text(_ v: Any, _ f: (UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>?) -> String? {
        guard let j = jsonText(v) else { return nil }
        return take(j.withCString(f)).map { String(decoding: $0, as: UTF8.self) }
    }

    fileprivate static func call(_ c: WallpaperConfig, _ f: (UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>?) -> Data? {
        guard let data = try? JSONEncoder().encode(c) else { return nil }
        return take(String(decoding: data, as: UTF8.self).withCString(f))
    }

    private static func call(_ c: WallpaperConfig, _ list: [String],
                             _ f: (UnsafePointer<CChar>, UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>?) -> Data? {
        guard let l = jsonText(list) else { return nil }
        return call(c) { cfg in l.withCString { f(cfg, $0) } }
    }

    /// The core's answer as a dictionary, or its error thrown.
    fileprivate static func result(_ data: Data?) throws -> [String: Any] {
        guard let data, let r = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw CLIError("the settings couldn't be read")
        }
        if let e = r["error"] as? String { throw CLIError(e) }
        return r
    }

    fileprivate static func changed(_ data: Data?) throws -> (config: WallpaperConfig, warnings: [String]) {
        let r = try result(data)
        guard let c = r["config"], let cd = try? JSONSerialization.data(withJSONObject: c),
              let config = try? JSONDecoder().decode(WallpaperConfig.self, from: cd) else { throw CLIError("the settings couldn't be read") }
        return (config, r["warnings"] as? [String] ?? [])
    }
}

extension SceneKind {
    /// A scene by id or title, ignoring case, spaces and punctuation ("ringed-planet", "Star
    /// Close-up"). `random` picks a listed scene other than `current`.
    static func named(_ name: String, listedOnly: Bool = true, current: SceneKind? = nil) throws -> SceneKind {
        let out = name.withCString { n in
            if let current { return current.rawValue.withCString { df_keys_scene_named(n, listedOnly, $0) } }
            return df_keys_scene_named(n, listedOnly, nil)
        }
        let r = try ConfigKeys.result(ConfigKeys.take(out))
        guard let raw = r["scene"] as? String, let k = SceneKind(rawValue: raw) else { throw CLIError("no scene called \u{201C}\(name)\u{201D}") }
        return k
    }
}

/// Presets by name: a `.deepfield` file, the user's saved presets, the palette presets, then the
/// scene's own color presets.
enum PresetLookup {
    static func apply(_ name: String, to c: inout WallpaperConfig, cwd: String) throws {
        c = try apply(name, to: c, cwd: cwd, saved: PresetStore.shared.presets)
    }

    static func apply(_ name: String, to c: WallpaperConfig, cwd: String, saved: [UserPreset]) throws -> WallpaperConfig {
        guard let data = try? JSONEncoder().encode(saved) else { throw CLIError("can't read the saved presets") }
        let path = resolve(name, cwd: cwd), list = String(decoding: data, as: UTF8.self)
        let out = ConfigKeys.call(c) { cfg in
            name.withCString { n in path.withCString { p in list.withCString { df_keys_apply_preset(cfg, n, p, $0) } } }
        }
        return try ConfigKeys.changed(out).config
    }

    /// A path from the command line, relative to the folder it was run in, with `~` for the home folder.
    static func resolve(_ path: String, cwd: String) -> String {
        let p = (path as NSString).expandingTildeInPath
        return p.hasPrefix("/") ? p : (cwd as NSString).appendingPathComponent(p)
    }
}
