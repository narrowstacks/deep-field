import CoreGraphics
import DeepFieldKit
import Foundation
import ImageIO
import UniformTypeIdentifiers

/// The scene gallery's stills, kept on disk between runs, so a slow GPU doesn't leave the gallery
/// empty for seconds while every scene bakes: one PNG per scene and size in the caches folder, at
/// one pixel per dither cell, with the hash of what it depends on (`StillSettings.cacheKey`) in
/// its Description. Windows and Linux keep theirs the same way (crates/core/src/thumbnail_cache.rs).
enum ThumbnailCache {
    static let directory: URL? = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first?
        .appendingPathComponent("DeepField/Thumbnails", isDirectory: true)

    private static func url(_ kind: SceneKind, width: Int, height: Int) -> URL? {
        directory?.appendingPathComponent("\(kind.rawValue)-\(width)x\(height).png")
    }

    /// The saved still of `kind` at this size and its key, or nil when there's none that reads.
    static func load(_ kind: SceneKind, width: Int, height: Int) -> (key: String, image: CGImage)? {
        guard let url = url(kind, width: width, height: height),
              let source = CGImageSourceCreateWithURL(url as CFURL, nil),
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil),
              image.width == width, image.height == height,
              let props = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              let png = props[kCGImagePropertyPNGDictionary] as? [CFString: Any],
              let key = png[kCGImagePropertyPNGDescription] as? String else { return nil }
        return (key, image)
    }

    /// Saves `image` as `kind`'s still under `key`, written beside the file and renamed over it so
    /// a reader never sees half of one. A failure only costs a render next time.
    static func save(_ image: CGImage, kind: SceneKind, key: String) {
        guard let dir = directory, let url = url(kind, width: image.width, height: image.height) else { return }
        let staged = dir.appendingPathComponent("\(UUID().uuidString).tmp")
        do {
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            guard let dest = CGImageDestinationCreateWithURL(staged as CFURL, UTType.png.identifier as CFString, 1, nil)
            else { throw CocoaError(.fileWriteUnknown) }
            let props = [kCGImagePropertyPNGDictionary: [kCGImagePropertyPNGDescription: key]] as CFDictionary
            CGImageDestinationAddImage(dest, image, props)
            guard CGImageDestinationFinalize(dest), rename(staged.path, url.path) == 0 else {
                throw CocoaError(.fileWriteUnknown)
            }
        } catch {
            try? FileManager.default.removeItem(at: staged)
            Log.warning("couldn't save the gallery still \(url.lastPathComponent): \(error)")
        }
    }
}
