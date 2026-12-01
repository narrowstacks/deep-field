import AppKit
import AVFoundation
import CDeepFieldCore
import UniformTypeIdentifiers

/// `deepfield render`: stills, videos, time-lapses, GIFs and PNG sequences, rendered offscreen in
/// this process from the saved settings (or the defaults) plus any changes. Renders are
/// deterministic: events use the same seed as the wallpaper, and nothing is fetched.
enum RenderCommand {
    private static let stillTypes: [String: UTType] = ["png": .png, "jpg": .jpeg, "jpeg": .jpeg, "heic": .heic,
                                                       "tif": .tiff, "tiff": .tiff]

    /// The render command's options, parsed.
    static func arguments(_ argv: [String]) throws -> ParsedArgs {
        try ParsedArgs(argv,
                       values: ["--scene", "--preset", "--config", "--demo", "--size", "--scale", "--time",
                                "--duration", "--fps", "--speed", "--codec", "--bitrate"],
                       flags: ["--defaults", "--smooth", "--no-events", "--open", "--quiet", "--loop"])
    }

    /// What to render, worked out by the core (`core/src/cli/render.rs`, shared with Windows).
    struct Plan {
        var out: String
        var ext: String
        /// "still", "frames" or "video"
        var output: String
        var config: WallpaperConfig
        var demo: [UInt64: Double]
        var width, height: Int
        var time: Double
        var events, smooth, quiet, open: Bool
        var motion: (fps: Int, duration: Double, speed: Double, blend: Double)?
        var codec: String?
        var bitrate: Double?
    }

    /// The plan for `argv`, and notes about clamped values (which come back even when it fails).
    /// `base` gives the settings to start from without `--defaults`.
    static func plan(_ argv: [String], cwd: String, display: [Int]? = nil,
                     base: () -> WallpaperConfig) -> (notes: [String], plan: Result<Plan, CLIError>) {
        let defaults = (try? arguments(argv))?.has("--defaults") ?? true
        var context: [String: Any] = ["cwd": cwd, "home": NSHomeDirectory(), "display": display ?? mainDisplay()]
        if !defaults, let c = try? JSONSerialization.jsonObject(with: JSONEncoder().encode(base())) { context["base"] = c }
        if let p = try? JSONSerialization.jsonObject(with: JSONEncoder().encode(PresetStore.shared.presets)) { context["presets"] = p }
        guard let args = CLICore.list(argv), let ctx = try? JSONSerialization.data(withJSONObject: context),
              let r = CLICore.object(CLICore.take(df_cli_render_plan(args, String(decoding: ctx, as: UTF8.self)))) else {
            return ([], .failure(CLIError("the command line couldn't be read")))
        }
        let notes = r["notes"] as? [String] ?? []
        if let e = r["error"] as? String { return (notes, .failure(CLIError(e))) }
        guard let p = r["plan"] as? [String: Any], let cj = p["config"],
              let cd = try? JSONSerialization.data(withJSONObject: cj),
              let config = try? JSONDecoder().decode(WallpaperConfig.self, from: cd) else {
            return (notes, .failure(CLIError("the command line couldn't be read")))
        }
        var demo: [UInt64: Double] = [:]
        for (k, v) in p["demo"] as? [String: Double] ?? [:] { if let id = UInt64(k) { demo[id] = v } }
        let m = p["motion"] as? [String: Any]
        return (notes, .success(Plan(
            out: p["out"] as? String ?? "", ext: p["ext"] as? String ?? "", output: p["output"] as? String ?? "",
            config: config, demo: demo, width: p["width"] as? Int ?? 0, height: p["height"] as? Int ?? 0,
            time: p["time"] as? Double ?? 0, events: p["events"] as? Bool ?? true, smooth: p["smooth"] as? Bool ?? false,
            quiet: p["quiet"] as? Bool ?? false, open: p["open"] as? Bool ?? false,
            motion: m.map { (fps: $0["fps"] as? Int ?? 24, duration: $0["duration"] as? Double ?? 10,
                             speed: $0["speed"] as? Double ?? 1, blend: $0["blend"] as? Double ?? 0) },
            codec: p["codec"] as? String, bitrate: p["bitrate"] as? Double)))
    }

