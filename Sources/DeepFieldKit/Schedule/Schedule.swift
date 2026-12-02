import CDeepFieldCore
import Foundation

/// What a schedule entry switches to: a saved preset (its whole look), or a scene (keeping the
/// current settings, as picking it in the gallery does).
package enum ScheduleTarget: Codable, Hashable {
    case preset(UUID)
    case scene(SceneKind)

    /// The config this target makes from `current`, or nil if its preset is gone.
    package func applied(over current: WallpaperConfig,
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
package enum TransitionStyle: String, Codable, CaseIterable, Identifiable, CatalogTitled {
    case dissolve, crossfade, pan, driftAway, warp, blackHole, random
    package var id: String { rawValue }

    package static let catalogKey = "transitionStyle"

    package var help: String { transition.help }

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

package struct ScheduleEntry: Codable, Identifiable, Equatable {
    package var id = UUID()
    package var target: ScheduleTarget
    /// Timed mode: when it starts, in minutes after midnight, local time.
    package var minute = 9 * 60
    /// Timed mode: the days it starts on, as `Calendar` weekdays (1 = Sunday ... 7 = Saturday).
    package var weekdays: Set<Int> = Set(1...7)

    package init(id: UUID = UUID(), target: ScheduleTarget, minute: Int = 9 * 60, weekdays: Set<Int> = Set(1...7)) {
        self.id = id
        self.target = target
        self.minute = minute
        self.weekdays = weekdays
    }
}

/// Changes the wallpaper over time. Rotate steps through the entries every `intervalMinutes`
/// (in order or shuffled); Timed switches to each entry at its time of day on its weekdays, and
/// holds it until the next one. Each switch takes `fadeSeconds`, in the `transition` style.
package struct WallpaperSchedule: Codable, Equatable {
    package enum Mode: String, Codable, CaseIterable, Identifiable, CatalogTitled {
        case rotate, timed
        package var id: String { rawValue }
        package static let catalogKey = "scheduleMode"
    }

    package var enabled = false
    package var mode: Mode = .rotate
    package var entries: [ScheduleEntry] = []
    package var intervalMinutes: Double = 60
    package var shuffle = false
    package var fadeSeconds: Double = 8
    package var transition: TransitionStyle = .dissolve
    /// Rotation counts whole intervals from here, so the order survives relaunches.
    package var anchor = Date()
    /// Added to the step to get the place in the rotation, so an edit can move the current entry's
    /// place while the step, and with it the slot's key, stays the same.
    package var shift = 0
    /// An entry removed while it was the current one, which stays current until its step ends.
    package struct Removed: Codable, Equatable {
        let entry: ScheduleEntry
        let step: Int

        package init(entry: ScheduleEntry, step: Int) {
            self.entry = entry
            self.step = step
        }
    }
    package var removed: Removed?

    package static let intervals: [Double] = [1, 5, 15, 30, 60, 120, 240, 480, 1440]
    package static let fades: [Double] = [0, 2, 4, 8, 15, 30, 60]

    package init() {}

    /// Lenient, like the config: a key missing from an older save keeps its default.
    package init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let d = WallpaperSchedule()
        enabled = (try? c.decodeIfPresent(Bool.self, forKey: .enabled)) ?? d.enabled
        mode = (try? c.decodeIfPresent(Mode.self, forKey: .mode)) ?? d.mode
        // one at a time, so an entry that doesn't decode doesn't take the others with it (the
        // store notices one went missing and keeps the saved schedule before an edit replaces it)
        if var list = try? c.nestedUnkeyedContainer(forKey: .entries) {
            struct Skipped: Decodable { init(from decoder: Decoder) {} }
            var read: [ScheduleEntry] = []
            while !list.isAtEnd {
                if let e = try? list.decode(ScheduleEntry.self) { read.append(e) } else { _ = try? list.decode(Skipped.self) }
            }
            entries = read
        } else {
            entries = d.entries
        }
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
    package struct Slot: Equatable {
        package let entry: ScheduleEntry
        package let key: String
        /// When the next switch is due, if there is one.
        package let next: Date?
    }

    /// Worked out by the core (`ScheduleCore.swift`), with this app's calendar for timed entries.
    package func slot(at date: Date, calendar: Calendar = .current) -> Slot? {
        coreSlot(at: date, calendar: calendar)
    }

    /// This schedule as it should run when it replaces `old` at `now`. A rotation that was already
    /// running keeps its current entry and goes on from there; one that wasn't starts at the top.
    package func continued(from old: WallpaperSchedule, at now: Date) -> WallpaperSchedule {
        coreContinued(from: old, at: now)
    }
}
