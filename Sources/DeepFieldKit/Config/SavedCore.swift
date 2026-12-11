import CDeepFieldCore
import Foundation

/// The settings, presets and schedule the Mac keeps in UserDefaults follow the core's rule for a
/// saved document (`crates/core/src/saved.rs`, `crates/ffi/src/saved.rs`), as Windows' files do: the app hands
/// over the stored bytes, the core says what they hold and what a save stores, and the app stores it.
package enum SavedCore {
    enum Kind: String { case config, presets, schedule }
    enum State: String, Decodable { case read, missing, unreadable }

    struct Found<Value: Decodable>: Decodable {
        let state: State
        /// Why it doesn't read, while it doesn't.
        let reason: String?
        /// The config's JSON, or each readable preset's.
        let value: Value
        /// For presets: what to tell the user about entries this version can't read.
        let note: String?
        /// For the schedule: how many entries this version can't read (left out of `value`).
        let unread: Int?
    }

    enum Save {
        /// Store `text`, after keeping the stored bytes apart when `keep` is set.
        case write(Data, keep: Bool)
        case refused(String)
    }

    /// What's stored under `kind`; nil, logged, if the core couldn't answer.
    static func read<Value: Decodable>(_ kind: Kind, _ stored: Data?, as: Value.Type) -> Found<Value>? {
        let out = withBytes(stored) { df_saved_read(kind.rawValue, $0, $1) }
        return CoreCall.optional(Found<Value>.self, out, "saved \(kind.rawValue)")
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
        guard let a = CoreCall.optional(Answer.self, out, "save decision for \(kind.rawValue)") else {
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

    /// Where the Mac keeps copies of saved settings, presets and schedules that didn't load.
    package static var folder: URL {
        FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("DeepField", isDirectory: true)
    }

    /// Keeps stored bytes that didn't read (`what`) under a side key and in a file the user can
    /// find, before they are saved over. An earlier copy holding other bytes is never written
    /// over, since a second time would replace the user's original with what they had since: the
    /// new one goes beside it as `<key>-<seconds since 1970>` and `<name>-<seconds>.<ext>`, as
    /// Windows' lock screen keeps its pictures; a copy already holding the same bytes is reused.
    /// The side key can't fail; the file is for the user. Returns the file, or nil (logged) when
    /// only the side key holds the copy.
    @discardableResult
    package static func keepCopy(_ stored: Data, of what: String, defaults: UserDefaults, key: String, file: URL) -> URL? {
        let fm = FileManager.default
        func taken(_ k: String, _ f: URL) -> Bool {
            let keyHolds = defaults.data(forKey: k).map { $0 != stored } ?? (defaults.object(forKey: k) != nil)
            let fileHolds = fm.fileExists(atPath: f.path) && (try? Data(contentsOf: f)) != stored
            return keyHolds || fileHolds
        }
        let base = file.deletingPathExtension().lastPathComponent, ext = file.pathExtension
        func named(_ suffix: String) -> (String, URL) {
            (key + suffix, file.deletingLastPathComponent().appendingPathComponent(ext.isEmpty ? base + suffix : "\(base)\(suffix).\(ext)"))
        }
        var (k, f) = (key, file)
        if taken(k, f) {
            // a stamped copy holding these bytes already is reused, so a save that keeps failing
            // doesn't add one per try (as SavedFile does in crates/core/src/saved.rs)
            let fileSuffixes = ((try? fm.contentsOfDirectory(atPath: file.deletingLastPathComponent().path)) ?? []).compactMap { name -> String? in
                let stripped = ext.isEmpty ? name : (name.hasSuffix(".\(ext)") ? String(name.dropLast(ext.count + 1)) : nil)
                return stripped.flatMap { $0.hasPrefix(base + "-") ? String($0.dropFirst(base.count)) : nil }
            }
            let keySuffixes = defaults.dictionaryRepresentation().keys.filter { $0.hasPrefix(key + "-") }.map { String($0.dropFirst(key.count)) }
            let same = Set(fileSuffixes + keySuffixes).sorted().map(named).first { k, f in
                !taken(k, f) && (defaults.data(forKey: k) == stored || (try? Data(contentsOf: f)) == stored)
            }
            if let same {
                (k, f) = same
            } else {
                let stamp = Int(Date().timeIntervalSince1970)
                var n = 1
                repeat {
                    (k, f) = named(n == 1 ? "-\(stamp)" : "-\(stamp)-\(n)")
                    n += 1
                } while defaults.object(forKey: k) != nil || fm.fileExists(atPath: f.path)
            }
        }
        defaults.set(stored, forKey: k)
        do {
            try fm.createDirectory(at: f.deletingLastPathComponent(), withIntermediateDirectories: true)
            try stored.write(to: f, options: .atomic)
            Log.warning("kept the \(what) that didn't load in \(f.path) and the \(k) default")
            return f
        } catch {
            Log.error("kept the \(what) that didn't load in the \(k) default, but not in \(f.path): \(error.localizedDescription)")
            return nil
        }
    }
}
