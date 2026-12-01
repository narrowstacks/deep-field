package enum StarType: String, Codable, CaseIterable, Identifiable, CatalogTitled {
    case redDwarf, orangeDwarf, yellow, white, blueGiant, redGiant, whiteDwarf, neutronStar
    package var id: String { rawValue }
    package static let catalogKey = "starType"
    /// Radius in scene units (Schwarzschild radii of the black hole scene).
    var radius: Double {
        switch self {
        case .redDwarf: 0.55
        case .orangeDwarf: 0.8
        case .yellow: 1.0
        case .white: 1.2
        case .blueGiant: 1.8
        case .redGiant: 2.5
        case .whiteDwarf: 0.28
        case .neutronStar: 0.14
        }
    }

    /// The star type menu's swatch: the blackbody color of the type's temperature, from the core
    /// (`StarType::color`).
    package var color: RGB { Core.starColors[rawValue] ?? RGB(1, 1, 1) }
}
