import Foundation

/// The Schedule section's line on what's showing and what comes next. It works from plain values,
/// so `--check-schedule` can cover it without the saved settings.
package struct ScheduleStatus {
    package var schedule: WallpaperSchedule
    package var config: WallpaperConfig
    package var presets: [UserPreset]
    package var focusActive = false
    /// The key of the slot last switched to, and the look that switch left on screen (nil after
    /// one made by a version that didn't keep it).
    package var lastSlot: String?
    package var lastLook: WallpaperConfig?

    package init(schedule: WallpaperSchedule, config: WallpaperConfig, presets: [UserPreset], focusActive: Bool = false,
                 lastSlot: String? = nil, lastLook: WallpaperConfig? = nil) {
        self.schedule = schedule
        self.config = config
        self.presets = presets
        self.focusActive = focusActive
        self.lastSlot = lastSlot
        self.lastLook = lastLook
    }

    /// Worked out by the core (`ScheduleCore.swift`), with this app's calendar and time format.
    package func text(at now: Date, calendar: Calendar = .current) -> String {
        coreText(at: now, calendar: calendar)
    }
}
