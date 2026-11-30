import CDeepFieldCore
import Foundation

/// The phone export's and the lock screen still's plans come from the Rust core
/// (`core/src/phone.rs`, `core/src/still.rs`), which the Windows port shares. Configs and plans
/// cross as JSON; rendering, encoding and setting the pictures stay here.
enum StillCore {
    private static func json<T: Encodable>(_ v: T) -> String? {
        (try? JSONEncoder().encode(v)).flatMap { String(data: $0, encoding: .utf8) }
    }

    private static func take<T: Decodable>(_ s: UnsafeMutablePointer<CChar>?) -> T? {
        guard let s else { return nil }
        defer { df_string_free(s) }
        return try? JSONDecoder().decode(T.self, from: Data(bytes: s, count: strlen(s)))
    }

    static let phoneModels: [PhoneModel] = {
        // a fixed list in the core: the Phone section and --device need it
        guard let models: [PhoneModel] = take(df_phone_models()), !models.isEmpty else {
            fatalError("the core's phone models didn't decode")
        }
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
        guard let config = json(c), let options = json(o) else { return nil }
        return take(config.withCString { c in options.withCString { df_phone_plan(c, $0) } })
    }

    /// `a` (4-byte pixels in rows `width` wide) moved towards `b` by `weight`.
    static func dissolve(_ a: inout [UInt8], _ b: [UInt8], width: Int, weight: Double, cells: Bool) {
        let n = min(a.count, b.count)
        a.withUnsafeMutableBufferPointer { pa in
            b.withUnsafeBufferPointer { pb in
                df_phone_dissolve(pa.baseAddress, pb.baseAddress, n, UInt32(width), weight, cells)
            }
        }
    }

    /// What the lock screen still depends on: equal looks need no new still.
    static func lockLook(_ c: WallpaperConfig) -> WallpaperConfig {
        // the config is Codable with no failing values, so the core always reads it (--check-core)
        guard let look: WallpaperConfig = json(c).flatMap({ j in take(j.withCString { df_lock_still_look($0) }) }) else {
            fatalError("the core couldn't read the config")
        }
        return look
    }

    /// The moment the lock screen still shows.
    static func representativeTime(_ c: WallpaperConfig) -> Double {
        guard let t = json(c).map({ j in j.withCString { df_lock_still_time($0) } }), !t.isNaN else {
            fatalError("the core couldn't read the config")
        }
        return t
    }

    /// How to render the lock screen still for a screen of `width` x `height` pixels.
    struct LockPlan: Decodable {
        let config: WallpaperConfig
        let time: Double
        let factor: Int   // output pixels per shaded pixel
        let nearest: Bool // crisp cells (dithered) or smooth upscaling
    }

    static func lockPlan(_ c: WallpaperConfig, width: Int, height: Int) -> LockPlan? {
        json(c).flatMap { j in take(j.withCString { df_lock_still_plan($0, UInt32(width), UInt32(height)) }) }
    }
}
