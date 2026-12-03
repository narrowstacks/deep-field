import CDeepFieldCore
import Foundation
import Metal
import simd

/// Real clouds for past moments, so a frozen date shows that day's weather and a time-lapse shows
/// the clouds moving: NASA GIBS's 10-minute infrared over North America and the Pacific for the
/// last 2.5 months, NOAA GridSat-B1 every 3 hours since 1980 elsewhere (see
/// core/src/cloud_history.rs). Between two frames the shader carries each frame's clouds along
/// the motion between them, so they drift the way they really moved.
///
/// The core's store (`CloudStore`) picks the source, fetches, caches, retries and trims; this
/// gives it URLSession for the network and turns the maps and flows it hands back into textures.
package final class HistoricalClouds {
    /// The unit vector at a latitude and longitude, degrees (Earth-fixed: x through 0° E on the
    /// equator, z through the north pole), for comparing places and satellites' views.
    package static func point(latitude: Double, longitude: Double) -> SIMD3<Double> {
        let la = latitude * .pi / 180, lo = longitude * .pi / 180
        return SIMD3(cos(la) * cos(lo), cos(la) * sin(lo), sin(la))
    }

    package static let shared = HistoricalClouds()

    /// What the shader needs for one moment: the frames either side, the motion between them, and
    /// how far between them the moment is (0 at `a`, 1 at `b`).
    struct Moment {
        let a: MTLTexture, b: MTLTexture, flow: MTLTexture, fraction: Float
    }

    /// Command-line renders wait for downloads; the app asks in the background and shows the
    /// usual clouds until the frames are in.
    package var blocking = false {
        didSet { store?.wait = blocking }
    }

    private let store = CloudStore(directory: HistoricalClouds.directory, fetch: HistoricalClouds.download)
    /// Held across a request and applying its changes: several displays' renderers share this,
    /// and the store hands each change out once, so another renderer asking in between would be
    /// told of frames this one hadn't uploaded yet.
    private let lock = NSLock()
    private var textures: [CloudStore.Frame: MTLTexture] = [:]

    private init() {}

    static var directory: URL { LiveEarthFeeds.directory.appendingPathComponent("history", isDirectory: true) }

    /// The textures for `date` seen from above `home` at `distance` Earth radii, or nil when the
    /// moment is too recent for past clouds (the live map stands in) or its frames are still
    /// coming.
    func moment(_ date: Date, home: SIMD3<Double>, distance: Double, now: Date,
                device: MTLDevice, queue: MTLCommandQueue) -> Moment? {
        guard let store else { return nil }
        lock.lock()
        defer { lock.unlock() }
        let m = store.request(date, home: home, distance: distance, now: now)
        store.applyChanges { frame, bytes in
            textures[frame] = bytes.flatMap { Self.upload(frame, $0, device, queue) }
            // a texture that couldn't be made is tried again later, as a failed download is
            if bytes != nil && textures[frame] == nil { store.forget(frame) }
        }
        guard let m, let a = textures[m.a], let b = textures[m.b], let flow = textures[m.flow] else { return nil }
        return Moment(a: a, b: b, flow: flow, fraction: m.fraction)
    }

    /// Fetches every frame and flow a span needs, so parallel renders find them all cached
    /// (`--prefetch-history`); false when its start is too recent for past clouds.
    package func prefetch(from start: Date, seconds: Double, home: SIMD3<Double>, distance: Double) -> Bool {
        guard let done = store?.prefetch(from: start, seconds: seconds, home: home, distance: distance) else { return false }
        print("\(done.source): \(done.ready) of \(done.pairs) frame pairs ready in \(Self.directory.path)")
        return true
    }

    /// A map as a mipmapped gray texture, or a flow as a two-channel float one.
    private static func upload(_ frame: CloudStore.Frame, _ bytes: UnsafeRawBufferPointer,
                               _ device: MTLDevice, _ queue: MTLCommandQueue) -> MTLTexture? {
        if frame.isMap {
            return EarthMaps.upload(bytes, width: CloudStore.mapWidth, height: CloudStore.mapHeight, color: false, device, queue)
        }
        let w = CloudStore.flowWidth, h = CloudStore.flowHeight
        guard let base = bytes.baseAddress, bytes.count == w * h * 8 else { return nil }
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .rg32Float, width: w, height: h, mipmapped: false)
        d.usage = .shaderRead
        guard let tex = device.makeTexture(descriptor: d) else { return nil }
        tex.replace(region: MTLRegionMake2D(0, 0, w, h), mipmapLevel: 0, withBytes: base, bytesPerRow: w * 8)
        return tex
    }

    /// The store's GET, through URLSession as Live Earth's feeds fetch: the app's User-Agent and
    /// no local cache, stopped once past `maxBytes`. It blocks its thread (a store worker, or a
    /// command-line render's) until the answer; the session answers on its own queue, so blocking
    /// the main thread can't deadlock it.
    private static func download(_ url: String, maxBytes: Int, timeout: TimeInterval) -> CloudStore.Answer {
        guard let u = URL(string: url) else { return .failed("not a URL: \(url)") }
        var request = URLRequest(url: u, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: timeout)
        request.setValue("DeepField", forHTTPHeaderField: "User-Agent")
        var answer = CloudStore.Answer.failed("no answer")
        let done = DispatchSemaphore(value: 0)
        BoundedDownload.fetch(request, maxBytes: maxBytes) { data, response, error in
            if let data {
                answer = .body(data)
            } else if error is BoundedDownload.TooLarge {
                answer = .tooLarge
            } else {
                answer = .failed(error?.localizedDescription ?? response.map { "HTTP \($0.statusCode)" } ?? "no answer")
            }
            done.signal()
        }
        done.wait()
        return answer
    }
}
