import CDeepFieldCore
import Foundation
import ImageIO
import Metal
import simd
import UniformTypeIdentifiers

/// Real clouds for past moments, so a frozen date shows that day's weather and a time-lapse shows
/// the clouds moving. Two free sources:
///
/// - NASA GIBS geostationary infrared (GOES-West, GOES-East, Himawari), every 10 minutes, kept
///   for about the last 2.5 months. Used when the visible part of Earth is North America and the
///   Pacific, which those three satellites cover.
/// - NOAA GridSat-B1, the global geostationary infrared record, every 3 hours since 1980 (up to a
///   month or two ago), through NCEI's OPeNDAP server.
///
/// Each frame becomes a cloud cover map (0 clear to 1 thick cloud), cached in Application Support.
/// Between two frames the clouds don't fade from one to the next: the motion between them is
/// worked out once (block matching) and the shader carries each frame's clouds along it
/// toward the other, so they drift the way they really moved.
final class HistoricalClouds {
    /// The unit vector at a latitude and longitude, degrees (Earth-fixed: x through 0° E on the
    /// equator, z through the north pole), for comparing places and satellites' views.
    static func point(latitude: Double, longitude: Double) -> SIMD3<Double> {
        let la = latitude * .pi / 180, lo = longitude * .pi / 180
        return SIMD3(cos(la) * cos(lo), cos(la) * sin(lo), sin(la))
    }

    static let shared = HistoricalClouds()

    enum Source: String {
        case gibs, gridsat
        var step: TimeInterval { self == .gibs ? 600 : 10800 }
    }

    /// What the shader needs for one moment: the frames either side, the motion between them, and
    /// how far between them the moment is (0 at `a`, 1 at `b`).
    struct Moment {
        let a: MTLTexture, b: MTLTexture, flow: MTLTexture, fraction: Float
    }

    /// The sizes the core's maps and flows have (cloud_history.rs), so only one side states them.
    static let (mapWidth, mapHeight) = coreSize(df_clouds_map_size)
    static let (flowWidth, flowHeight) = coreSize(df_clouds_flow_size)

    private static func coreSize(_ get: (UnsafeMutablePointer<Int>?, UnsafeMutablePointer<Int>?) -> Void) -> (Int, Int) {
        var w = 0, h = 0
        get(&w, &h)
        return (w, h)
    }

    /// Command-line renders wait for downloads; the app asks in the background and shows the
    /// usual clouds until the frames are in.
    var blocking = false

    private let lock = NSLock()
    private var textures: [String: MTLTexture] = [:]
    private var order: [String] = []
    private var pending: Set<String> = []
    private var failed: [String: Date] = [:]
    private var colormap: OpaquePointer?   // DFColormap, kept for the life of the app

    private init() {}

    static var directory: URL { LiveEarthFeeds.directory.appendingPathComponent("history", isDirectory: true) }

    // MARK: choosing a source

    /// The source for a moment seen from above `home` at `distance` Earth radii, or nil when the
    /// moment is too recent for either (then the live map stands in). GIBS covers North America
    /// and the Pacific for the last 2.5 months; GridSat everywhere, up to a month or two ago.
    static func source(for date: Date, home: SIMD3<Double>, distance: Double, now: Date = Date()) -> Source? {
        switch df_clouds_source(date.timeIntervalSince1970, home.x, home.y, home.z, distance, now.timeIntervalSince1970) {
        case 0: .gibs
        case 1: .gridsat
        default: nil
        }
    }

    // MARK: the moment's textures

    func moment(_ date: Date, source: Source, device: MTLDevice, queue: MTLCommandQueue) -> Moment? {
        let t0 = (date.timeIntervalSince1970 / source.step).rounded(.down) * source.step
        let t1 = t0 + source.step
        let fraction = Float((date.timeIntervalSince1970 - t0) / source.step)
        guard let a = texture(.map, source, t0, device, queue),
              let b = texture(.map, source, t1, device, queue),
              let flow = texture(.flow, source, t0, device, queue) else { return nil }
        return Moment(a: a, b: b, flow: flow, fraction: fraction)
    }

