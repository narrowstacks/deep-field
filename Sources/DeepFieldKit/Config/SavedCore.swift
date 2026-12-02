import CDeepFieldCore
import Foundation

/// The settings and presets the Mac keeps in UserDefaults follow the core's rule for a saved
/// document (`core/src/saved.rs`, `ffi/src/saved.rs`), as Windows' files do: the app hands over
/// the stored bytes, the core says what they hold and what a save stores, and the app stores it.
enum SavedCore {
    enum Kind: String { case config, presets }
    enum State: String, Decodable { case read, missing, unreadable }

    struct Found<Value: Decodable>: Decodable {
        let state: State
        /// Why it doesn't read, while it doesn't.
        let reason: String?
        /// The config's JSON, or each readable preset's.
        let value: Value
        /// For presets: what to tell the user about entries this version can't read.
        let note: String?
    }

    enum Save {
        /// Store `text`, after keeping the stored bytes apart when `keep` is set.
        case write(Data, keep: Bool)
        case refused(String)
    }

    /// What's stored under `kind`; nil, logged, if the core couldn't answer.
    static func read<Value: Decodable>(_ kind: Kind, _ stored: Data?, as: Value.Type) -> Found<Value>? {
        let out = withBytes(stored) { df_saved_read(kind.rawValue, $0, $1) }
        return CoreCall.decode(Found<Value>.self, out, "saved \(kind.rawValue)")
    }

    /// What to store to save `value` (JSON) over `stored`. `rejected` is why the app couldn't use
    /// the config that read, so it is kept like one that doesn't.
    static func write(_ kind: Kind, over stored: Data?, value: String, rejected: String? = nil) -> Save {
        struct Answer: Decodable { let write: String?; let keep: Bool?; let error: String? }
        let out = withBytes(stored) { bytes, count in
            value.withCString { v in
                if let rejected { return rejected.withCString { df_saved_write(kind.rawValue, bytes, count, v, $0) } }
                return df_saved_write(kind.rawValue, bytes, count, v, nil)
            }
        }
        guard let a = CoreCall.decode(Answer.self, out, "save decision for \(kind.rawValue)") else {
            return .refused("the core couldn't decide how to save it")
        }
        guard let text = a.write else { return .refused(a.error ?? "the core gave nothing to save") }
        return .write(Data(text.utf8), keep: a.keep ?? false)
    }

    /// `stored`'s bytes for the call, NULL when there are none. Stored but empty still gets a
    /// pointer, since it is something stored that doesn't read, not nothing.
    private static func withBytes<R>(_ stored: Data?, _ body: (UnsafePointer<UInt8>?, Int) -> R) -> R {
        guard let stored else { return body(nil, 0) }
        let bytes = stored.isEmpty ? [0] : [UInt8](stored)
        return bytes.withUnsafeBufferPointer { body($0.baseAddress, stored.count) }
    }

    /// Keeps stored bytes that didn't read (`what`) under a side key and in a file the user can
    /// find, before they are saved over. The side key can't fail; the file is for the user, and a
    /// failure to write it is logged.
    static func keepCopy(_ stored: Data, of what: String, defaults: UserDefaults, key: String, file: URL) {
        defaults.set(stored, forKey: key)
        do {
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try stored.write(to: file, options: .atomic)
            Log.warning("kept the \(what) that didn't load in \(file.path) and the \(key) default")
        } catch {
            Log.error("kept the \(what) that didn't load in the \(key) default, but not in \(file.path): \(error.localizedDescription)")
        }
    }
}
