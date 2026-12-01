import CDeepFieldCore
import Foundation

/// The phone export's and the lock screen still's plans come from the Rust core
/// (`core/src/phone.rs`, `core/src/still.rs`), which the Windows port shares. Configs go in as
/// `CoreConfig` handles and plans come back as JSON; rendering, encoding and setting the pictures
/// stay here.
package enum StillCore {
    /// A fixed list in the core that the Phone section and --device can't do without.
    static let phoneModels: [PhoneModel] = {
        let models = CoreCall.required([PhoneModel].self, df_phone_models(), "phone models")
        if models.isEmpty { fatalError("the core has no phone models") }
        return models
    }()

    /// A phone side clamped to the export's range.
    static func clampedSide(_ v: Int) -> Int { Int(df_phone_clamped_side(Int64(v))) }

    /// The phone export's cell size when it's automatic, for the wallpaper's.
    static func autoPixelSize(desktop: Int) -> Int { Int(df_phone_auto_pixel_size(Int64(desktop))) }

    static func plan(_ c: WallpaperConfig, _ o: MobileOptions) -> MobileExport.Plan? {
        // the core takes sides as unsigned and clamps them itself
        var o = o
        o.width = max(0, o.width); o.height = max(0, o.height)
        guard let options = CoreCall.json(o) else { return nil }
        let out = CoreConfig.with(c) { h in options.withCString { df_phone_plan(h, $0) } }
        return CoreCall.decode(MobileExport.Plan.self, out, "phone export plan")
    }

    /// `a` (4-byte pixels in rows `width` wide) moved towards `b` by `weight`.
    package static func dissolve(_ a: inout [UInt8], _ b: [UInt8], width: Int, weight: Double, cells: Bool) {
        let n = min(a.count, b.count)
        a.withUnsafeMutableBufferPointer { pa in
            b.withUnsafeBufferPointer { pb in
                df_phone_dissolve(pa.baseAddress, pb.baseAddress, n, UInt32(width), weight, cells)
            }
        }
    }

    /// What the lock screen still depends on: equal looks need no new still. The whole config if
    /// the core couldn't answer, so a change still makes a new one.
    package static func lockLook(_ c: WallpaperConfig) -> WallpaperConfig {
        CoreCall.decode(WallpaperConfig.self, CoreConfig.with(c) { df_lock_still_look($0) }, "lock screen look") ?? c
    }

    /// The moment the lock screen still shows; 0 if the core couldn't answer.
    static func representativeTime(_ c: WallpaperConfig) -> Double {
        let t = CoreConfig.with(c) { df_lock_still_time($0) }
        guard !t.isNaN else {
            Log.error("the core couldn't give the lock screen still's moment")
            return 0
        }
        return t
    }

    /// How to render the lock screen still for a screen of `width` x `height` pixels.
    package struct LockPlan: Decodable {
        package let config: WallpaperConfig
        package let time: Double
        package let factor: Int   // output pixels per shaded pixel
        package let nearest: Bool // crisp cells (dithered) or smooth upscaling
    }

    package static func lockPlan(_ c: WallpaperConfig, width: Int, height: Int) -> LockPlan? {
        let out = CoreConfig.with(c) { df_lock_still_plan($0, UInt32(width), UInt32(height)) }
        return CoreCall.decode(LockPlan.self, out, "lock screen still plan")
    }
}