    private enum Kind: String { case map, flow }

    private func fileURL(_ kind: Kind, _ source: Source, _ t: Double) -> URL {
        let name = Self.string(df_clouds_file_name(source == .gibs ? 0 : 1, t, kind == .map))!
        return Self.directory.appendingPathComponent(name)
    }

    private func texture(_ kind: Kind, _ source: Source, _ t: Double, _ device: MTLDevice, _ queue: MTLCommandQueue) -> MTLTexture? {
        let key = "\(source.rawValue)-\(kind.rawValue)-\(Int(t))"
        lock.lock()
        if let tex = textures[key] { lock.unlock(); return tex }
        if let when = failed[key], Date().timeIntervalSince(when) < 600 { lock.unlock(); return nil }
        lock.unlock()
        if let tex = loadCached(kind, source, t, device, queue) { return remember(key, tex) }
        if blocking {
            produce(kind, source, t)
            if let tex = loadCached(kind, source, t, device, queue) { return remember(key, tex) }
            lock.lock(); failed[key] = Date(); lock.unlock()
            return nil
        }
        lock.lock()
        let start = !pending.contains(key)
        if start { pending.insert(key) }
        lock.unlock()
        if start {
            DispatchQueue.global(qos: .utility).async {
                self.produce(kind, source, t)
                self.lock.lock()
                self.pending.remove(key)
                if !FileManager.default.fileExists(atPath: self.fileURL(kind, source, t).path) { self.failed[key] = Date() }
                self.lock.unlock()
            }
        }
        return nil
    }

    private func remember(_ key: String, _ tex: MTLTexture) -> MTLTexture {
        lock.lock()
        defer { lock.unlock() }
        textures[key] = tex
        order.removeAll { $0 == key }
        order.append(key)
        // a time-lapse walks through frames; keep the last few
        while order.count > 12 { textures[order.removeFirst()] = nil }
        return tex
    }

