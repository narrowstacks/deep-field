import Combine
import Foundation

/// Holds the live config, persists it, and tells every view when it changes.
package final class ConfigStore: ObservableObject {
    package static let shared = ConfigStore()
    package static let changed = Notification.Name("DeepFieldConfigChanged")

    private let key = "config"
    private var saveWork: DispatchWorkItem?

    @Published package var config: WallpaperConfig {
        didSet {
            guard config != oldValue else { return }
            NotificationCenter.default.post(name: Self.changed, object: nil)
            scheduleSave()
        }
    }

    /// A change that transitions in over `duration` seconds instead of cutting (the schedule's
    /// switches). Views compare `id` to tell a new transition from one they've already started.
    package struct Transition {
        package let id: Int
        package let from: WallpaperConfig
        package let start: Double      // Renderer.elapsed when it began
        package let duration: Double
        package let style: TransitionStyle   // never .random; that's resolved when it starts
    }
    package private(set) var transition: Transition?

    /// Switches to `new`, transitioning from the current look over `seconds` (0 cuts straight over).
    package func transition(to new: WallpaperConfig, seconds: Double, style: TransitionStyle = .dissolve) {
        guard new != config else { return }
        if seconds > 0 {
            transition = Transition(id: (transition?.id ?? 0) + 1, from: config,
                                    start: Renderer.shared.elapsed, duration: seconds, style: style.resolved)
        }
        config = new
    }

    /// Transient "show me now" requests from the customize window: event kind id -> start time.
    @Published package var demoEvents: [UInt64: Double] = [:]

    private init() {
        let d = UserDefaults.standard
        // one-time carry-over of settings saved under the app's earlier name
        if d.data(forKey: key) == nil, let old = UserDefaults(suiteName: "local.eventhorizon.wallpaper")?.data(forKey: key) {
            d.set(old, forKey: key)
        }
        if let data = d.data(forKey: key), var c = WallpaperConfig.decode(data) {
            if !c.scene.isListed { c.scene = .blackHole }
            config = c
        } else {
            // carry over settings from the menu-only version, loaded (and clamped) like any old save
            let old = ["fps", "pixelSize", "levels"].filter { d.integer(forKey: $0) > 0 }
            let saved = Dictionary(uniqueKeysWithValues: old.map { ($0, d.integer(forKey: $0)) })
            config = (try? JSONSerialization.data(withJSONObject: saved)).flatMap(WallpaperConfig.decode) ?? WallpaperConfig()
        }
    }

    /// Saves are debounced, so dragging a slider writes once when it settles.
    private func scheduleSave() {
        saveWork?.cancel()
        let work = DispatchWorkItem { [weak self] in self?.save() }
        saveWork = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5, execute: work)
    }

    /// Writes a pending save now (at quit, so the last change isn't lost).
    package func flush() {
        guard let work = saveWork, !work.isCancelled else { return }
        work.cancel()
        save()
    }

    /// Off for dev captures, so they can switch scenes without touching the saved settings.
    package var persists = true

    private func save() {
        saveWork = nil
        guard persists else { return }
        guard let data = try? JSONEncoder().encode(config) else { return }
        UserDefaults.standard.set(data, forKey: key)
    }

    /// Why a sky event started now couldn't be seen on any display with these width / height
    /// aspects, or nil if it could.
    package func hiddenReason(_ kind: EventSchedule.Kind, aspects: [Double]) -> String? {
        EventSchedule.hiddenReason(kind, config: config, aspects: aspects, at: Renderer.shared.elapsed)
    }

    package func demo(_ kind: EventSchedule.Kind) {
        demoEvents[kind.id] = Renderer.shared.elapsed
    }
}