    static func run(_ argv: [String], cwd: String) throws -> Int32 {
        let (notes, result) = plan(argv, cwd: cwd, base: savedConfig)
        notes.forEach { CLI.stderr($0) }
        let p = try result.get()
        if !p.demo.isEmpty { ConfigStore.shared.demoEvents.merge(p.demo) { _, new in new } }
        LiveEarthFeeds.shared.allowNetwork = false
        HistoricalClouds.shared.blocking = true   // a past moment waits for that day's clouds
        let size = (width: p.width, height: p.height)

        if let m = p.motion {
            // Live Earth's clock follows the scene's, so a time-lapse shows the day going by
            if p.config.scene == .liveEarth { LiveEarthClock.timeLapse = 1 }
            let movie = MotionPlan(config: p.config, width: size.width, height: size.height, smooth: p.smooth,
                                   start: p.time, duration: m.duration, fps: m.fps, speed: m.speed, blend: m.blend, events: p.events)
            let sink: FrameSink
            if p.output == "frames" {
                sink = try PNGSequenceSink(folder: p.out)
            } else if p.ext == "gif" {
                sink = try GIFSink(url: URL(fileURLWithPath: p.out), fps: m.fps, frames: movie.frames)
            } else {
                sink = try MovieSink(url: URL(fileURLWithPath: p.out), width: size.width, height: size.height, fps: m.fps,
                                     codec: p.codec, bitrate: p.bitrate, mov: p.ext == "mov")
            }
            try movie.render(into: sink, progress: p.quiet ? nil : progressPrinter(movie.frames))
            try sink.finish()
        } else {
            try renderStill(p.config, size: size, time: p.time, events: p.events, smooth: p.smooth, to: p.out, ext: p.ext)
        }
        if !p.quiet { CLI.stderr("Wrote \(p.out)") }
        if p.open { NSWorkspace.shared.open(URL(fileURLWithPath: p.out)) }
        return 0
    }

    // MARK: settings

    /// The running app's settings (they may not be saved yet), or the saved ones.
    private static func savedConfig() -> WallpaperConfig {
        if let reply = CLIClient.send(["get", "--raw"], cwd: "/"), reply.code == 0,
           let c = WallpaperConfig.decodeLive(Data(reply.out.utf8)) {
            return c
        }
        return ConfigStore.shared.config
    }

    /// The main display's size in pixels, the default output size.
    private static func mainDisplay() -> [Int] {
        if let mode = CGDisplayCopyDisplayMode(CGMainDisplayID()), mode.pixelWidth > 0 {
            return [mode.pixelWidth, mode.pixelHeight]
        }
        return [3840, 2160]
    }

    private static func progressPrinter(_ total: Int) -> (Int) -> Void {
        let tty = isatty(STDERR_FILENO) != 0
        let start = Date()
        return { done in
            guard tty || done == total else { return }
            let elapsed = Date().timeIntervalSince(start)
            let eta = done > 0 ? elapsed / Double(done) * Double(total - done) : 0
            let line = "Rendering frame \(done)/\(total)" + (done < total ? String(format: ", about %.0f s left", eta) : "")
            FileHandle.standardError.write(Data(((tty ? "\r\u{1B}[K" : "") + line + (done == total ? "\n" : "")).utf8))
        }
    }

    // MARK: still

    private static func renderStill(_ c: WallpaperConfig, size: (width: Int, height: Int), time: Double, events: Bool,
                                    smooth: Bool, to path: String, ext: String) throws {
        let px = c.pixelSize
        let w = (size.width + px - 1) / px, h = (size.height + px - 1) / px
        guard let frame = FrameCapture.render(config: c, width: w, height: h, time: time, eventsEnabled: events),
              let image = FrameCapture.upscaled(frame, factor: px, width: size.width, height: size.height, nearest: !smooth)
        else { throw CLIError("rendering failed") }
        let type = stillTypes[ext] ?? .gif
        guard let dest = CGImageDestinationCreateWithURL(URL(fileURLWithPath: path) as CFURL, type.identifier as CFString, 1, nil) else {
            throw CLIError("can't write \(path)")
        }
        let props: [CFString: Any] = [kCGImageDestinationLossyCompressionQuality: 0.95]
        CGImageDestinationAddImage(dest, image, props as CFDictionary)
        guard CGImageDestinationFinalize(dest) else { throw CLIError("can't write \(path)") }
    }
}

