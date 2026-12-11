import CDeepFieldCore
import Foundation

/// The schedule's logic runs in the Rust core (`crates/core/src/schedule.rs`), which the Windows port
/// shares; the schedule crosses as its saved JSON, and the local calendar (time zone, daylight
/// saving, how a time reads) is this app's, through callbacks.
extension WallpaperSchedule {
    /// No entry due if the core couldn't answer.
    func coreSlot(at date: Date, calendar: Calendar = .current) -> Slot? {
        guard let text = CoreCall.json(self) else { return nil }
        let out = CalendarBox.with(calendar) { cal in text.withCString { df_schedule_slot($0, date.timeIntervalSinceReferenceDate, cal) } }
        struct Found: Decodable { let entry: ScheduleEntry; let key: String; let next: Double? }
        // "null" (no entry due) decodes as nil inside the answer, so only a failure is the outer nil
        guard let found = CoreCall.optional(Found?.self, out, "schedule slot"), let found else { return nil }
        return Slot(entry: found.entry, key: found.key, next: found.next.map(Date.init(timeIntervalSinceReferenceDate:)))
    }

    /// What the schedule does at `now` from `state`: whether to switch, when to look again, and the
    /// state after. nil, logged, if the core couldn't answer (the caller retries).
    package func evaluate(at now: Date, config: WallpaperConfig, presets: [UserPreset], state: ScheduleState,
                          fade: Bool, calendar: Calendar = .current) -> ScheduleEvaluation? {
        guard let s = CoreCall.json(self), let c = CoreCall.json(config), let p = CoreCall.json(presets),
              let st = CoreCall.json(state) else { return nil }
        let out = CalendarBox.with(calendar) { cal in
            s.withCString { s in c.withCString { c in p.withCString { p in st.withCString { st in
                df_schedule_evaluate(s, c, p, st, fade, now.timeIntervalSinceReferenceDate, cal)
            } } } }
        }
        struct Found: Decodable { let `switch`: ScheduleEvaluation.Switch?; let next: Double?; let state: ScheduleState }
        guard let found = CoreCall.optional(Found.self, out, "schedule's next step") else { return nil }
        return ScheduleEvaluation(switch: found.switch, next: found.next.map(Date.init(timeIntervalSinceReferenceDate:)),
                                  state: found.state)
    }

    /// `self` as it is if the core couldn't answer.
    func coreContinued(from old: WallpaperSchedule, at now: Date) -> WallpaperSchedule {
        guard let new = CoreCall.json(self), let prev = CoreCall.json(old) else { return self }
        let out = new.withCString { n in prev.withCString { df_schedule_continued(n, $0, now.timeIntervalSinceReferenceDate) } }
        return CoreCall.optional(WallpaperSchedule.self, out, "continued schedule", fallback: self)
    }
}

/// What the last switch left (the core's `ScheduleState`): the slot's key, and the look that
/// switch put on screen, kept with its slot so an old one is never compared after a later switch.
package struct ScheduleState: Codable, Equatable {
    package struct LastLook: Codable, Equatable {
        package var slot: String
        package var config: WallpaperConfig

        package init(slot: String, config: WallpaperConfig) {
            self.slot = slot
            self.config = config
        }
    }
    package var lastSlot: String?
    package var lastLook: LastLook?

    package init(lastSlot: String? = nil, lastLook: LastLook? = nil) {
        self.lastSlot = lastSlot
        self.lastLook = lastLook
    }
}

extension ScheduleState {
    /// The state after the schedule is edited from `old` to `new`, by the core's rule
    /// (`ScheduleState::schedule_changed`): turning it on forgets the slot, so the current entry
    /// shows now. `self` as it is if the core couldn't answer.
    package func changed(from old: WallpaperSchedule, to new: WallpaperSchedule) -> ScheduleState {
        guard let o = CoreCall.json(old), let n = CoreCall.json(new), let st = CoreCall.json(self) else { return self }
        let out = o.withCString { o in n.withCString { n in st.withCString { df_schedule_changed(o, n, $0) } } }
        return CoreCall.optional(ScheduleState.self, out, "schedule state after an edit", fallback: self)
    }
}

/// What `WallpaperSchedule.evaluate` worked out.
package struct ScheduleEvaluation {
    /// A switch due now: to `config`, over `seconds` (0 cuts straight over), in `style` (never Random).
    package struct Switch: Decodable {
        package let config: WallpaperConfig
        package let seconds: Double
        package let style: TransitionStyle
    }
    package let `switch`: Switch?
    /// When to look again: just after the next switch is due.
    package let next: Date?
    package let state: ScheduleState
}

