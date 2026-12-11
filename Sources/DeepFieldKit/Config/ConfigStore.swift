import Combine
import Foundation

/// Holds the live config, persists it, and tells every view when it changes.
package final class ConfigStore: ObservableObject {
    package static let shared = ConfigStore()
    package static let changed = Notification.Name("DeepFieldConfigChanged")

    private let key = "config"
    /// Where saved settings that didn't load are kept before a save replaces them: a side key, and
    /// a file the user can find (`keptFile`).
    private let keptKey = "config.unreadable"
    private let defaults: UserDefaults
    package let keptFile: URL
    private var saveWork: DispatchWorkItem?
    /// Why the app's own decoder turned down the config the core read (a bug on our side, not the
    /// user's), until a save has kept it apart and replaced it.
    private var rejected: String?

    /// What to tell the user about the saved settings, for the menu bar menu (read as it opens):
    /// a save that failed, else that they didn't load or where they were kept; nil when all is well.
    package var note: String? { saveProblem ?? loadNote }
    private var loadNote: String?
    private var saveProblem: String?
    /// The file this run kept saved settings that didn't load in (`keptFile`, or a stamped name
    /// beside it when an earlier copy is there), which the menu offers to show.
    package private(set) var keptCopy: URL?

    @Published package var config: WallpaperConfig {
        didSet {
            guard config != oldValue else { return }
            NotificationCenter.default.post(name: Self.changed, object: nil)
            scheduleSave()
        }
    }

    /// A change that transitions in over `duration` seconds instead of cutting (the schedule's
    /// switches). Views compare `id` to tell a new transition from one they've already started.
    package struct Transition {
        package let id: Int
        package let from: WallpaperConfig
        package let start: Double      // Renderer.elapsed when it began
        package let duration: Double
        package let style: TransitionStyle   // never .random; that's resolved when it starts
    }
    package private(set) var transition: Transition?

    /// Switches to `new`, transitioning from the current look over `seconds` (0 cuts straight over).
    /// While reduced motion calms the wallpaper, a moving style dissolves instead, timed on the
    /// slowed clock so it still takes `seconds`.
    package func transition(to new: WallpaperConfig, seconds: Double, style: TransitionStyle = .dissolve) {
        guard new != config else { return }
        if seconds > 0 {
            let motion = Renderer.shared.motion
            transition = Transition(id: (transition?.id ?? 0) + 1, from: config, start: Renderer.shared.elapsed,
                                    duration: motion.transitionSeconds(seconds), style: style.resolved(calm: motion.calm))
        }
        config = new
    }

    /// Transient "show me now" requests from the customize window: event kind id -> start time.
    @Published package var demoEvents: [UInt64: Double] = [:]

    private convenience init() {
        self.init(defaults: .standard, keptFile: SavedCore.folder.appendingPathComponent("config.invalid.json"))
    }

    /// A store over `defaults`: the app's (`shared`), or a throwaway suite and folder for a check,
    /// which can stand in for the app's decoder to act out it turning the core's answer down.
    package init(defaults d: UserDefaults, keptFile: URL,
                 decode: (Data) -> WallpaperConfig? = { try? JSONDecoder().decode(WallpaperConfig.self, from: $0) }) {
        defaults = d
        self.keptFile = keptFile
        // one-time carry-over of settings saved under the app's earlier name
        if d.data(forKey: key) == nil, let old = UserDefaults(suiteName: "local.eventhorizon.wallpaper")?.data(forKey: key) {
            d.set(old, forKey: key)
        }
        // a saved scene the app doesn't list comes back as Black Hole (the core's `ConfigJson`)
        let found = SavedCore.read(.config, d.data(forKey: key), as: String?.self)
        // the next save keeps a copy (`save`), and the note then says where
        let lost = "Your saved settings didn't load; showing the defaults"
        switch found?.state {
        case .read:
            if let text = found?.value ?? nil, let c = decode(Data(text.utf8)) {
                config = c
            } else {
                // the core read it, so the user's save is fine: the two config models disagree
                rejected = "the app couldn't decode the settings the core read"
                Log.error("BUG: the saved settings read in the core, but the app couldn't decode what the core made of them. Using the defaults; the next change keeps the saved ones in \(keptFile.path)")
                config = WallpaperConfig()
                loadNote = lost
            }
        case .missing:
            // carry over settings from the menu-only version, loaded (and clamped) like any old save
            let old = ["fps", "pixelSize", "levels"].filter { d.integer(forKey: $0) > 0 }
            let saved = Dictionary(uniqueKeysWithValues: old.map { ($0, d.integer(forKey: $0)) })
            config = (try? JSONSerialization.data(withJSONObject: saved)).flatMap(WallpaperConfig.decode) ?? WallpaperConfig()
        case .unreadable, nil:
            // nil: the core couldn't answer (logged), so it can't vouch for what's stored either
            if found == nil { rejected = "the core couldn't read the settings" }
            Log.error("the saved settings don't load (\(found?.reason ?? "the core couldn't read them")). Using the defaults; the next change keeps the saved ones in \(keptFile.path)")
            config = WallpaperConfig()
            loadNote = lost
        }
    }

    /// Saves are debounced, so dragging a slider writes once when it settles.
    private func scheduleSave() {
        saveWork?.cancel()
        let work = DispatchWorkItem { [weak self] in self?.save() }
        saveWork = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5, execute: work)
    }

    /// Writes a pending save now (at quit, so the last change isn't lost).
    package func flush() {
        guard let work = saveWork, !work.isCancelled else { return }
        work.cancel()
        save()
    }

    /// Off for dev captures, so they can switch scenes without touching the saved settings.
    package var persists = true

    /// Stores the config as the core decides (`SavedCore`): saved settings that didn't load are
    /// kept apart first. `config` is the working copy, as on Windows: a save that fails leaves the
    /// change there, logged and noted, and the next save that works stores it.
    private func save() {
        saveWork = nil
        guard persists, let json = CoreCall.json(config) else { return }
        let stored = defaults.data(forKey: key)
        switch SavedCore.write(.config, over: stored, value: json, rejected: rejected) {
        case .write(let data, let keep):
            if keep, let stored {
                keptCopy = SavedCore.keepCopy(stored, of: "settings", defaults: defaults, key: keptKey, file: keptFile)
                // without the file the copy is only in the side key, which the log names
                loadNote = keptCopy.map { "Your earlier settings didn't load; a copy is in \($0.lastPathComponent)" }
                    ?? "Your earlier settings didn't load; a copy is kept (see Show Logs)"
            }
            defaults.set(data, forKey: key)
            rejected = nil
            saveProblem = nil
        case .refused(let why):
            Log.error("couldn't save the settings: \(why)")
            saveProblem = "Couldn't save your settings (\(why))"
        }
    }

    /// Why a sky event started now couldn't be seen on any display with these width / height
    /// aspects, or nil if it could.
    package func hiddenReason(_ kind: EventSchedule.Kind, aspects: [Double]) -> String? {
        EventSchedule.hiddenReason(kind, config: config, aspects: aspects, at: Renderer.shared.elapsed)
    }

    package func demo(_ kind: EventSchedule.Kind) {
        demoEvents[kind.id] = Renderer.shared.elapsed
    }
}