// MARK: motion

/// The frames of a video: `frames` evenly spaced output frames, the scene clock running `speed`
/// times as fast from `start`. With `blend`, the last `blend` seconds dissolve into the frames
/// just before the start (cell by cell when dithered), so the end leads back into the start.
struct MotionPlan {
    let config: WallpaperConfig
    let width: Int, height: Int
    let smooth: Bool
    let start, duration: Double
    let fps: Int
    let speed, blend: Double
    let events: Bool

    var frames: Int { max(1, Int((duration * Double(fps)).rounded())) }

    func render(into sink: FrameSink, progress: ((Int) -> Void)?) throws {
        let px = config.pixelSize
        let sw = (width + px - 1) / px, sh = (height + px - 1) / px
        guard let seq = FrameCapture.Sequence(config: config, width: sw, height: sh, eventsEnabled: events) else {
            throw CLIError("couldn't set up the scene")
        }
        let n = frames
        let k = Int((blend * Double(fps)).rounded())
        let span = Double(n) / Double(fps) * speed     // scene seconds the video covers
        for i in 0..<n {
            let t = start + Double(i) / Double(fps) * speed
            guard var frame = seq.frame(time: t, orbitTime: t) else { throw CLIError("rendering frame \(i) failed") }
            if k > 0 && i >= n - k {
                let weight = Double(i - (n - k) + 1) / Double(k + 1)
                let earlier = t - span
                guard let b = seq.frame(time: earlier, orbitTime: earlier),
                      let mixed = MobileExport.dissolve(frame, b, weight: weight, cells: !smooth) else {
                    throw CLIError("blending frame \(i) failed")
                }
                frame = mixed
            }
            guard let image = FrameCapture.upscaled(frame, factor: px, width: width, height: height, nearest: !smooth) else {
                throw CLIError("scaling frame \(i) failed")
            }
            try sink.append(image, index: i)
            progress?(i + 1)
        }
    }
}

protocol FrameSink {
    func append(_ image: CGImage, index: Int) throws
    func finish() throws
}

final class PNGSequenceSink: FrameSink {
    let folder: URL
    init(folder: String) throws {
        self.folder = URL(fileURLWithPath: folder, isDirectory: true)
        try FileManager.default.createDirectory(at: self.folder, withIntermediateDirectories: true)
    }
    func append(_ image: CGImage, index: Int) throws {
        try FrameCapture.writePNG(image, to: folder.appendingPathComponent(String(format: "frame_%05d.png", index + 1)))
    }
    func finish() throws {}
}

final class GIFSink: FrameSink {
    private let dest: CGImageDestination
    private let frameProps: CFDictionary
    private let path: String

    init(url: URL, fps: Int, frames: Int) throws {
        guard let d = CGImageDestinationCreateWithURL(url as CFURL, UTType.gif.identifier as CFString, frames, nil) else {
            throw CLIError("can't write \(url.path)")
        }
        dest = d
        path = url.path
        CGImageDestinationSetProperties(d, [kCGImagePropertyGIFDictionary: [kCGImagePropertyGIFLoopCount: 0]] as CFDictionary)
        frameProps = [kCGImagePropertyGIFDictionary: [kCGImagePropertyGIFDelayTime: 1 / Double(fps),
                                                      kCGImagePropertyGIFUnclampedDelayTime: 1 / Double(fps)]] as CFDictionary
    }
    func append(_ image: CGImage, index: Int) throws { CGImageDestinationAddImage(dest, image, frameProps) }
    func finish() throws {
        guard CGImageDestinationFinalize(dest) else { throw CLIError("can't write \(path)") }
    }
}

/// H.264 or HEVC in MP4 or QuickTime, or ProRes 4444 in QuickTime for editing.
final class MovieSink: FrameSink {
    private let writer: AVAssetWriter
    private let input: AVAssetWriterInput
    private let adaptor: AVAssetWriterInputPixelBufferAdaptor
    private let width, height, fps: Int

