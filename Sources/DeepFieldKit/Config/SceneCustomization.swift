import Foundation

/// Everything on the Image tab: tone, glow and the pixel look.
package struct ImageSettings: Codable, Equatable {
    package var saturation, brightness, contrast, blackPoint, highlights, vignette: Double
    package var bloom, bloomRadius, bloomThreshold: Double
    package var pixelSize, levels: Int
    package var dither: DitherPattern

    package init(_ c: WallpaperConfig) {
        saturation = c.saturation; brightness = c.brightness; contrast = c.contrast
        blackPoint = c.blackPoint; highlights = c.highlights; vignette = c.vignette
        bloom = c.bloom; bloomRadius = c.bloomRadius; bloomThreshold = c.bloomThreshold
        pixelSize = c.pixelSize; levels = c.levels; dither = c.dither
    }

    /// Missing keys fall back to the defaults, so settings saved before a field existed still load.
    package init(from decoder: Decoder) throws {
        let k = try decoder.container(keyedBy: CodingKeys.self)
        // Only the defaults themselves are read strictly: falling back there would need them.
        let d = decoder.userInfo[Self.strict] != nil ? nil : Self.defaults
        func v<T: Decodable>(_ key: CodingKeys, _ fallback: (ImageSettings) -> T) throws -> T {
            if let x = try? k.decodeIfPresent(T.self, forKey: key) { return x }
            guard let d else { return try k.decode(T.self, forKey: key) }
            return fallback(d)
        }
        saturation = try v(.saturation, \.saturation); brightness = try v(.brightness, \.brightness)
        contrast = try v(.contrast, \.contrast); blackPoint = try v(.blackPoint, \.blackPoint)
        highlights = try v(.highlights, \.highlights); vignette = try v(.vignette, \.vignette)
        bloom = try v(.bloom, \.bloom); bloomRadius = try v(.bloomRadius, \.bloomRadius)
        bloomThreshold = try v(.bloomThreshold, \.bloomThreshold)
        pixelSize = try v(.pixelSize, \.pixelSize); levels = try v(.levels, \.levels); dither = try v(.dither, \.dither)
    }

    private static let strict = CodingUserInfoKey(rawValue: "imageSettingsStrict")!

    /// The default image settings, read from the flat keys of the core's default config rather
    /// than from `WallpaperConfig()`, whose own decode can reach this one.
    private static let defaults: ImageSettings = {
        let decoder = JSONDecoder()
        decoder.userInfo[strict] = true
        guard let d = try? decoder.decode(ImageSettings.self, from: Core.defaultConfig()) else {
            fatalError("the core's default config has no image settings")
        }
        return d
    }()
}

extension WallpaperConfig {
    /// The active scene's image settings (the flat fields the renderer reads).
    var image: ImageSettings {
        get { ImageSettings(self) }
        set {
            saturation = newValue.saturation; brightness = newValue.brightness; contrast = newValue.contrast
            blackPoint = newValue.blackPoint; highlights = newValue.highlights; vignette = newValue.vignette
            bloom = newValue.bloom; bloomRadius = newValue.bloomRadius; bloomThreshold = newValue.bloomThreshold
            pixelSize = newValue.pixelSize; levels = newValue.levels; dither = newValue.dither
        }
    }

    /// `self` at `other`'s place for Live Earth. Presets and preset files leave the place out
    /// unless asked: it can be where someone is.
    package func withPlace(of other: WallpaperConfig) -> WallpaperConfig {
        var c = self
        c.homeLatitude = other.homeLatitude
        c.homeLongitude = other.homeLongitude
        c.homeFromDevice = other.homeFromDevice
        return c
    }

    func hasOwnImage(_ kind: SceneKind) -> Bool { sceneImage[kind.rawValue] != nil }

    /// Turns the active scene's own image settings on (starting from the shared ones) or off
    /// (going back to the shared ones and forgetting its own).
    package var sceneHasOwnImage: Bool {
        get { hasOwnImage(scene) }
        set {
            guard newValue != sceneHasOwnImage else { return }
            if newValue {
                sharedImage = image
                sceneImage[scene.rawValue] = image
            } else {
                if let shared = sharedImage { image = shared }
                sceneImage[scene.rawValue] = nil
                sharedImage = nil
            }
        }
    }

}

