import Combine
import Foundation

/// The schedule, kept in UserDefaults apart from the look, so presets never carry it. It follows
/// the core's rule for a saved document (`SavedCore`), as Windows' schedule.json does: entries this
/// version can't read (a newer version's scene, say) are kept as they are through every edit, and
/// a stored schedule that doesn't read is kept apart before an edit replaces it.
package final class ScheduleStore: ObservableObject {
    package static let shared = ScheduleStore()
    private let key = "schedule"
    /// Where a stored schedule that didn't load is kept before a save replaces it: a side key, and
    /// a file the user can find (`keptFile`).
    private let keptKey = "schedule.unreadable"
    private let defaults: UserDefaults
    package let keptFile: URL
    /// Told of each change that was stored, with the schedule before it.
    private let changed: (WallpaperSchedule) -> Void
    /// Why the app's own decoder turned down the schedule the core read (a bug on our side, not
    /// the user's), until a save has kept it apart and replaced it.
    private var rejected: String?

    /// What to tell the user about the saved schedule, for the Schedule section: a save that
    /// failed, else that it didn't load, where it was kept, or entries kept as they are.
    package var note: String? { saveProblem ?? loadNote }
    private var loadNote: String?
    private var saveProblem: String?
    /// The file this run kept a stored schedule that didn't load in (`keptFile`, or a stamped name
    /// beside it when an earlier copy is there), which the Schedule section offers to show.
    package private(set) var keptCopy: URL?

    @Published private var current: WallpaperSchedule

    /// Computed, so an edit is continued from the old schedule before it's stored, rather than by
    /// a second assignment that would set off another change. An edit becomes the schedule only
    /// once it is stored.
    package var schedule: WallpaperSchedule {
        get { current }
        set {
            let old = current, new = newValue.continued(from: old, at: Date())
            guard new != old, store(new) else { return }
            current = new
            changed(old)
        }
    }

    private convenience init() {
        self.init(defaults: .standard, keptFile: SavedCore.folder.appendingPathComponent("schedule.invalid.json"),
                  changed: { Scheduler.shared.scheduleChanged(from: $0) })
    }

    /// A store over `defaults`: the app's (`shared`), or a throwaway suite and folder for a check,
    /// which can stand in for the app's decoder to act out it turning the core's answer down.
    package init(defaults d: UserDefaults, keptFile: URL,
                 decode: (Data) -> WallpaperSchedule? = { try? JSONDecoder().decode(WallpaperSchedule.self, from: $0) },
                 changed: @escaping (WallpaperSchedule) -> Void = { _ in }) {
        defaults = d
        self.keptFile = keptFile
        self.changed = changed
        let found = SavedCore.read(.schedule, d.data(forKey: key), as: String?.self)
        switch found?.state {
        case .read:
            let text = found?.value ?? nil
            let schedule = text.flatMap { decode(Data($0.utf8)) }
            // every entry the core read should decode here; fewer means the two models disagree
            let read = text.flatMap { try? JSONDecoder().decode(EntryCount.self, from: Data($0.utf8)) }?.entries.count
            if let schedule, schedule.entries.count == read {
                current = schedule
                if let n = found?.unread, n > 0 {
                    Log.warning("\(n) saved schedule entr\(n == 1 ? "y" : "ies") can't be read by this version; kept as \(n == 1 ? "it is" : "they are")")
                    loadNote = "\(n) schedule entr\(n == 1 ? "y" : "ies") can't be read by this version; kept as \(n == 1 ? "it is" : "they are")"
                }
            } else {
                rejected = "the app couldn't decode the schedule the core read"
                Log.error("BUG: the saved schedule read in the core, but the app couldn't decode all of what the core made of it. The next schedule change keeps the saved one in \(keptFile.path)")
                current = schedule ?? WallpaperSchedule()
                loadNote = "Your saved schedule didn't fully load; your next schedule change keeps a copy of it"
            }
        case .missing:
            current = WallpaperSchedule()
        case .unreadable, nil:
            // nil: the core couldn't answer (logged), so it can't vouch for what's stored either
            if found == nil { rejected = "the core couldn't read the schedule" }
            Log.error("the saved schedule doesn't load (\(found?.reason ?? "the core couldn't read it")); the next schedule change keeps it in \(keptFile.path)")
            current = WallpaperSchedule()
            loadNote = "Your saved schedule didn't load; your next schedule change keeps a copy of it"
        }
    }

    /// The entries of a schedule's JSON, each read as anything, to count them.
    private struct EntryCount: Decodable {
        struct Skipped: Decodable { init(from decoder: Decoder) {} }
        let entries: [Skipped]
    }

    /// Stores `new` as the core decides (`SavedCore`): a stored schedule that didn't load is kept
    /// apart first, and entries this version can't read are written back. False, logged and
    /// noted, when nothing was stored.
    private func store(_ new: WallpaperSchedule) -> Bool {
        let stored = defaults.data(forKey: key)
        let answer = CoreCall.json(new).map { SavedCore.write(.schedule, over: stored, value: $0, rejected: rejected) }
            ?? .refused("the schedule couldn't be encoded")
        switch answer {
        case .write(let data, let keep):
            if keep, let stored {
                keptCopy = SavedCore.keepCopy(stored, of: "schedule", defaults: defaults, key: keptKey, file: keptFile)
                // without the file the copy is only in the side key, which the log names
                loadNote = keptCopy.map { "Your earlier schedule didn't load; a copy is in \($0.lastPathComponent)" }
                    ?? "Your earlier schedule didn't load; a copy is kept (see Show Logs)"
            }
            defaults.set(data, forKey: key)
            rejected = nil
            saveProblem = nil
            return true
        case .refused(let why):
            Log.error("couldn't save the schedule: \(why)")
            saveProblem = "Couldn't save the schedule (\(why))"
            // the controls go back to what's stored, with the note
            objectWillChange.send()
            return false
        }
    }
}
