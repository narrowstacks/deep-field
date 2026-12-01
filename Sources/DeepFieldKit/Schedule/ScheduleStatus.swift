import DeepFieldKit
import Foundation

/// The Schedule section's line on what's showing and what comes next. It works from plain values,
/// so `--check-schedule` can cover it without the saved settings.
struct ScheduleStatus {
    var schedule: WallpaperSchedule
    var config: WallpaperConfig
    var presets: [UserPreset]
    var focusActive = false
    /// The key of the slot last switched to, and the look that switch left on screen (nil after
    /// one made by a version that didn't keep it).
    var lastSlot: String?
    var lastLook: WallpaperConfig?

    /// Worked out by the core (`ScheduleCore.swift`), with this app's calendar and time format.
    func text(at now: Date, calendar: Calendar = .current) -> String {
        coreText(at: now, calendar: calendar)
    }
}
