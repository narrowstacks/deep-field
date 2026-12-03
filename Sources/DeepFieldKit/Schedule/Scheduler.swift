import Combine
import Foundation

/// Runs the schedule: asks the core (`WallpaperSchedule.evaluate`, `core/src/schedule.rs`) which
/// entry is due and whether to switch to it, switches with a transition, and sets a timer for the
/// next switch. Each switch happens once, when its slot begins, so changes made by hand in between
/// stay until the next one. A Focus filter takes precedence: nothing switches while one is on.
package final class Scheduler: ObservableObject {
    package static let shared = Scheduler()

    private var timer: Timer?
    private var started = false
    /// Evaluations in a row the core couldn't answer.
    private var failures = 0
    private let memory = ScheduleMemory(defaults: .standard)

    private var store: ScheduleStore { .shared }

    /// Called once at launch. The first switch cuts straight over, since nothing is on screen yet.
    package func start() {
        guard !started else { return }
        started = true
        // the clock, time zone and day changes; waking from sleep is the app's to add (AppKit's NSWorkspace)
        for name in [Notification.Name.NSSystemClockDidChange, .NSSystemTimeZoneDidChange, .NSCalendarDayChanged] {
            NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                self?.evaluate()
            }
        }
        evaluate(fade: false)
    }

    func scheduleChanged(from old: WallpaperSchedule) {
        // turning it on shows the current entry now, even if its slot was already shown; before the
        // guard, so it also counts when the command line does it for the next launch
        if store.schedule.enabled && !old.enabled { memory.forgetSlot() }
        guard started else { return }
        evaluate()
    }

    /// Rotation only: moves on to the next entry now, and starts the interval over from here.
    package func skip() {
        var s = store.schedule
        guard s.mode == .rotate, let next = s.slot(at: Date())?.next else { return }
        s.anchor = s.anchor.addingTimeInterval(-next.timeIntervalSinceNow)
        store.schedule = s
    }

    /// What the Schedule section says now. `objectWillChange` fires when the clock, a switch or a
    /// Focus filter could have changed it.
    package var status: String {
        let state = memory.state
        return ScheduleStatus(
            schedule: store.schedule, config: ConfigStore.shared.config, presets: PresetStore.shared.presets,
            focusActive: focusActive, lastSlot: state.lastSlot,
            lastLook: state.lastLook.flatMap { $0.slot == state.lastSlot ? $0.config : nil }
        ).text(at: Date())
    }

    private var focusActive: Bool { UserDefaults.standard.data(forKey: "focusRestoreConfig") != nil }

    package func evaluate(fade: Bool = true) {
        objectWillChange.send()
        timer?.invalidate()
        timer = nil
        let config = ConfigStore.shared
        let before = memory.state
        guard let e = store.schedule.evaluate(at: Date(), config: config.config, presets: PresetStore.shared.presets,
                                              state: before, fade: fade) else {
            // try again soon rather than waiting for a wake or a new day, backing off so a core
            // that keeps failing isn't asked every minute; logged once per run of failures
            if failures == 0 { Log.error("the core couldn't run the schedule; trying again in a minute") }
            failures += 1
            wake(at: Date().addingTimeInterval(min(60 * Double(failures), 300)), fade: fade)
            return
        }
        failures = 0
        if let next = e.next { wake(at: next, fade: true) }
        // while a Focus filter shows its look nothing switches, and nothing is recorded, so the
        // slot due when it ends still switches (an entry removed meanwhile isn't switched to)
        guard !focusActive else { return }
        if let s = e.switch { config.transition(to: s.config, seconds: s.seconds, style: s.style) }
        // only a recorded switch is written, so a look saved by another version stays as it was
        if e.state.lastSlot != before.lastSlot { memory.state = e.state }
    }

    private func wake(at date: Date, fade: Bool) {
        let t = Timer(fire: date, interval: 0, repeats: false) { [weak self] _ in self?.evaluate(fade: fade) }
        t.tolerance = 1
        RunLoop.main.add(t, forMode: .common)
        timer = t
    }
}

/// The last switch, in UserDefaults as 0.4.10 kept it so an upgrade neither repeats a switch nor
/// loses the look: the slot's key under `scheduleLastSlot`, and {"slot", "config": the look's
/// JSON} under `scheduleLastLook`.
package struct ScheduleMemory {
    package static let lastKey = "scheduleLastSlot"
    package static let lookKey = "scheduleLastLook"
    let defaults: UserDefaults

    package init(defaults: UserDefaults) {
        self.defaults = defaults
    }

    package var state: ScheduleState {
        get {
            let look = defaults.dictionary(forKey: Self.lookKey)
            let last = (look?["slot"] as? String).flatMap { slot in
                (look?["config"] as? Data).flatMap(WallpaperConfig.decode).map { ScheduleState.LastLook(slot: slot, config: $0) }
            }
            return ScheduleState(lastSlot: defaults.string(forKey: Self.lastKey), lastLook: last)
        }
        nonmutating set {
            defaults.set(newValue.lastSlot, forKey: Self.lastKey)
            if let look = newValue.lastLook, let data = try? JSONEncoder().encode(look.config) {
                defaults.set(["slot": look.slot, "config": data] as [String: Any], forKey: Self.lookKey)
            } else {
                defaults.removeObject(forKey: Self.lookKey)
            }
        }
    }

    /// Turning the schedule on shows the current entry again.
    package func forgetSlot() {
        defaults.removeObject(forKey: Self.lastKey)
    }
}
