import CDeepFieldCore
import Foundation

/// The message `id` from the core's Fluent files (`crates/core/locales/`, see
/// `docs/LOCALIZATION.md`), in the app's language. Write the id out whole, `tr("customize-reset")`, never
/// built from parts: a test in the core finds each id the app asks for in this source, and each
/// message in `mac.ftl` among them.
package func tr(_ id: String) -> String {
    Words.plain(id)
}

/// The message `id` filled in with `args`: strings, and numbers (whole counts as Int, so a
/// translation can pick a plural form).
package func tr(_ id: String, _ args: [String: Any]) -> String {
    Words.filled(id, args)
}

/// `tr`'s calls into the core (`df_text`). SwiftUI asks for a label on every redraw, so a message
/// with no arguments is kept after the first time; the language doesn't change while the app runs.
enum Words {
    private static var known: [String: String] = [:]
    private static let lock = NSLock()

    static func plain(_ id: String) -> String {
        lock.lock()
        defer { lock.unlock() }
        if let t = known[id] { return t }
        let t = id.withCString { CoreCall.optionalText(df_text($0, nil), "text \(id)", fallback: id) }
        known[id] = t
        return t
    }

    static func filled(_ id: String, _ args: [String: Any]) -> String {
        guard JSONSerialization.isValidJSONObject(args),
              let data = try? JSONSerialization.data(withJSONObject: args) else {
            Log.error("the arguments for text \(id) aren't JSON")
            return plain(id)
        }
        let json = String(decoding: data, as: UTF8.self)
        return id.withCString { i in
            json.withCString { a in CoreCall.optionalText(df_text(i, a), "text \(id)", fallback: id) }
        }
    }
}
