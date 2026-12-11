import Foundation

/// The rendering's runtime flags from UserDefaults (`defaults write com.narrowstacks.DeepField
/// <key> -bool true`), apart from the app's own Settings so the renderer needs nothing from the
/// app.
package enum RenderFlags {
    private static let d = UserDefaults.standard
    /// Dev only: the wallpaper waits for each bake to finish before drawing from it.
    package static var debug: Bool { d.bool(forKey: "debug") }
    /// Testing only: keep rendering even when the desktop is covered.
    package static var ignoreOcclusion: Bool { d.bool(forKey: "ignoreOcclusion") }
    /// Testing only: act as if the system's Reduce motion setting were on (`-reduceMotion YES` on
    /// the command line, or `defaults write`).
    package static var reduceMotion: Bool { d.bool(forKey: "reduceMotion") }

    /// Frame rate after power and thermal caps.
    package static var effectiveFPS: Double {
        var f = Double(ConfigStore.shared.config.fps)
        let info = ProcessInfo.processInfo
        if info.isLowPowerModeEnabled { f = min(f, 12) }
        if info.thermalState == .serious || info.thermalState == .critical { f = min(f, 8) }
        return f
    }
}
