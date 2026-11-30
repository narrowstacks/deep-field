import Foundation
import Combine

/// What a schedule entry switches to: a saved preset (its whole look), or a scene (keeping the
/// current settings, as picking it in the gallery does).
enum ScheduleTarget: Codable, Hashable {
    case preset(UUID)
    case scene(SceneKind)

    func title(in presets: [UserPreset]) -> String {
        switch self {
        case let .preset(id): presets.first { $0.id == id }?.name ?? "Deleted preset"
        case let .scene(kind): kind.title
        }
    }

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
enum TransitionStyle: String, Codable, CaseIterable, Identifiable {
    case dissolve, crossfade, pan, driftAway, warp, blackHole, random
    var id: String { rawValue }

    var title: String {
        switch self {
        case .dissolve: "Dissolve"
        case .crossfade: "Crossfade"
        case .pan: "Pan"
        case .driftAway: "Drift Away"
        case .warp: "Warp"
        case .blackHole: "Black Hole"
        case .random: "Random"
        }
    }

    var help: String {
        switch self {
        case .dissolve: "The new scene grows in from soft, dithered patches"
        case .crossfade: "One scene fades into the other"
        case .pan: "The camera slides over to the new scene"
        case .driftAway: "The old scene's objects float off into the distance as the new one settles in"
        case .warp: "Fly forward through the old scene into the new one"
        case .blackHole: "A black hole sweeps across, bending light, with the new scene behind it"
        case .random: "A different transition each time"
        }
    }

    /// The styles Random picks from.
    static var concrete: [TransitionStyle] { allCases.filter { $0 != .random } }

    var resolved: TransitionStyle { self == .random ? Self.concrete.randomElement()! : self }

    var shaderIndex: Float { Float(Self.concrete.firstIndex(of: resolved) ?? 0) }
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
    enum Mode: String, Codable, CaseIterable, Identifiable {
        case rotate, timed
        var id: String { rawValue }
        var title: String { self == .rotate ? "Rotate" : "At Set Times" }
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
