import CDeepFieldCore
import Foundation

/// The settings windows' words and named choices: option titles, scene blurbs and notes, the black
/// hole merger's detections, the eclipse air presets, the welcome guide's tweaks and the
/// schedule's transitions. They come from the Rust core (`core/src/catalog.rs`), which the Windows
/// port shares, read once. `--check-core` decodes the catalog and checks every case the Mac shows
/// has its entry, so a failure here is a bug.
package struct UICatalog: Decodable {
    package struct Scene: Decodable {
        package let blurb: String
        package let details: String?
        package let sharedNote: String?
    }

    package struct Named: Decodable { package let name: String }

    package struct Tweak: Decodable {
        package let id: String
        package let title: String
        package let detail: String
        let skyOnly: Bool
    }

    package struct Transition: Decodable {
        package let id: String
        package let help: String
        package let shaderIndex: Float
    }

    /// A slider (`core/src/sliders.rs`); its value text and whether it shows come from the core
    /// apart, as they change with the config.
    package struct Slider: Decodable {
        package let id: String
        let key: String
        package let title: String
        package let lo: Double
        package let hi: Double
        package let step: Double?
        package let help: String?
        /// Whether the config can hide it.
        package let conditional: Bool
    }

    /// A whole-number setting's stepper range (`core/src/sliders.rs`), by its saved key.
    struct Stepper: Decodable {
        let key: String
        package let lo: Int
        package let hi: Int
    }

    /// Each option enum's titles by raw value, under the enum's `catalogKey`.
    package let options: [String: [String: String]]
    package let scenes: [String: Scene]
    package let detections: [Named]
    package let airPresets: [Named]
    package let tweaks: [Tweak]
    package let transitions: [Transition]
    let sliders: [Slider]
    let steppers: [Stepper]

    private enum CodingKeys: String, CodingKey {
        case options, scenes, detections, airPresets, tweaks, transitions, sliders, steppers
    }

    private var slidersByID: [String: Slider] = [:]

    package init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        options = try c.decode([String: [String: String]].self, forKey: .options)
        scenes = try c.decode([String: Scene].self, forKey: .scenes)
        detections = try c.decode([Named].self, forKey: .detections)
        airPresets = try c.decode([Named].self, forKey: .airPresets)
        tweaks = try c.decode([Tweak].self, forKey: .tweaks)
        transitions = try c.decode([Transition].self, forKey: .transitions)
        sliders = try c.decode([Slider].self, forKey: .sliders)
        slidersByID = Dictionary(uniqueKeysWithValues: sliders.map { ($0.id, $0) })
        steppers = try c.decode([Stepper].self, forKey: .steppers)
    }

    package func slider(_ id: String) -> Slider {
        guard let s = slidersByID[id] else { fatalError("the core has no slider \(id)") }
        return s
    }

    /// The range the stepper for setting `key` steps through.
    package func stepper(_ key: String) -> ClosedRange<Int> {
        guard let s = steppers.first(where: { $0.key == key }) else { fatalError("the core has no stepper \(key)") }
        return s.lo...s.hi
    }

    /// Every settings window reads it, so without it the app can't run.
    package static let shared = CoreCall.required(UICatalog.self, df_ui_catalog(), "UI catalog")

    package func scene(_ kind: SceneKind) -> Scene {
        guard let s = scenes[kind.rawValue] else { fatalError("the core's catalog has no scene \(kind.rawValue)") }
        return s
    }

    package func title(_ key: String, _ raw: String) -> String {
        guard let t = options[key]?[raw] else { fatalError("the core's catalog has no title for \(key).\(raw)") }
        return t
    }

    // MARK: answers for a config

    /// The note under the scene's own controls, if it has one.
    package static func sceneNote(_ c: WallpaperConfig) -> String? { ConfigAnswers.for(c).note }

    /// The detection or air preset ("detection" or "air") the config shows, if any.
    package static func namedChoice(_ list: String, in c: WallpaperConfig) -> String? {
        list == "air" ? ConfigAnswers.for(c).air : ConfigAnswers.for(c).detection
    }

    /// How slider `id`'s value reads beside it; the bare number if the core has no such slider.
    package static func sliderText(_ id: String, _ value: Double) -> String {
        guard let text = CoreCall.text(id.withCString { df_slider_text($0, value) }) else {
            Log.error("the core has no slider \(id)")
            return "\(value)"
        }
        return text
    }

    /// The ids of the sliders the config hides.
    package static func hiddenSliders(_ c: WallpaperConfig) -> Set<String> { ConfigAnswers.for(c).hiddenSliders }

    /// `c` with the detection or air preset `name` applied; unchanged for a name not in the list.
    package static func applyingNamedChoice(_ list: String, _ name: String, to c: WallpaperConfig) -> WallpaperConfig {
        let out = CoreConfig.with(c) { h in list.withCString { l in name.withCString { df_named_choice_apply(l, $0, h) } } }
        return CoreCall.decode(WallpaperConfig.self, out, "config with \(name)", nullIsAnswer: true) ?? c
    }
}

/// The core's answers about one config, each asked for once. The settings redraw often with the
/// same config (and SwiftUI asks for each answer on every redraw), so the last config's answers
/// are kept until it changes; the config itself crosses as its `CoreConfig` handle.
final class ConfigAnswers {
    let config: WallpaperConfig

    private init(_ c: WallpaperConfig) { config = c }

    private static var last: ConfigAnswers?
    private static let lock = NSLock()

    static func `for`(_ c: WallpaperConfig) -> ConfigAnswers {
        lock.lock()
        defer { lock.unlock() }
        if let last, last.config == c { return last }
        let made = ConfigAnswers(c)
        last = made
        return made
    }

    private struct Note: Decodable { let note: String? }
    private struct Name: Decodable { let name: String? }

    private(set) lazy var note: String? =
        CoreCall.decode(Note.self, CoreConfig.with(config) { df_scene_note($0) }, "scene note")?.note
    private(set) lazy var detection: String? = choice("detection")
    private(set) lazy var air: String? = choice("air")
    private(set) lazy var hiddenSliders: Set<String> =
        CoreCall.decode(Set<String>.self, CoreConfig.with(config) { df_sliders_hidden($0) }, "hidden sliders") ?? []

    private func choice(_ list: String) -> String? {
        let out = CoreConfig.with(config) { h in list.withCString { df_named_choice($0, h) } }
        return CoreCall.decode(Name.self, out, "\(list) choice")?.name
    }
}

/// An option enum whose titles come from the catalog.
package protocol CatalogTitled: RawRepresentable where RawValue == String {
    static var catalogKey: String { get }
}

extension CatalogTitled {
    package var title: String { UICatalog.shared.title(Self.catalogKey, rawValue) }
}
