import AppKit
import DeepFieldKit

extension Scheduler {
    /// Checks the schedule again when the Mac wakes, since a switch due during sleep had no timer
    /// to fire it. NSWorkspace is AppKit's, so the Kit's Scheduler leaves this to the app.
    func observeWake() {
        NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.didWakeNotification, object: nil,
                                                          queue: .main) { [weak self] _ in
            self?.evaluate()
        }
    }
}
