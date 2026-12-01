import AppKit
import DeepFieldKit

extension ConfigStore {
    /// Why a sky event started now couldn't be seen on any of this Mac's displays, or nil if it
    /// could.
    func hiddenReason(_ kind: EventSchedule.Kind) -> String? {
        hiddenReason(kind, aspects: NSScreen.screens.map { Double($0.frame.width / max($0.frame.height, 1)) })
    }
}
