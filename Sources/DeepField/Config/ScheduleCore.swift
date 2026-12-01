import CDeepFieldCore
import Foundation

/// The schedule's logic runs in the Rust core (`core/src/schedule.rs`), which the Windows port
/// shares; the schedule crosses as its saved JSON, and the local calendar (time zone, daylight
/// saving, how a time reads) is this app's, through callbacks.
extension WallpaperSchedule {
    func coreSlot(at date: Date, calendar: Calendar = .current) -> Slot? {
        guard let json = try? JSONEncoder().encode(self), let text = String(data: json, encoding: .utf8) else { return nil }
        let out = CalendarBox.with(calendar) { cal in text.withCString { df_schedule_slot($0, date.timeIntervalSinceReferenceDate, cal) } }
        guard let out else { return nil }
        defer { df_string_free(out) }
        struct Found: Decodable { let entry: ScheduleEntry; let key: String; let next: Double? }
        guard let found = try? JSONDecoder().decode(Found?.self, from: Data(bytes: out, count: strlen(out))) else { return nil }
        return Slot(entry: found.entry, key: found.key, next: found.next.map(Date.init(timeIntervalSinceReferenceDate:)))
    }

    func coreContinued(from old: WallpaperSchedule, at now: Date) -> WallpaperSchedule {
        guard let a = try? JSONEncoder().encode(self), let b = try? JSONEncoder().encode(old),
              let new = String(data: a, encoding: .utf8), let prev = String(data: b, encoding: .utf8) else { return self }
        guard let out = new.withCString({ n in prev.withCString { o in df_schedule_continued(n, o, now.timeIntervalSinceReferenceDate) } })
        else { return self }
        defer { df_string_free(out) }
        return (try? JSONDecoder().decode(WallpaperSchedule.self, from: Data(bytes: out, count: strlen(out)))) ?? self
    }
}

extension ScheduleStatus {
    func coreText(at now: Date, calendar: Calendar) -> String {
        // all Codable with no failing values, so the core always reads them; a refusal is a bug
        func json<T: Encodable>(_ v: T) -> String {
            guard let text = (try? JSONEncoder().encode(v)).flatMap({ String(data: $0, encoding: .utf8) }) else {
                fatalError("\(T.self) couldn't be encoded for the core")
            }
            return text
        }
        let s = json(schedule), c = json(config), p = json(presets)
        let look = lastLook.map(json)
        let out = CalendarBox.with(calendar) { cal in
            s.withCString { s in c.withCString { c in p.withCString { p in
                withOptionalCString(lastSlot) { slot in withOptionalCString(look) { look in
                    df_schedule_status(s, c, p, slot, look, focusActive, now.timeIntervalSinceReferenceDate, cal)
                } }
            } } }
        }
        guard let out else { fatalError("the core couldn't read the schedule, config or last look for the status line") }
        defer { df_string_free(out) }
        return String(cString: out)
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
        // The first time the clock reads `minute` from the day's start. A time in the spring-forward
        // gap moves on by the gap's length (2:30 becomes 3:30) and one in the autumn overlap takes
        // the first occurrence, the same rule as the Linux and Windows calendars.
        guard let noon = cal.date(from: DateComponents(year: Int(y), month: Int(m), day: Int(d), hour: 12)),
              let t = cal.nextDate(after: cal.startOfDay(for: noon).addingTimeInterval(-1),
                                   matching: DateComponents(hour: Int(minute / 60), minute: Int(minute % 60), second: 0),
                                   matchingPolicy: .nextTimePreservingSmallerComponents,
                                   repeatedTimePolicy: .first, direction: .forward) else { return false }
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
