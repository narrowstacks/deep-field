import Foundation
import DeepFieldKit

/// The inspector's sections. The raw value is what `-captureTab N` selects.
enum CustomizeSection: Int, CaseIterable, Identifiable {
    case scene, sky, image, system, phone, schedule
    var id: Int { rawValue }

    var title: String {
        switch self {
        case .scene: tr("section-scene")
        case .sky: tr("section-sky")
        case .image: tr("section-image")
        case .system: tr("section-system")
        case .phone: tr("section-phone")
        case .schedule: tr("section-schedule")
        }
    }
}
