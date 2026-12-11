/// The frame rates Customize offers, and which display link ticks draw at one.
package enum FrameRate {
    /// The slowest rate offered.
    package static let slowest = 10
    /// Above the refresh rate of any display (the fastest sold are 600 Hz and up). The display link
    /// never ticks faster than its display, so a higher rate runs at the display's maximum.
    package static let limit = 1000

    /// Every whole rate from 10 up that each display's refresh rate is a multiple of, so every
    /// frame stays on screen for the same number of refreshes, plus the saved rate whatever set
    /// it. Displays with no common rate that high get the slowest display's own; an unknown
    /// display counts as 60 Hz. As `frame_rate_choices` in crates/desktop/src/frame_loop.rs.
    package static func choices(displays: [Int], current: Int) -> [Int] {
        var hz = displays.filter { (1...limit).contains($0) }
        if hz.isEmpty { hz = [60] }
        let lowest = hz.min() ?? 60
        let span = slowest <= lowest ? Array(slowest...lowest) : []
        var rates = span.filter { r in hz.allSatisfy { $0 % r == 0 } }
        if rates.isEmpty { rates = span.filter { lowest % $0 == 0 } }
        if rates.isEmpty { rates = [lowest] }      // a display slower than 10 Hz
        return rates.including(current)
    }

    /// The rate to ask the display link for on a display refreshing at `displayHz`: the frame
    /// rate itself when the display's rate is a whole multiple of it, so every tick draws, and
    /// otherwise the slowest rate the display divides into that is at least twice the frame rate,
    /// for `FramePacer` to pick ticks from without waking much more than it draws. Asked for 24, a
    /// 60 Hz display ticks at 30 Hz, and drawing every tick made 30 fps.
    package static func linkRate(fps: Double, displayHz: Double) -> Double {
        guard displayHz > 0, fps > 0, fps < displayHz else { return fps }
        let ratio = displayHz / fps
        if abs(ratio - ratio.rounded()) < 1e-6 { return fps }
        let hz = Int(displayHz.rounded())
        let slowest = (1...hz).first { hz % $0 == 0 && Double($0) >= 2 * fps } ?? hz
        return Double(slowest)
    }
}

/// Which display link ticks draw a frame. Frames fall due 1/fps apart on a clock of their own,
/// not counted from the last frame, so ticks that don't divide the rate evenly still average it:
/// 24 fps on 60 Hz ticks draws 3, 2, 3, 2 ticks apart. A link ticking no faster than the frame
/// rate draws every tick. Like the Windows and Linux loop (`next_frame` in
/// crates/desktop/src/frame_loop.rs), a pacer that fell behind starts again from the tick.
package struct FramePacer {
    private var next = -Double.infinity

    package init() {}

    /// The next tick draws, whenever it comes.
    package mutating func reset() { next = -.infinity }

    /// Whether the tick at `now` draws, with the link ticking every `tickPeriod` seconds.
    package mutating func isDue(at now: Double, fps: Double, tickPeriod: Double) -> Bool {
        let interval = 1 / fps
        if interval <= tickPeriod * 1.1 {
            next = now + interval
            return true
        }
        // a quarter tick of slack, so a tick that jitter brings in a little early still draws
        guard now >= next - tickPeriod * 0.25 else { return false }
        let after = next + interval
        next = after < now ? now + interval : after
        return true
    }
}

extension Array where Element: Hashable & Comparable {
    /// These in order without repeats, plus the current value, so a picker always has it to show
    /// whatever set it (a preset, the command line, a hand-edited save).
    package func including(_ current: Element) -> [Element] { Set(self + [current]).sorted() }
}
