import CDeepFieldCore
import Foundation

/// The moment Live Earth shows, for the parts of the app outside its frames: the cloud history,
/// the Customize window's sun and Moon, and the dev commands. The formula is the core's, the one
/// its frames use.
package enum LiveEarthClock {
    /// Dev (`--earth-timelapse`): Earth seconds per second of the scene's clock, 0 for real time.
    /// The default for frames that aren't given their own rate.
    package static var timeLapse = 0.0

    /// Now, or the time it's frozen at, run forward by the time-lapse. A frame passes the `now`
    /// it gave the core, so both see the same moment.
    package static func date(_ c: WallpaperConfig, elapsed t: Double = 0, now: Double = Date().timeIntervalSince1970,
                             timeLapse: Double = LiveEarthClock.timeLapse) -> Date {
        Date(timeIntervalSince1970: CoreConfig.with(c) { df_live_earth_date($0, t, now, timeLapse) })
    }
}