    init(url: URL, width w0: Int, height h0: Int, fps: Int, codec name: String?, bitrate: Double?, mov: Bool) throws {
        // 4:2:0 video needs even sizes; an odd last column or row is left out
        width = w0 & ~1
        height = h0 & ~1
        self.fps = fps
        let codec: AVVideoCodecType
        switch name?.lowercased() ?? (mov ? "hevc" : "h264") {
        case "h264", "avc": codec = .h264
        case "hevc", "h265": codec = .hevc
        case "prores", "prores4444":
            guard mov else { throw CLIError("ProRes needs a .mov file") }
            codec = .proRes4444
        default: throw CLIError("--codec takes h264, hevc or prores")
        }
        try? FileManager.default.removeItem(at: url)
        writer = try AVAssetWriter(outputURL: url, fileType: mov ? .mov : .mp4)
        var settings: [String: Any] = [
            AVVideoCodecKey: codec, AVVideoWidthKey: width, AVVideoHeightKey: height,
            AVVideoColorPropertiesKey: [AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_709_2,
                                        AVVideoTransferFunctionKey: AVVideoTransferFunction_ITU_R_709_2,
                                        AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_709_2],
        ]
        if codec != .proRes4444 {
            // dithered frames are mostly hard-edged cells, which need more bits than camera video
            let bits = bitrate ?? Double(width * height * fps) * 0.25
            settings[AVVideoCompressionPropertiesKey] = [AVVideoAverageBitRateKey: bits,
                                                         AVVideoExpectedSourceFrameRateKey: fps,
                                                         AVVideoMaxKeyFrameIntervalKey: fps * 2]
        }
        guard writer.canApply(outputSettings: settings, forMediaType: .video) else {
            throw CLIError("this Mac can't encode \(codec.rawValue) at \(width)x\(height)")
        }
        input = AVAssetWriterInput(mediaType: .video, outputSettings: settings)
        input.expectsMediaDataInRealTime = false
        adaptor = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: input, sourcePixelBufferAttributes: [
            kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA,
            kCVPixelBufferWidthKey as String: width, kCVPixelBufferHeightKey as String: height])
        guard writer.canAdd(input) else { throw CLIError("can't add a video track") }
        writer.add(input)
        guard writer.startWriting() else { throw CLIError("can't write \(url.path): \(writer.error?.localizedDescription ?? "")") }
        writer.startSession(atSourceTime: .zero)
    }

    func append(_ image: CGImage, index: Int) throws {
        while !input.isReadyForMoreMediaData {
            if writer.status == .failed { throw CLIError("encoding failed: \(writer.error?.localizedDescription ?? "")") }
            Thread.sleep(forTimeInterval: 0.002)
        }
        guard let pool = adaptor.pixelBufferPool else { throw CLIError("encoding failed: \(writer.error?.localizedDescription ?? "no buffers")") }
        var buffer: CVPixelBuffer?
        CVPixelBufferPoolCreatePixelBuffer(nil, pool, &buffer)
        guard let pb = buffer else { throw CLIError("encoding failed: no pixel buffer") }
        CVPixelBufferLockBaseAddress(pb, [])
        let info = CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
        if let ctx = CGContext(data: CVPixelBufferGetBaseAddress(pb), width: width, height: height, bitsPerComponent: 8,
                               bytesPerRow: CVPixelBufferGetBytesPerRow(pb), space: CGColorSpace(name: CGColorSpace.sRGB)!,
                               bitmapInfo: info) {
            ctx.interpolationQuality = .none
            // top-left aligned, so a dropped odd column or row comes off the right and bottom
            ctx.draw(image, in: CGRect(x: 0, y: height - image.height, width: image.width, height: image.height))
        }
        CVPixelBufferUnlockBaseAddress(pb, [])
        guard adaptor.append(pb, withPresentationTime: CMTime(value: CMTimeValue(index), timescale: CMTimeScale(fps))) else {
            throw CLIError("encoding failed: \(writer.error?.localizedDescription ?? "")")
        }
    }

    func finish() throws {
        input.markAsFinished()
        let done = DispatchSemaphore(value: 0)
        writer.finishWriting { done.signal() }
        while done.wait(timeout: .now()) == .timedOut { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01)) }
        if writer.status != .completed { throw CLIError("encoding failed: \(writer.error?.localizedDescription ?? "")") }
    }
}
