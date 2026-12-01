import AppKit
import DeepFieldKit

extension FrameCapture {
    /// AppKit's PNG encoder, kept app-side so FrameCapture has no AppKit.
    static func writePNG(_ image: CGImage, to url: URL) throws {
        let rep = NSBitmapImageRep(cgImage: image)
        guard let data = rep.representation(using: .png, properties: [:]) else {
            throw CocoaError(.fileWriteUnknown)
        }
        try data.write(to: url, options: .atomic)
    }
}
