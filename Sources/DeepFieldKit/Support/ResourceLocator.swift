import Foundation

/// Finds the files the app reads at run time (shaders, Earth maps). They aren't SwiftPM resources:
/// scripts/build-app.sh copies them into the app's Resources, and a `swift build` binary finds the
/// repo's copy by walking up from its own path.
package enum ResourceLocator {
    /// The app bundle's Resources/`bundled`, or else the repo's `repo` folder in the executable's
    /// folder or up to five levels above it. A folder counts only if it holds `marker`.
    package static func directory(bundled: String, repo: String, marker: String) -> URL? {
        let fm = FileManager.default
        if let res = Bundle.main.resourceURL?.appendingPathComponent(bundled),
           fm.fileExists(atPath: res.appendingPathComponent(marker).path) { return res }
        var dir = URL(fileURLWithPath: CommandLine.arguments[0]).resolvingSymlinksInPath().deletingLastPathComponent()
        for _ in 0..<6 {
            let candidate = dir.appendingPathComponent(repo)
            if fm.fileExists(atPath: candidate.appendingPathComponent(marker).path) { return candidate }
            dir.deleteLastPathComponent()
        }
        return nil
    }
}
