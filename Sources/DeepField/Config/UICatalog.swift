import CDeepFieldCore
import Foundation

/// The settings windows' words and named choices: option titles, scene blurbs and notes, the black
/// hole merger's detections, the eclipse air presets, the welcome guide's tweaks and the
/// schedule's transitions. They come from the Rust core (`core/src/catalog.rs`), which the Windows
/// port shares, read once. `--check-core` decodes the catalog and checks every case the Mac shows
/// has its entry, so a failure here is a bug.
struct UICatalog: Decodable {
    struct Scene: Decodable {
        let blurb: String
        let details: String?
        let sharedNote: String?
    }

    struct Named: Decodable { let name: String }

    struct Tweak: Decodable {
        let id: String
        let title: String
        let detail: String
        let skyOnly: Bool
    }

    struct Transition: Decodable {
        let id: String
        let help: String
        let shaderIndex: Float
    }

    /// A slider (`core/src/sliders.rs`); its value text and whether it shows come from the core
    /// apart, as they change with the config.
    struct Slider: Decodable {
        let id: String
        let key: String
        let title: String
        let lo: Double
        let hi: Double
        let step: Double?
        let help: String?
        /// Whether the config can hide it.
        let conditional: Bool
    }

    /// A whole-number setting's stepper range (`core/src/sliders.rs`), by its saved key.
    struct Stepper: Decodable {
        let key: String
        let lo: Int
        let hi: Int
    }

    /// Each option enum's titles by raw value, under the enum's `catalogKey`.
    let options: [String: [String: String]]
    let scenes: [String: Scene]
    let detections: [Named]
    let airPresets: [Named]
    let tweaks: [Tweak]
    let transitions: [Transition]
    let sliders: [Slider]
    let steppers: [Stepper]

    private enum CodingKeys: String, CodingKey {
        case options, scenes, detections, airPresets, tweaks, transitions, sliders, steppers
    }

    private var slidersByID: [String: Slider] = [:]

    init(from decoder: Decoder) throws {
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

    func slider(_ id: String) -> Slider {
        guard let s = slidersByID[id] else { fatalError("the core has no slider \(id)") }
        return s
    }

    /// The range the stepper for setting `key` steps through.
    func stepper(_ key: String) -> ClosedRange<Int> {
        guard let s = steppers.first(where: { $0.key == key }) else { fatalError("the core has no stepper \(key)") }
        return s.lo...s.hi
    }

    static let shared: UICatalog = {
        guard let data = CoreText.take(df_ui_catalog(), "UI catalog"),
              let c = try? JSONDecoder().decode(UICatalog.self, from: data) else {
            fatalError("the core's UI catalog didn't decode")
        }
        return c
    }()

    func scene(_ kind: SceneKind) -> Scene {
        guard let s = scenes[kind.rawValue] else { fatalError("the core's catalog has no scene \(kind.rawValue)") }
        return s
    }

    func title(_ key: String, _ raw: String) -> String {
        guard let t = options[key]?[raw] else { fatalError("the core's catalog has no title for \(key).\(raw)") }
        return t
    }

    // MARK: answers for a config

    /// The note under the scene's own controls, if it has one.
    static func sceneNote(_ c: WallpaperConfig) -> String? { ConfigAnswers.for(c).note }

    /// The detection or air preset ("detection" or "air") the config shows, if any.
    static func namedChoice(_ list: String, in c: WallpaperConfig) -> String? {
        list == "air" ? ConfigAnswers.for(c).air : ConfigAnswers.for(c).detection
    }

    /// How slider `id`'s value reads beside it.
    static func sliderText(_ id: String, _ value: Double) -> String {
        guard let data = CoreText.take(id.withCString { df_slider_text($0, value) }, "slider text") else {
            fatalError("the core has no slider \(id)")
        }
        return String(decoding: data, as: UTF8.self)
    }

    /// The ids of the sliders the config hides.
    static func hiddenSliders(_ c: WallpaperConfig) -> Set<String> { ConfigAnswers.for(c).hiddenSliders }

    /// `c` with the detection or air preset `name` applied; unchanged for a name not in the list.
    static func applyingNamedChoice(_ list: String, _ name: String, to c: WallpaperConfig) -> WallpaperConfig {
        let out = list.withCString { l in name.withCString { n in CoreText.json(c).withCString { df_named_choice_apply(l, n, $0) } } }
        guard out != nil else { return c }
        return CoreText.decode(WallpaperConfig.self, out, "config with \(name)")
    }
}

/// The core's answers about one config, each asked for once. The settings redraw often with the
/// same config (and SwiftUI asks for each answer on every redraw), while encoding it for the core
/// takes about 100 us, so the last config's answers are kept until it changes.
final class ConfigAnswers {
    let config: WallpaperConfig
    private lazy var json = CoreText.json(config)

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
        CoreText.decode(Note.self, json.withCString { df_scene_note($0) }, "scene note").note
    private(set) lazy var detection: String? = choice("detection")
    private(set) lazy var air: String? = choice("air")
    private(set) lazy var hiddenSliders: Set<String> =
        CoreText.decode(Set<String>.self, json.withCString { df_sliders_hidden($0) }, "hidden sliders")

    private func choice(_ list: String) -> String? {
        CoreText.decode(Name.self, list.withCString { l in json.withCString { df_named_choice(l, $0) } }, "\(list) choice").name
    }
}

/// An option enum whose titles come from the catalog.
protocol CatalogTitled: RawRepresentable where RawValue == String {
    static var catalogKey: String { get }
}

extension CatalogTitled {
    var title: String { UICatalog.shared.title(Self.catalogKey, rawValue) }
}

/// Configs and text crossing to the core for the catalog's answers.
enum CoreText {
    static func json(_ c: WallpaperConfig) -> String {
        guard let data = try? JSONEncoder().encode(c), let text = String(data: data, encoding: .utf8) else {
            fatalError("the config couldn't be encoded for the core")
        }
        return text
    }

    static func take(_ s: UnsafeMutablePointer<CChar>?, _ what: String) -> Data? {
        guard let s else { return nil }
        defer { df_string_free(s) }
        return Data(bytes: s, count: strlen(s))
    }

    static func decode<T: Decodable>(_ type: T.Type, _ s: UnsafeMutablePointer<CChar>?, _ what: String) -> T {
        guard let data = take(s, what), let v = try? JSONDecoder().decode(type, from: data) else {
            fatalError("the core couldn't give the \(what)")
        }
        return v
    }
}
