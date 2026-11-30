import CDeepFieldCore
import Foundation

/// The moment Live Earth shows, for the parts of the app outside its frames (the core works out
/// its own): the cloud history, the Customize window's sun and Moon, and the dev commands.
enum LiveEarthClock {
    /// Dev (`--earth-timelapse`, `deepfield render`): Earth seconds per second of the scene's clock,
    /// 0 for real time. The core renders the frames, so it gets the same rate.
    static var timeLapse = 0.0 { didSet { df_set_earth_time_lapse(timeLapse) } }

    /// Now, or the time it's frozen at, run forward by the time-lapse.
    static func date(_ c: WallpaperConfig, elapsed t: Double = 0) -> Date {
        let base = c.earthFreezeTime ? Date(timeIntervalSince1970: c.earthFrozenTime) : Date()
        return base.addingTimeInterval(timeLapse * t)
    }
}
