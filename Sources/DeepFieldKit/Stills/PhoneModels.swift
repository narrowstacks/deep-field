import Foundation

/// An iPhone screen, in portrait pixels.
package struct PhoneModel: Hashable, Identifiable, Decodable {
    package let key: String          // for `--device`
    package let name: String
    package let width: Int, height: Int
    package var id: String { key }

    package static var presets: [PhoneModel] { StillCore.phoneModels }
}

/// What the Mobile tab (or `--mobile-export`) asks for, on top of the current scene settings.
package struct MobileOptions: Equatable, Encodable {
    package var width = 1320, height = 2868
    package var smooth = false
    package var pixelSize = 0              // 0 = automatic
    package var framing = PhoneFraming()
    /// How much faster than the wallpaper the Live Photo moves (its 3 s would barely show the
    /// wallpaper's slow drift).
    package var motionSpeed = 2.0

    package init() {}

    package static func clampedSide(_ v: Int) -> Int { StillCore.clampedSide(v) }
    package static func autoPixelSize(desktop: Int) -> Int { StillCore.autoPixelSize(desktop: desktop) }
}

/// Renders the current scene as an iPhone wallpaper: a portrait still, and a short loop paired
/// with it as a Live Photo (a HEIC still and a QuickTime movie that share a content identifier).
/// The plan is here; the Mac app adds the rendering and encoding
/// (`Sources/DeepField/Mobile/MobileExport.swift`).
package enum MobileExport {
    /// Everything needed to render, from the core (`crates/core/src/phone.rs`): the adjusted config, the
    /// output size, and the shaded size.
    package struct Plan: Decodable, Equatable {
        package let config: WallpaperConfig
        package let width: Int, height: Int
        package let factor: Int                 // output pixels per shaded pixel
        package let nearest: Bool               // crisp cells (dithered) or smooth upscaling
        package var shadedWidth: Int { (width + factor - 1) / factor }
        package var shadedHeight: Int { (height + factor - 1) / factor }
        package let stillTime: Double
        package let loop: Loop
        package let baseName: String
    }

    /// The Live Photo's motion: `duration` seconds at `fps`, with the still in the middle,
    /// covering `speed` times as much scene time. The last `fade` seconds dissolve into the
    /// frames before the start, so it loops.
    package struct Loop: Decodable, Equatable {
        package let duration: Double, fps: Int, fade: Double, speed: Double
        package var frames: Int { Int((duration * Double(fps)).rounded()) }
        package var stillOffset: Double { duration / 2 }
    }

    /// The core's plan, or nil (logged by `CoreCall`) if it couldn't make one. That's a bug, since
    /// the config is Codable with no failing values (--check-core), so callers say the export isn't
    /// available instead of stopping the app.
    package static func plan(_ base: WallpaperConfig, _ o: MobileOptions) -> Plan? {
        StillCore.plan(base, o)
    }
}
