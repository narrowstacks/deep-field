import CDeepFieldCore
import Foundation

/// The settings windows' words and named choices: option titles, scene blurbs and notes, the black
/// hole merger's detections, the eclipse air presets, the welcome guide's tweaks and the
/// schedule's transitions. They come from the Rust core (`core/src/catalog.rs`), which the Windows
/// port shares, read once. The core always hands them over (--check-core), so a failure is a bug.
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

    /// Each option enum's titles by raw value, under the enum's `catalogKey`.
    let options: [String: [String: String]]
    let scenes: [String: Scene]
    let detections: [Named]
    let airPresets: [Named]
    let tweaks: [Tweak]
    let transitions: [Transition]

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
    static func sceneNote(_ c: WallpaperConfig) -> String? {
        struct Note: Decodable { let note: String? }
        return CoreText.decode(Note.self, CoreText.json(c).withCString { df_scene_note($0) }, "scene note").note
    }

    /// The detection or air preset ("detection" or "air") the config shows, if any.
    static func namedChoice(_ list: String, in c: WallpaperConfig) -> String? {
        struct Name: Decodable { let name: String? }
        return CoreText.decode(Name.self, list.withCString { l in CoreText.json(c).withCString { df_named_choice(l, $0) } },
                               "\(list) choice").name
    }

    /// `c` with the detection or air preset `name` applied; unchanged for a name not in the list.
    static func applyingNamedChoice(_ list: String, _ name: String, to c: WallpaperConfig) -> WallpaperConfig {
        let out = list.withCString { l in name.withCString { n in CoreText.json(c).withCString { df_named_choice_apply(l, n, $0) } } }
        guard out != nil else { return c }
        return CoreText.decode(WallpaperConfig.self, out, "config with \(name)")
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
