import CDeepFieldCore
import Combine
import Foundation

/// What a schedule entry switches to: a saved preset (its whole look), or a scene (keeping the
/// current settings, as picking it in the gallery does).
enum ScheduleTarget: Codable, Hashable {
    case preset(UUID)
    case scene(SceneKind)

    /// The config this target makes from `current`, or nil if its preset is gone.
    func applied(over current: WallpaperConfig,
                 presets: [UserPreset] = PresetStore.shared.presets) -> WallpaperConfig? {
        switch self {
        case let .preset(id):
            return presets.first { $0.id == id }?.applied(over: current)
        case let .scene(kind):
            guard kind.isListed else { return nil }
            var c = current
            c.scene = kind
            return c
        }
    }
}

/// How one look gives way to the next (see `transitionFragment`).
enum TransitionStyle: String, Codable, CaseIterable, Identifiable, CatalogTitled {
    case dissolve, crossfade, pan, driftAway, warp, blackHole, random
    var id: String { rawValue }

    static let catalogKey = "transitionStyle"

    var help: String { transition.help }

    /// Random becomes one of the others, picked by the core when a transition starts.
    var resolved: TransitionStyle {
        guard let raw = CoreCall.text(rawValue.withCString { df_transition_resolved($0) }),
              let style = TransitionStyle(rawValue: raw), style != .random else {
            Log.error("the core couldn't resolve the transition \(rawValue)")
            return self == .random ? .crossfade : self
        }
        return style
    }

    /// Which effect `transitionFragment` draws: the place among the styles Random picks from.
    var shaderIndex: Float { transition.shaderIndex }

    private var transition: UICatalog.Transition {
        guard let t = UICatalog.shared.transitions.first(where: { $0.id == rawValue }) else {
            fatalError("the core's catalog has no transition \(rawValue)")
        }
        return t
    }
}

struct ScheduleEntry: Codable, Identifiable, Equatable {
    var id = UUID()
    var target: ScheduleTarget
    /// Timed mode: when it starts, in minutes after midnight, local time.
    var minute = 9 * 60
    /// Timed mode: the days it starts on, as `Calendar` weekdays (1 = Sunday ... 7 = Saturday).
    var weekdays: Set<Int> = Set(1...7)
}

/// Changes the wallpaper over time. Rotate steps through the entries every `intervalMinutes`
/// (in order or shuffled); Timed switches to each entry at its time of day on its weekdays, and
/// holds it until the next one. Each switch takes `fadeSeconds`, in the `transition` style.
struct WallpaperSchedule: Codable, Equatable {
    enum Mode: String, Codable, CaseIterable, Identifiable, CatalogTitled {
        case rotate, timed
        var id: String { rawValue }
        static let catalogKey = "scheduleMode"
    }

    var enabled = false
    var mode: Mode = .rotate
    var entries: [ScheduleEntry] = []
    var intervalMinutes: Double = 60
    var shuffle = false
    var fadeSeconds: Double = 8
    var transition: TransitionStyle = .dissolve
    /// Rotation counts whole intervals from here, so the order survives relaunches.
    var anchor = Date()
    /// Added to the step to get the place in the rotation, so an edit can move the current entry's
    /// place while the step, and with it the slot's key, stays the same.
    var shift = 0
    /// An entry removed while it was the current one, which stays current until its step ends.
    struct Removed: Codable, Equatable {
        let entry: ScheduleEntry
        let step: Int
    }
    var removed: Removed?

    static let intervals: [Double] = [1, 5, 15, 30, 60, 120, 240, 480, 1440]
    static let fades: [Double] = [0, 2, 4, 8, 15, 30, 60]

    init() {}

    /// Lenient, like the config: a key missing from an older save keeps its default.
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let d = WallpaperSchedule()
        enabled = (try? c.decodeIfPresent(Bool.self, forKey: .enabled)) ?? d.enabled
        mode = (try? c.decodeIfPresent(Mode.self, forKey: .mode)) ?? d.mode
        entries = (try? c.decodeIfPresent([ScheduleEntry].self, forKey: .entries)) ?? d.entries
        intervalMinutes = (try? c.decodeIfPresent(Double.self, forKey: .intervalMinutes)) ?? d.intervalMinutes
        shuffle = (try? c.decodeIfPresent(Bool.self, forKey: .shuffle)) ?? d.shuffle
        fadeSeconds = (try? c.decodeIfPresent(Double.self, forKey: .fadeSeconds)) ?? d.fadeSeconds
        transition = (try? c.decodeIfPresent(TransitionStyle.self, forKey: .transition)) ?? d.transition
        anchor = (try? c.decodeIfPresent(Date.self, forKey: .anchor)) ?? d.anchor
        shift = (try? c.decodeIfPresent(Int.self, forKey: .shift)) ?? d.shift
        removed = (try? c.decodeIfPresent(Removed.self, forKey: .removed)) ?? d.removed
    }

    /// The entry that should be showing at `date`, and a key that changes exactly when a new
    /// switch is due (a new rotation step, or a new timed start), so a relaunch or a manual edit
    /// in between doesn't repeat one.
    struct Slot: Equatable {
        let entry: ScheduleEntry
        let key: String
        /// When the next switch is due, if there is one.
        let next: Date?
    }

    /// Worked out by the core (`ScheduleCore.swift`), with this app's calendar for timed entries.
    func slot(at date: Date, calendar: Calendar = .current) -> Slot? {
        coreSlot(at: date, calendar: calendar)
    }

    /// This schedule as it should run when it replaces `old` at `now`. A rotation that was already
    /// running keeps its current entry and goes on from there; one that wasn't starts at the top.
    func continued(from old: WallpaperSchedule, at now: Date) -> WallpaperSchedule {
        coreContinued(from: old, at: now)
    }
}

/// The schedule, kept in UserDefaults apart from the look, so presets never carry it.
final class ScheduleStore: ObservableObject {
    static let shared = ScheduleStore()
    private let key = "schedule"

    @Published private var current: WallpaperSchedule

    /// Computed, so an edit is continued from the old schedule before it's stored, rather than by
    /// a second assignment that would set off another change.
    var schedule: WallpaperSchedule {
        get { current }
        set {
            let old = current, new = newValue.continued(from: old, at: Date())
            guard new != old else { return }
            current = new
            if let data = try? JSONEncoder().encode(new) { UserDefaults.standard.set(data, forKey: key) }
            Scheduler.shared.scheduleChanged(from: old)
        }
    }

    private init() {
        if let data = UserDefaults.standard.data(forKey: key),
           let s = try? JSONDecoder().decode(WallpaperSchedule.self, from: data) {
            current = s
        } else {
            current = WallpaperSchedule()
        }
    }
}