extension TransitionStyle {
    /// Random becomes one of the others, picked by the core when a transition starts. Logged, a
    /// cross-fade for Random or the style itself if the core couldn't answer.
    var coreResolved: TransitionStyle {
        let fallback: TransitionStyle = self == .random ? .crossfade : self
        guard let raw = CoreCall.optionalText(rawValue.withCString { df_transition_resolved($0) }, "transition \(rawValue) resolved") else {
            return fallback
        }
        guard let style = TransitionStyle(rawValue: raw), style != .random else {
            Log.error("the core resolved the transition \(rawValue) to \(raw)")
            return fallback
        }
        return style
    }

    /// `resolved`, and while reduced motion calms the wallpaper (`ReducedMotion.calm`) a style that
    /// moves the picture becomes a dissolve (`Motion::transition_style`). Logged, and a dissolve,
    /// if the core couldn't answer.
    func resolved(calm: Bool) -> TransitionStyle {
        guard calm else { return resolved }
        guard let raw = CoreCall.optionalText(rawValue.withCString { df_transition_for_motion($0, true) },
                                              "transition \(rawValue) calmed") else {
            return .dissolve
        }
        guard let style = TransitionStyle(rawValue: raw), style != .random else {
            Log.error("the core calmed the transition \(rawValue) to \(raw)")
            return .dissolve
        }
        return style
    }
}

extension ScheduleStatus {
    /// Empty if the core couldn't answer.
    func coreText(at now: Date, calendar: Calendar) -> String {
        guard let s = CoreCall.json(schedule), let c = CoreCall.json(config), let p = CoreCall.json(presets) else { return "" }
        let look = lastLook.flatMap { CoreCall.json($0) }
        let out = CalendarBox.with(calendar) { cal in
            s.withCString { s in c.withCString { c in p.withCString { p in
                withOptionalCString(lastSlot) { slot in withOptionalCString(look) { look in
                    df_schedule_status(s, c, p, slot, look, focusActive, now.timeIntervalSinceReferenceDate, cal)
                } }
            } } }
        }
        return CoreCall.optionalText(out, "schedule's status line", fallback: "")
    }
}

private func withOptionalCString<T>(_ s: String?, _ body: (UnsafePointer<CChar>?) -> T) -> T {
    guard let s else { return body(nil) }
    return s.withCString(body)
}

/// A `Calendar` for the core's callbacks.
private final class CalendarBox {
    let calendar: Calendar
    init(_ calendar: Calendar) { self.calendar = calendar }

    /// Runs `body` with `calendar` as the core's, kept alive for the call.
    static func with<T>(_ calendar: Calendar, _ body: (DFCalendar) -> T) -> T {
        let box = Unmanaged.passRetained(CalendarBox(calendar))
        defer { box.release() }
        return body(DFCalendar(ctx: box.toOpaque(), local_day: localDay, start: start, describe: describe))
    }

    private static func calendar(_ ctx: UnsafeMutableRawPointer?) -> Calendar {
        Unmanaged<CalendarBox>.fromOpaque(ctx!).takeUnretainedValue().calendar
    }

    static let localDay: @convention(c) (UnsafeMutableRawPointer?, Double) -> Int64 = { ctx, t in
        let c = calendar(ctx).dateComponents([.year, .month, .day], from: Date(timeIntervalSinceReferenceDate: t))
        return df_days_from_civil(Int64(c.year ?? 1970), Int64(c.month ?? 1), Int64(c.day ?? 1))
    }

    static let start: @convention(c) (UnsafeMutableRawPointer?, Int64, Int64, UnsafeMutablePointer<Double>?) -> Bool = { ctx, day, minute, out in
        let cal = calendar(ctx)
        var y: Int64 = 0, m: Int64 = 0, d: Int64 = 0
        df_civil_from_days(day, &y, &m, &d)
        // The calendar's own reading of the time on that day. A time in the spring-forward gap moves
        // on by the gap's length (2:30 becomes 3:30) and one in the autumn overlap takes the first
        // occurrence, the same rule as the Linux and Windows calendars.
        guard let t = cal.date(from: DateComponents(year: Int(y), month: Int(m), day: Int(d),
                                                    hour: Int(minute / 60), minute: Int(minute % 60))) else { return false }
        out?.pointee = t.timeIntervalSinceReferenceDate
        return true
    }

    /// The time alone today, else with a short date ("Tomorrow" where it fits), in the user's format.
    static let describe: @convention(c) (UnsafeMutableRawPointer?, Double, Double, UnsafeMutablePointer<CChar>?, Int) -> Int = { ctx, t, _, buf, len in
        let next = Date(timeIntervalSinceReferenceDate: t)
        let f = DateFormatter()
        f.dateStyle = calendar(ctx).isDateInToday(next) ? .none : .short
        f.timeStyle = .short
        f.doesRelativeDateFormatting = true
        let bytes = Array(f.string(from: next).utf8.prefix(len))
        guard let buf else { return 0 }
        for (i, b) in bytes.enumerated() { buf[i] = CChar(bitPattern: b) }
        return bytes.count
    }
}
