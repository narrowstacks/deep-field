import CDeepFieldCore
import Foundation

/// The schedule's logic runs in the Rust core (`core/src/schedule.rs`), which the Windows port
/// shares; the schedule crosses as its saved JSON, and the local calendar (time zone, daylight
/// saving) is this app's, through two callbacks.
extension WallpaperSchedule {
    func coreSlot(at date: Date, calendar: Calendar = .current) -> Slot? {
        guard let json = try? JSONEncoder().encode(self), let text = String(data: json, encoding: .utf8) else { return nil }
        let box = Unmanaged.passRetained(CalendarBox(calendar))
        defer { box.release() }
        let cal = DFCalendar(ctx: box.toOpaque(), local_day: CalendarBox.localDay, start: CalendarBox.start)
        guard let out = text.withCString({ df_schedule_slot($0, date.timeIntervalSinceReferenceDate, cal) }) else { return nil }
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

/// A `Calendar` for the core's callbacks.
private final class CalendarBox {
    let calendar: Calendar
    init(_ calendar: Calendar) { self.calendar = calendar }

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
        // the day's start, then the time on it, as the calendar sets an hour on a day
        guard let noon = cal.date(from: DateComponents(year: Int(y), month: Int(m), day: Int(d), hour: 12)),
              let t = cal.date(bySettingHour: Int(minute / 60), minute: Int(minute % 60), second: 0,
                               of: cal.startOfDay(for: noon)) else { return false }
        out?.pointee = t.timeIntervalSinceReferenceDate
        return true
    }
}
