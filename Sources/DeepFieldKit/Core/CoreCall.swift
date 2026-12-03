import CDeepFieldCore
import Foundation

/// How the app talks to the core (`deepfield_core.h`): values go in as JSON C strings and configs
/// as `CoreConfig` handles; a string the core returns is copied out and freed here, then read.
///
/// The failure rule, picked at each call: a call the core can't answer (NULL, or an answer that
/// doesn't decode) is a bug, since everything sent is Codable with no failing values
/// (`--check-core`). `required` stops the app, only for fixed data built into the core that the
/// app can't run without (catalogs, recipes, traits). Everything else is `optional`: logged here
/// (callers don't log it again), and the caller gets the fallback it names, or nil where it
/// refuses instead (keeps what it has, throws, saves nothing). `answer` is for a call where NULL
/// is one of the answers. A plain value with a failure value of its own (-1 for a flag, NaN for a
/// number) goes through `optionalFlag` or `optionalNumber`.
///
/// Calls whose plain value has no failure value of its own are taken as they come: a Bool
/// (`needsShells`), a count or date (`df_days_from_civil`), the clock's bases (0 after a panic, as
/// for a render) or nothing at all. A panic there reads as an ordinary answer; the core's log line
/// (`Core.startLogging`) is its only trace. Handles and buffers are different: a NULL handle or a
/// short buffer is checked where it's used.
///
/// Only the wrappers in `Core/` and the `*Core.swift` files call `df_*` functions
/// (scripts/check-core-calls.py, in CI), so every string the core returns is read through one of
/// these.
package enum CoreCall {
    /// `v` as JSON text for the core; nil, logged, if it can't be encoded.
    package static func json<T: Encodable>(_ v: T, file: String = #fileID, line: Int = #line) -> String? {
        guard let data = try? JSONEncoder().encode(v) else {
            Log.error("\(T.self) couldn't be encoded for the core", file: file, line: line)
            return nil
        }
        return String(decoding: data, as: UTF8.self)
    }

    // MARK: JSON answers

    /// For fixed data built into the core (the catalog, the phone models) that the app can't run
    /// without: the decoded answer, or a stop naming `what`. `--check-core` reads each one.
    package static func required<T: Decodable>(_ type: T.Type, _ s: UnsafeMutablePointer<CChar>?, _ what: String) -> T {
        guard let v = read(s, what, nullIsAnswer: false, file: #fileID, line: #line, { try? JSONDecoder().decode(type, from: $0) }) else {
            fatalError("the core's \(what) didn't decode")
        }
        return v
    }

    /// The decoded answer, or `fallback`, logged as `what`, for NULL or an answer that doesn't
    /// decode. The fallback must be safe to keep: the value as it was, or one never saved.
    package static func optional<T: Decodable>(_ type: T.Type, _ s: UnsafeMutablePointer<CChar>?, _ what: @autoclosure () -> String,
                                               fallback: @autoclosure () -> T, file: String = #fileID, line: Int = #line) -> T {
        optional(type, s, what(), file: file, line: line) ?? fallback()
    }

    /// The decoded answer, or nil, logged as `what`, for the caller to refuse with.
    package static func optional<T: Decodable>(_ type: T.Type, _ s: UnsafeMutablePointer<CChar>?, _ what: @autoclosure () -> String,
                                               file: String = #fileID, line: Int = #line) -> T? {
        read(s, what(), nullIsAnswer: false, file: file, line: line) { try? JSONDecoder().decode(type, from: $0) }
    }

    /// For a call where NULL is one of the answers ("no such preset"): nil without a log line. An
    /// answer that doesn't decode is still a failure, logged as `what`, and nil too.
    package static func answer<T: Decodable>(_ type: T.Type, _ s: UnsafeMutablePointer<CChar>?, _ what: @autoclosure () -> String,
                                             file: String = #fileID, line: Int = #line) -> T? {
        read(s, what(), nullIsAnswer: true, file: file, line: line) { try? JSONDecoder().decode(type, from: $0) }
    }

    // MARK: text and bytes, read by the caller

    /// `required` for bytes the caller decodes itself (the default config, with its own decoder).
    package static func requiredData(_ s: UnsafeMutablePointer<CChar>?, _ what: String) -> Data {
        guard let data = take(s) else { fatalError("the core couldn't give the \(what)") }
        return data
    }

    /// The core's text, or `fallback`, logged as `what`, for NULL.
    package static func optionalText(_ s: UnsafeMutablePointer<CChar>?, _ what: @autoclosure () -> String,
                                     fallback: @autoclosure () -> String, file: String = #fileID, line: Int = #line) -> String {
        optionalText(s, what(), file: file, line: line) ?? fallback()
    }

    /// The core's text, or nil, logged as `what`, for NULL.
    package static func optionalText(_ s: UnsafeMutablePointer<CChar>?, _ what: @autoclosure () -> String,
                                     file: String = #fileID, line: Int = #line) -> String? {
        optionalData(s, what(), file: file, line: line).map { String(decoding: $0, as: UTF8.self) }
    }

    /// The core's bytes (a JSON document the caller reads loosely, or a file), or nil, logged as
    /// `what`, for NULL.
    package static func optionalData(_ s: UnsafeMutablePointer<CChar>?, _ what: @autoclosure () -> String,
                                     file: String = #fileID, line: Int = #line) -> Data? {
        read(s, what(), nullIsAnswer: false, file: file, line: line) { $0 }
    }

    /// The core's bytes where NULL is one of the answers ("that isn't a config"): nil, unlogged.
    package static func answerData(_ s: UnsafeMutablePointer<CChar>?) -> Data? { take(s) }

    /// The same as text.
    package static func answerText(_ s: UnsafeMutablePointer<CChar>?) -> String? {
        take(s).map { String(decoding: $0, as: UTF8.self) }
    }

    // MARK: plain values with a failure value

    /// The core's 1 or 0, or `fallback`, logged as `what`, for its failure value (-1).
    package static func optionalFlag(_ r: Int32, _ what: @autoclosure () -> String, fallback: Bool,
                                     file: String = #fileID, line: Int = #line) -> Bool {
        guard r >= 0 else {
            Log.error("the core couldn't tell \(what())", file: file, line: line)
            return fallback
        }
        return r == 1
    }

    /// The core's number, or `fallback`, logged as `what`, for its failure value (NaN).
    package static func optionalNumber(_ x: Double, _ what: @autoclosure () -> String, fallback: Double,
                                       file: String = #fileID, line: Int = #line) -> Double {
        guard x.isNaN else { return x }
        Log.error("the core couldn't give the \(what())", file: file, line: line)
        return fallback
    }

    // MARK: reading

    /// Copies out a string the core returned and frees it; nil for NULL.
    private static func take(_ s: UnsafeMutablePointer<CChar>?) -> Data? {
        guard let s else { return nil }
        defer { df_string_free(s) }
        return Data(bytes: s, count: strlen(s))
    }

    /// `s` freed and read by `parse`; nil, logged (unless NULL is an answer), on failure.
    private static func read<T>(_ s: UnsafeMutablePointer<CChar>?, _ what: @autoclosure () -> String, nullIsAnswer: Bool,
                                file: String, line: Int, _ parse: (Data) -> T?) -> T? {
        guard let data = take(s) else {
            if !nullIsAnswer { Log.error("the core couldn't give the \(what())", file: file, line: line) }
            return nil
        }
        guard let v = parse(data) else {
            Log.error("the core's \(what()) didn't decode", file: file, line: line)
            return nil
        }
        return v
    }
}
