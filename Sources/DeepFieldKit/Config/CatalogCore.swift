import CDeepFieldCore
import Foundation

/// The settings windows' catalog and their questions about a config come from the Rust core
/// (`crates/core/src/catalog.rs`, `crates/core/src/tweaks.rs`), which the Windows port shares. Configs go in
/// as `CoreConfig` handles and answers come back as JSON. A change the core couldn't make leaves
/// the config as it was.
package enum CatalogCore {
    /// Every settings window reads it, so without it the app can't run.
    static func catalog() -> UICatalog { CoreCall.required(UICatalog.self, df_ui_catalog(), "UI catalog") }

    /// How slider `id`'s value reads beside it; the bare number, logged, if the core has no such
    /// slider.
    static func sliderText(_ id: String, _ value: Double) -> String {
        CoreCall.optionalText(id.withCString { df_slider_text($0, value) }, "text for slider \(id)", fallback: "\(value)")
    }

    /// `c` with the detection or air preset `name` applied; unchanged for a name not in the list.
    static func applyingNamedChoice(_ list: String, _ name: String, to c: WallpaperConfig) -> WallpaperConfig {
        let out = CoreConfig.with(c) { h in list.withCString { l in name.withCString { df_named_choice_apply(l, $0, h) } } }
        return CoreCall.answer(WallpaperConfig.self, out, "config with \(name)") ?? c
    }

    /// The note under the scene's own controls; none, logged, if the core couldn't answer.
    static func sceneNote(_ c: WallpaperConfig) -> String? {
        struct Note: Decodable { let note: String? }
        return CoreCall.optional(Note.self, CoreConfig.with(c) { df_scene_note($0) }, "scene note")?.note
    }

    /// The ids of the sliders the config hides; none, logged, if the core couldn't answer, so
    /// every slider shows.
    static func hiddenSliders(_ c: WallpaperConfig) -> Set<String> {
        CoreCall.optional(Set<String>.self, CoreConfig.with(c) { df_sliders_hidden($0) }, "hidden sliders", fallback: [])
    }

    /// The detection or air preset the config shows; none, logged, if the core couldn't answer.
    static func namedChoice(_ list: String, in c: WallpaperConfig) -> String? {
        struct Name: Decodable { let name: String? }
        let out = CoreConfig.with(c) { h in list.withCString { df_named_choice($0, h) } }
        return CoreCall.optional(Name.self, out, "\(list) choice")?.name
    }

    // MARK: tweaks

    /// The tweaks offered in `c`'s scene and whether each is on, and whether Undo All back to
    /// `base` would change anything. Undo All covers the tweaks left out too, so one turned on in
    /// another scene isn't stuck on.
    package struct TweakState: Decodable {
        package struct Row: Decodable { package let id: String; package let on: Bool }
        package let tweaks: [Row]
        package let canUndo: Bool
    }

    /// No tweaks and nothing to undo, logged, if the core couldn't answer.
    package static func tweaks(_ c: WallpaperConfig, base: WallpaperConfig) -> TweakState {
        let out = CoreConfig.with(c) { h in CoreConfig.with(base) { df_tweaks(h, $0) } }
        return CoreCall.optional(TweakState.self, out, "tweaks", fallback: TweakState(tweaks: [], canUndo: false))
    }

    /// `c` with the tweak turned on, or off back to `base`'s settings (or the defaults, when
    /// `base` had it on already).
    package static func toggling(_ id: String, _ c: WallpaperConfig, base: WallpaperConfig) -> WallpaperConfig {
        let out = CoreConfig.with(c) { h in CoreConfig.with(base) { b in id.withCString { df_tweak_toggle($0, h, b) } } }
        return CoreCall.optional(WallpaperConfig.self, out, "config with tweak \(id)", fallback: c)
    }

    /// `c` with the tweak on, whether or not it was.
    package static func applying(_ id: String, _ c: WallpaperConfig) -> WallpaperConfig {
        let out = CoreConfig.with(c) { h in id.withCString { df_tweak_apply($0, h) } }
        return CoreCall.optional(WallpaperConfig.self, out, "config with tweak \(id) on", fallback: c)
    }

    package static func undoingAll(_ c: WallpaperConfig, to base: WallpaperConfig) -> WallpaperConfig {
        let out = CoreConfig.with(c) { h in CoreConfig.with(base) { df_tweaks_undo_all(h, $0) } }
        return CoreCall.optional(WallpaperConfig.self, out, "config with the tweaks undone", fallback: c)
    }
}