// MARK: per-scene reset

/// Which saved settings belong to which scene comes from the core (`crates/core/src/customization.rs`,
/// through CustomizationCore.swift), which the Windows port shares; a new scene's keys go there.
extension WallpaperConfig {
    /// `self` with `kind`'s own settings put back to their defaults. Everything else (the sky,
    /// image, system settings and the other scenes) stays as it is.
    package func resettingScene(_ kind: SceneKind) -> WallpaperConfig { CustomizationCore.resetting(self, kind) }

    /// True when any of `kind`'s own settings differ from their defaults.
    package func isCustomized(_ kind: SceneKind) -> Bool { CustomizationCore.isCustomized(self, kind) }

    /// `kind`'s own saved keys, with its palette colors as `palette.<color>`, for the command line.
    package static func sceneKeys(_ kind: SceneKind) -> [String] { CustomizationCore.sceneKeys(kind) }

    /// The saved settings the active scene's look depends on, for comparing two looks: the same
    /// for two configs that look alike, even if one was saved and loaded since.
    package var visibleSettings: NSDictionary { CustomizationCore.visibleSettings(self) }

    /// Saved keys (and palette colors) that can't change a still of each scene, asked once
    /// because they never change.
    private static let unusedInStills = Dictionary(uniqueKeysWithValues: SceneKind.allCases.map {
        ($0, CustomizationCore.unusedInStills($0))
    })

    /// What a small still of one scene depends on: two that are equal make the same still.
    package struct StillSettings: Equatable {
        let saved: NSDictionary
        let image: ImageSettings
        /// Live Earth also shows the time, and maps that load in the background, so its stills never match.
        let time: Double?

        /// Whether a still saved by an earlier run can stand for this one: not when it shows the
        /// time, which has moved on since.
        package var lasts: Bool { time == nil }

        /// One hash of everything a saved still depends on (the time aside, see `lasts`): these settings, the app's `version` (a
        /// release can change any scene's look) and the still's size. Sorted keys keep equal
        /// settings equal across runs. FNV-1a, since Swift's own hasher is seeded per process.
        package func cacheKey(version: String, width: Int, height: Int) -> String? {
            var dict: [String: Any] = ["saved": saved, "version": version, "size": "\(width)x\(height)"]
            if let data = try? JSONEncoder().encode(image), let i = try? JSONSerialization.jsonObject(with: data) {
                dict["image"] = i
            }
            guard let data = try? JSONSerialization.data(withJSONObject: dict, options: [.sortedKeys]) else { return nil }
            var h: UInt64 = 0xcbf2_9ce4_8422_2325
            for b in data {
                h ^= UInt64(b)
                h = h &* 0x0000_0100_0000_01b3
            }
            return String(format: "%016llx", h)
        }
    }

    /// `StillSettings` for each of `kinds`, empty if the config can't be encoded or the core can't
    /// switch it (logged). They share one encoding, which is the slow part, and one core call for
    /// each scene's switched tilt and image settings. The pixel size is left out, since these
    /// stills fix it.
    package func stillSettings(_ kinds: [SceneKind], at now: Date) -> [SceneKind: StillSettings] {
        guard let data = try? JSONEncoder().encode(self),
              let dict = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let palette = dict["palette"] as? [String: Any],
              let looks = CustomizationCore.switchedLooks(self, kinds) else { return [:] }
        return Dictionary(uniqueKeysWithValues: kinds.compactMap { kind in
            guard let look = looks[kind.rawValue] else { return nil }
            let unused = Self.unusedInStills[kind]!
            var saved = dict.filter { !unused.keys.contains($0.key) }
            saved["palette"] = palette.filter { !unused.palette.contains($0.key) }
            var image = look.image
            image.pixelSize = 1
            if kind.hasTilt { saved["tilt"] = look.tilt }
            return (kind, StillSettings(saved: saved as NSDictionary, image: image,
                                        time: kind.drawsRealSky ? now.timeIntervalSince1970 : nil))
        })
    }
}
