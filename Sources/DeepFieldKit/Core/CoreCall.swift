import CDeepFieldCore
import Foundation

/// How the app talks to the core (`deepfield_core.h`): values go in as JSON C strings and configs
/// as `CoreConfig` handles; a string the core returns is copied out and freed here, then decoded.
///
/// The failure rule: a call the core can't answer (NULL, or an answer that doesn't decode) is a
/// bug, since everything sent is Codable with no failing values (`--check-core`), so it's logged
/// and the caller falls back to the safe answer it names. Only `required` stops the app, for
/// fixed data built into the core that the app can't run without.
package enum CoreCall {
    /// `v` as JSON text for the core; nil, logged, if it can't be encoded.
    package static func json<T: Encodable>(_ v: T, file: String = #fileID, line: Int = #line) -> String? {
        guard let data = try? JSONEncoder().encode(v) else {
            Log.error("\(T.self) couldn't be encoded for the core", file: file, line: line)
            return nil
        }
        return String(decoding: data, as: UTF8.self)
    }

    /// Copies out a string the core returned and frees it; nil for NULL.
    package static func take(_ s: UnsafeMutablePointer<CChar>?) -> Data? {
        guard let s else { return nil }
        defer { df_string_free(s) }
        return Data(bytes: s, count: strlen(s))
    }

    /// `take` as text.
    package static func text(_ s: UnsafeMutablePointer<CChar>?) -> String? {
        take(s).map { String(decoding: $0, as: UTF8.self) }
    }

    /// The core's JSON answer, decoded; nil, logged as `what`, for NULL or an answer that doesn't
    /// decode. With `nullIsAnswer`, NULL is one of the call's answers ("no such preset") and
    /// comes back nil without a log line.
    package static func decode<T: Decodable>(_ type: T.Type, _ s: UnsafeMutablePointer<CChar>?, _ what: @autoclosure () -> String,
                                             nullIsAnswer: Bool = false, file: String = #fileID, line: Int = #line) -> T? {
        guard let data = take(s) else {
            if !nullIsAnswer { Log.error("the core couldn't give the \(what())", file: file, line: line) }
            return nil
        }
        guard let v = try? JSONDecoder().decode(type, from: data) else {
            Log.error("the core's \(what()) didn't decode", file: file, line: line)
            return nil
        }
        return v
    }

    /// For fixed data built into the core (the catalog, the phone models) that the app can't run
    /// without: the decoded answer, or a stop naming `what`. `--check-core` reads each one.
    package static func required<T: Decodable>(_ type: T.Type, _ s: UnsafeMutablePointer<CChar>?, _ what: String) -> T {
        guard let v = decode(type, s, what) else { fatalError("the core's \(what) didn't decode") }
        return v
    }
}
