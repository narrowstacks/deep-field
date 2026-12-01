import Foundation

/// Which of the pulsar's two lighthouse beams shine. "Top" is the one from the magnetic pole on
/// the same side as the north end of the spin axis.
package enum PulsarBeams: String, Codable, CaseIterable, Identifiable, CatalogTitled {
    case both, top, bottom, none
    package var id: String { rawValue }
    package static let catalogKey = "pulsarBeams"
    /// Bit 0: the top beam, bit 1: the bottom one.
    var mask: Int {
        switch self {
        case .both: 3
        case .top: 1
        case .bottom: 2
        case .none: 0
        }
    }
}

package enum PulsarFieldStyle: String, Codable, CaseIterable, Identifiable, CatalogTitled {
    case lines, magnetar
    package var id: String { rawValue }
    package static let catalogKey = "pulsarFieldStyle"
}
