import Combine
import Foundation

/// The schedule, kept in UserDefaults apart from the look, so presets never carry it.
package final class ScheduleStore: ObservableObject {
    package static let shared = ScheduleStore()
    private let key = "schedule"

    @Published private var current: WallpaperSchedule

    /// Computed, so an edit is continued from the old schedule before it's stored, rather than by
    /// a second assignment that would set off another change.
    package var schedule: WallpaperSchedule {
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
