import Foundation

/// An iPhone screen, in portrait pixels.
struct PhoneModel: Hashable, Identifiable, Decodable {
    let key: String          // for `--device`
    let name: String
    let width: Int, height: Int
    var id: String { key }

    static var presets: [PhoneModel] { StillCore.phoneModels }
}

/// What the Mobile tab (or `--mobile-export`) asks for, on top of the current scene settings.
struct MobileOptions: Equatable, Encodable {
    var width = 1320, height = 2868
    var smooth = false
    var pixelSize = 0              // 0 = automatic
    var framing = PhoneFraming()
    /// How much faster than the wallpaper the Live Photo moves (its 3 s would barely show the
    /// wallpaper's slow drift).
    var motionSpeed = 2.0

    static func clampedSide(_ v: Int) -> Int { StillCore.clampedSide(v) }
    static func autoPixelSize(desktop: Int) -> Int { StillCore.autoPixelSize(desktop: desktop) }
}

/// Renders the current scene as an iPhone wallpaper: a portrait still, and a short loop paired
/// with it as a Live Photo (a HEIC still and a QuickTime movie that share a content identifier).
enum MobileExport {
    /// Everything needed to render, from the core (`core/src/phone.rs`): the adjusted config, the
    /// output size, and the shaded size.
    struct Plan: Decodable, Equatable {
        let config: WallpaperConfig
        let width: Int, height: Int
        let factor: Int                 // output pixels per shaded pixel
        let nearest: Bool               // crisp cells (dithered) or smooth upscaling
        var shadedWidth: Int { (width + factor - 1) / factor }
        var shadedHeight: Int { (height + factor - 1) / factor }
        let stillTime: Double
        let loop: Loop
        let baseName: String
    }

    /// The Live Photo's motion: `duration` seconds at `fps`, with the still in the middle,
    /// covering `speed` times as much scene time. The last `fade` seconds dissolve into the
    /// frames before the start, so it loops.
    struct Loop: Decodable, Equatable {
        let duration: Double, fps: Int, fade: Double, speed: Double
        var frames: Int { Int((duration * Double(fps)).rounded()) }
        var stillOffset: Double { duration / 2 }
    }

    static func plan(_ base: WallpaperConfig, _ o: MobileOptions) -> Plan {
        // the config is Codable with no failing values, so the core always reads it (--check-core)
        guard let plan = StillCore.plan(base, o) else { fatalError("the core couldn't read the config") }
        return plan
    }
}