    private func loadCached(_ kind: Kind, _ source: Source, _ t: Double, _ device: MTLDevice, _ queue: MTLCommandQueue) -> MTLTexture? {
        let url = fileURL(kind, source, t)
        guard FileManager.default.fileExists(atPath: url.path) else { return nil }
        if kind == .map { return EarthMaps.load(url, device, queue) }
        guard let data = try? Data(contentsOf: url), data.count == Self.flowWidth * Self.flowHeight * 8 else { return nil }
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .rg32Float, width: Self.flowWidth,
                                                         height: Self.flowHeight, mipmapped: false)
        d.usage = .shaderRead
        guard let tex = device.makeTexture(descriptor: d) else { return nil }
        data.withUnsafeBytes { buf in
            tex.replace(region: MTLRegionMake2D(0, 0, Self.flowWidth, Self.flowHeight), mipmapLevel: 0,
                        withBytes: buf.baseAddress!, bytesPerRow: Self.flowWidth * 8)
        }
        return tex
    }

    /// Makes the file for a frame's map, or the flow from frame t to the next one.
    private func produce(_ kind: Kind, _ source: Source, _ t: Double) {
        let url = fileURL(kind, source, t)
        if FileManager.default.fileExists(atPath: url.path) { return }
        try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        switch kind {
        case .map:
            guard let gray = source == .gibs ? gibsMap(t) : gridsatMap(t) else { return }
            writeGray(gray, Self.mapWidth, Self.mapHeight, to: url)
        case .flow:
            produce(.map, source, t)
            produce(.map, source, t + source.step)
            guard let a = readGray(fileURL(.map, source, t)), let b = readGray(fileURL(.map, source, t + source.step)),
                  let flow = Self.take(a.withUnsafeBufferPointer { pa in
                      b.withUnsafeBufferPointer { pb in df_clouds_flow(pa.baseAddress, pa.count, pb.baseAddress, pb.count) }
                  }) else { return }
            try? Data(flow).write(to: url, options: .atomic)
        }
    }

    /// Fetches every frame and flow a span needs, a few at a time, so parallel renders find them
    /// all cached (`--prefetch-history`).
    func prefetch(from start: Date, seconds: Double, source: Source) {
        let first = (start.timeIntervalSince1970 / source.step).rounded(.down) * source.step
        let last = start.timeIntervalSince1970 + seconds
        var times: [Double] = []
        var t = first
        while t <= last { times.append(t); t += source.step }
        let group = DispatchGroup()
        let gate = DispatchSemaphore(value: 4)
        for t in times + [t] {
            group.enter(); gate.wait()
            DispatchQueue.global().async { self.produce(.map, source, t); gate.signal(); group.leave() }
        }
        group.wait()
        for t in times {
            group.enter(); gate.wait()
            DispatchQueue.global().async { self.produce(.flow, source, t); gate.signal(); group.leave() }
        }
        group.wait()
        let ok = times.filter { FileManager.default.fileExists(atPath: fileURL(.flow, source, $0).path) }.count
        print("\(source.rawValue): \(ok) of \(times.count) frame pairs ready in \(Self.directory.path)")
    }

    // MARK: the frames (made by the core: deepfield_core::cloud_history)

    private func gridsatMap(_ t: Double) -> [UInt8]? {
        guard let url = Self.string(df_clouds_gridsat_url(t)).flatMap(URL.init(string:)),
              let data = Self.download(url, limit: df_clouds_download_limit(0)) else { return nil }
        return Self.take(data.withUnsafeBytes { df_clouds_gridsat_map($0.bindMemory(to: UInt8.self).baseAddress, data.count, t) })
    }

    private func gibsMap(_ t: Double) -> [UInt8]? {
        guard let cmap = loadColormap(), let json = Self.string(df_clouds_gibs_urls(t)),
              let list = (try? JSONSerialization.jsonObject(with: Data(json.utf8))) as? [[Any]] else { return nil }
        // the satellites' frames that download, as RGBA
        var lons: [Double] = [], frames: [[UInt8]] = []
        for item in list {
            guard item.count == 2, let u = item[0] as? String, let url = URL(string: u), let lon = item[1] as? Double,
                  let data = Self.download(url, limit: df_clouds_download_limit(1)), let rgba = Self.decodeRGBA(data, Self.mapWidth, Self.mapHeight) else { continue }
            lons.append(lon)
            frames.append(rgba)
        }
        guard !frames.isEmpty else { return nil }
        // pointers to each frame for the one call, kept alive by nesting
        func withPointers<R>(_ i: Int, _ ptrs: [UnsafePointer<UInt8>?], _ body: ([UnsafePointer<UInt8>?]) -> R) -> R {
            if i == frames.count { return body(ptrs) }
            return frames[i].withUnsafeBufferPointer { withPointers(i + 1, ptrs + [$0.baseAddress], body) }
        }
        return Self.take(withPointers(0, []) { ptrs in df_clouds_gibs_map(cmap, t, frames.count, lons, ptrs, Self.mapWidth * Self.mapHeight * 4) })
    }

    /// GIBS paints its infrared frames with a color scale; its colormap gives the temperature
    /// (degrees C) behind each color, so the frames turn back into temperatures exactly.
    private func loadColormap() -> OpaquePointer? {
        lock.lock()
        if let c = colormap { lock.unlock(); return c }
        lock.unlock()
        let file = Self.directory.appendingPathComponent("band13-colormap.xml")
        var data = try? Data(contentsOf: file)
        if data == nil, let fetched = Self.download(URL(string: String(cString: df_clouds_colormap_url()))!, limit: df_clouds_download_limit(2)) {
            try? FileManager.default.createDirectory(at: Self.directory, withIntermediateDirectories: true)
            try? fetched.write(to: file, options: .atomic)
            data = fetched
        }
        guard let data, let xml = String(data: data, encoding: .utf8),
              let map = xml.withCString({ df_clouds_colormap_new($0) }) else { return nil }
        lock.lock()
        defer { lock.unlock() }
        if let c = colormap { df_clouds_colormap_free(map); return c }
        colormap = map
        return map
    }

    /// A string the core returned, copied out and freed.
    private static func string(_ s: UnsafeMutablePointer<CChar>?) -> String? {
        guard let s else { return nil }
        defer { df_string_free(s) }
        return String(cString: s)
    }

    /// Bytes the core returned, copied out and freed; nil for none.
    private static func take(_ b: DFBuffer) -> [UInt8]? {
        defer { df_buffer_free(b) }
        guard let data = b.data, b.size > 0 else { return nil }
        return Array(UnsafeBufferPointer(start: data, count: b.size))
    }

    // MARK: files and images

    private static func download(_ url: URL, limit: Int) -> Data? {
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 90)
        request.setValue("DeepField", forHTTPHeaderField: "User-Agent")
        var result: Data?
        var tooLarge = false
        let done = DispatchSemaphore(value: 0)
        for attempt in 0..<3 {
            BoundedDownload.fetch(request, maxBytes: limit) { data, _, error in
                result = data
                tooLarge = error is BoundedDownload.TooLarge
                done.signal()
            }
            done.wait()
            // an oversized answer would be the same next time, and each try could read up to the limit
            if result != nil || tooLarge {
                if tooLarge { NSLog("DeepField: a cloud history download was over \(limit) bytes, not retrying") }
                break
            }
            Thread.sleep(forTimeInterval: Double(attempt + 1))
        }
        return result
    }

    private static func decodeRGBA(_ data: Data, _ W: Int, _ H: Int) -> [UInt8]? {
        guard let src = CGImageSourceCreateWithData(data as CFData, nil), EarthMaps.sizeAllowed(src),
              let image = CGImageSourceCreateImageAtIndex(src, 0, nil) else { return nil }
        var px = [UInt8](repeating: 0, count: W * H * 4)
        // exact colors matter (they're looked up in the colormap), so no color management
        let ok = px.withUnsafeMutableBytes { buf -> Bool in
            guard let ctx = CGContext(data: buf.baseAddress, width: W, height: H, bitsPerComponent: 8, bytesPerRow: W * 4,
                                      space: CGColorSpace(name: CGColorSpace.sRGB)!,
                                      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return false }
            ctx.interpolationQuality = .none
            ctx.draw(image, in: CGRect(x: 0, y: 0, width: W, height: H))
            return true
        }
        return ok ? px : nil
    }

    private static func grayImage(_ px: [UInt8], _ W: Int, _ H: Int) -> CGImage? {
        guard let provider = CGDataProvider(data: Data(px) as CFData) else { return nil }
        return CGImage(width: W, height: H, bitsPerComponent: 8, bitsPerPixel: 8, bytesPerRow: W,
                       space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGBitmapInfo(rawValue: 0),
                       provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
    }

    private func writeGray(_ px: [UInt8], _ W: Int, _ H: Int, to url: URL) {
        guard let image = Self.grayImage(px, W, H) else { return }
        let tmp = url.appendingPathExtension("tmp")
        guard let dest = CGImageDestinationCreateWithURL(tmp as CFURL, UTType.png.identifier as CFString, 1, nil) else { return }
        CGImageDestinationAddImage(dest, image, nil)
        guard CGImageDestinationFinalize(dest) else { return }
        try? FileManager.default.removeItem(at: url)
        try? FileManager.default.moveItem(at: tmp, to: url)
    }

    private func readGray(_ url: URL) -> [UInt8]? {
        guard let src = CGImageSourceCreateWithURL(url as CFURL, nil),
              let image = CGImageSourceCreateImageAtIndex(src, 0, nil),
              image.width == Self.mapWidth, image.height == Self.mapHeight else { return nil }
        var px = [UInt8](repeating: 0, count: Self.mapWidth * Self.mapHeight)
        let ok = px.withUnsafeMutableBytes { buf -> Bool in
            guard let ctx = CGContext(data: buf.baseAddress, width: Self.mapWidth, height: Self.mapHeight, bitsPerComponent: 8,
                                      bytesPerRow: Self.mapWidth, space: CGColorSpaceCreateDeviceGray(),
                                      bitmapInfo: CGImageAlphaInfo.none.rawValue) else { return false }
            ctx.draw(image, in: CGRect(x: 0, y: 0, width: Self.mapWidth, height: Self.mapHeight))
            return true
        }
        return ok ? px : nil
    }
}
