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
/// Each frame becomes a cloud cover map (0 clear to 1 thick cloud), cached in Application Support:
/// saved whole or not at all, checked when read (a damaged file is removed and made again), and
/// the folder kept under the core's size cap (cloud_history::CACHE_MAX_BYTES). A GIBS map made
/// while some satellites didn't answer shows at once and is fetched again later
/// (cloud_history::Partial).
/// Between two frames the clouds don't fade from one to the next: the motion between them is
/// worked out once (block matching) and the shader carries each frame's clouds along it
/// toward the other, so they drift the way they really moved.
package final class HistoricalClouds {
    /// The unit vector at a latitude and longitude, degrees (Earth-fixed: x through 0° E on the
    /// equator, z through the north pole), for comparing places and satellites' views.
    package static func point(latitude: Double, longitude: Double) -> SIMD3<Double> {
        let la = latitude * .pi / 180, lo = longitude * .pi / 180
        return SIMD3(cos(la) * cos(lo), cos(la) * sin(lo), sin(la))
    }

    package static let shared = HistoricalClouds()

    package enum Source: String {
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
    package var blocking = false

    private let lock = NSLock()
    private var textures: [String: MTLTexture] = [:]
    private var order: [String] = []
    private var pending: Set<String> = []
    private var failed: [String: Date] = [:]
    /// Loaded GIBS maps made from only some satellites, and when to fetch each again.
    private var partial: [String: Date] = [:]
    /// Set while prefetching, which trims once at the end instead of after every file (a span
    /// near the cap would otherwise remove its own first maps before their flows were made).
    private var deferTrim = false
    /// The earliest each partial map may be fetched again, set by every retry.
    private var nextRetry: [String: Date] = [:]
    /// Counts partial maps replaced, so a flow worked out from the old map isn't saved after the
    /// retry removed it.
    private var mapGeneration = 0
    private var colormap: OpaquePointer?   // DFColormap, kept for the life of the app

    private init() {}

    static var directory: URL { LiveEarthFeeds.directory.appendingPathComponent("history", isDirectory: true) }

    // MARK: choosing a source

    /// The source for a moment seen from above `home` at `distance` Earth radii, or nil when the
    /// moment is too recent for either (then the live map stands in). GIBS covers North America
    /// and the Pacific for the last 2.5 months; GridSat everywhere, up to a month or two ago.
    package static func source(for date: Date, home: SIMD3<Double>, distance: Double, now: Date = Date()) -> Source? {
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
        let key = Self.key(kind, source, t)
        lock.lock()
        let due = partial[key].map { $0 <= Date() } ?? false
        if due { partial[key] = nil }
        lock.unlock()
        if due {
            if blocking {
                retryPartial(t)
            } else {
                lock.lock()
                let start = pending.insert("\(key)-retry").inserted
                lock.unlock()
                if start {
                    DispatchQueue.global(qos: .utility).async {
                        self.retryPartial(t)
                        self.lock.lock(); self.pending.remove("\(key)-retry"); self.lock.unlock()
                    }
                }
            }
        }
        lock.lock()
        if let tex = textures[key] { lock.unlock(); return tex }
        if let when = failed[key], Date().timeIntervalSince(when) < 600 { lock.unlock(); return nil }
        lock.unlock()
        switch loadCached(kind, source, t, device, queue) {
        case .ready(let tex):
            if kind == .map && source == .gibs && trackPartial(key, t) && blocking {
                // a command-line render waits for the retry rather than drawing the old map
                lock.lock(); partial[key] = nil; lock.unlock()
                retryPartial(t)
                // loaded once more, not tracked again: a note that couldn't be saved would otherwise
                // ask for the retry forever
                if case .ready(let fresh) = loadCached(kind, source, t, device, queue) { return remember(key, fresh) }
                lock.lock(); failed[key] = Date(); lock.unlock()
                return nil
            }
            return remember(key, tex)
        // without this, a file that is there but won't load would start a fetch every frame
        case .unusable: lock.lock(); failed[key] = Date(); lock.unlock(); return nil
        case .missing: break
        }
        if blocking {
            if produce(kind, source, t), case .ready(let tex) = loadCached(kind, source, t, device, queue) {
                return remember(key, tex)
            }
            lock.lock(); failed[key] = Date(); lock.unlock()
            return nil
        }
        lock.lock()
        let start = !pending.contains(key)
        if start { pending.insert(key) }
        lock.unlock()
        if start {
            DispatchQueue.global(qos: .utility).async {
                let made = self.produce(kind, source, t)
                self.lock.lock()
                self.pending.remove(key)
                if !made { self.failed[key] = Date() }
                self.lock.unlock()
            }
        }
        return nil
    }

    private static func key(_ kind: Kind, _ source: Source, _ t: Double) -> String {
        "\(source.rawValue)-\(kind.rawValue)-\(Int(t))"
    }

    // MARK: maps made from only some satellites

    private func noteURL(_ t: Double) -> URL? {
        Self.string(df_clouds_partial_file_name(t)).map { Self.directory.appendingPathComponent($0) }
    }

    /// A GIBS map's partial note: the satellites missing (bit i for the i-th of the frames), the
    /// tries and the note's age in seconds, or nil for a complete map. A note that doesn't read is
    /// removed (the map then counts as complete).
    private func readNote(_ t: Double) -> (missing: UInt32, tries: UInt32, age: Double)? {
        guard let url = noteURL(t), let text = try? String(contentsOf: url, encoding: .utf8) else { return nil }
        var missing: UInt32 = 0, tries: UInt32 = 0
        guard text.withCString({ df_clouds_partial_read($0, &missing, &tries) }) else {
            try? FileManager.default.removeItem(at: url)
            return nil
        }
        let written = (try? url.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate ?? Date()
        return (missing, tries, Date().timeIntervalSince(written))
    }

    /// Saves a GIBS map's note, or removes it when nothing is missing.
    private func writeNote(_ t: Double, missing: UInt32, tries: UInt32) {
        guard let url = noteURL(t) else { return }
        guard missing != 0, let text = Self.string(df_clouds_partial_note(missing, tries)) else {
            try? FileManager.default.removeItem(at: url)
            return
        }
        try? Data(text.utf8).write(to: url, options: .atomic)
    }

    /// Notes when to fetch a just-loaded GIBS map again, if it was made from only some satellites;
    /// whether that's now. Never sooner than an hour after this process last retried it, so a note
    /// that can't be saved (a full disk, a locked file) can't make the retries run back to back.
    private func trackPartial(_ key: String, _ t: Double) -> Bool {
        guard let note = readNote(t) else { return false }
        let wait = df_clouds_partial_retry_in(note.missing, note.tries, note.age)
        guard wait >= 0 else { return false }
        lock.lock()
        var due = Date().addingTimeInterval(wait)
        if let next = nextRetry[key], next > due { due = next }
        partial[key] = due
        lock.unlock()
        return due <= Date()
    }

    /// Fetches a GIBS map made from only some satellites again: replaces it (and removes the flows
    /// made from it, to be made again) when more satellites answer, updates its note, and drops the
    /// loaded textures so they load again.
    private func retryPartial(_ t: Double) {
        let mapKey = Self.key(.map, .gibs, t)
        var stale = [mapKey]
        lock.lock(); nextRetry[mapKey] = Date().addingTimeInterval(3600); lock.unlock()
        // read again now: another process (a command-line render) may have just retried it, which
        // would show as a fresh note
        if let old = readNote(t), df_clouds_partial_retry_in(old.missing, old.tries, old.age) == 0 {
            let fresh = gibsMap(t)
            var nextMissing: UInt32 = 0, nextTries: UInt32 = 0
            var replace = df_clouds_partial_retried(old.missing, old.tries, fresh?.missing ?? 0, fresh == nil,
                                                    &nextMissing, &nextTries)
            if replace, let fresh {
                replace = writeGray(fresh.gray, Self.mapWidth, Self.mapHeight, to: fileURL(.map, .gibs, t))
                if !replace { (nextMissing, nextTries) = (old.missing, old.tries + 1) }
            }
            if replace {
                // under the lock with the generation, so a flow worker either saved before this and
                // its flow goes, or sees the new generation and works the flow out again
                lock.lock()
                mapGeneration += 1
                for flow in [t, t - Source.gibs.step] {
                    try? FileManager.default.removeItem(at: fileURL(.flow, .gibs, flow))
                    stale.append(Self.key(.flow, .gibs, flow))
                }
                lock.unlock()
            }
            writeNote(t, missing: nextMissing, tries: nextTries)
        }
        lock.lock()
        for k in stale {
            textures[k] = nil
            order.removeAll { $0 == k }
            partial[k] = nil
        }
        lock.unlock()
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

    /// What reading a cached file found: its texture; nothing (no file, or a damaged one that was
    /// just removed), so make it; or a good file that won't load now, so try again later.
    private enum Cached { case ready(MTLTexture), missing, unusable }

    /// A cached file as found on disk.
    private enum File { case whole(Data), missing, unreadable }

    /// A cached file's bytes when they're whole (the core checks a map's size and ending, a
    /// flow's length); a damaged file is removed so it's made again instead of failing forever.
    private static func check(_ url: URL, _ kind: Kind) -> File {
        guard FileManager.default.fileExists(atPath: url.path) else { return .missing }
        guard let data = try? Data(contentsOf: url) else { return .unreadable }
        let ok = data.withUnsafeBytes { df_clouds_cache_file_ok($0.bindMemory(to: UInt8.self).baseAddress, data.count, kind == .map) }
        if ok { return .whole(data) }
        Log.warning("cloud history file \(url.lastPathComponent) is damaged, fetching it again")
        try? FileManager.default.removeItem(at: url)
        return .missing
    }

    private func loadCached(_ kind: Kind, _ source: Source, _ t: Double, _ device: MTLDevice, _ queue: MTLCommandQueue) -> Cached {
        let url = fileURL(kind, source, t)
        let data: Data
        switch Self.check(url, kind) {
        case .whole(let d): data = d
        case .missing: return .missing
        case .unreadable: return .unusable
        }
        // marked as used, so trimming the folder keeps it over frames not shown for longer
        try? FileManager.default.setAttributes([.modificationDate: Date()], ofItemAtPath: url.path)
        if kind == .map { return EarthMaps.load(url, device, queue).map { .ready($0) } ?? .unusable }
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .rg32Float, width: Self.flowWidth,
                                                         height: Self.flowHeight, mipmapped: false)
        d.usage = .shaderRead
        guard let tex = device.makeTexture(descriptor: d) else { return .unusable }
        data.withUnsafeBytes { buf in
            tex.replace(region: MTLRegionMake2D(0, 0, Self.flowWidth, Self.flowHeight), mipmapLevel: 0,
                        withBytes: buf.baseAddress!, bytesPerRow: Self.flowWidth * 8)
        }
        return .ready(tex)
    }

    /// Makes the file for a frame's map, or the flow from frame t to the next one; whether a whole
    /// one is there now (one already there is checked, and remade if damaged).
    @discardableResult
    private func produce(_ kind: Kind, _ source: Source, _ t: Double) -> Bool {
        let url = fileURL(kind, source, t)
        if case .whole = Self.check(url, kind) { return true }
        try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        let made: Bool
        switch kind {
        case .map where source == .gibs:
            guard let fresh = gibsMap(t) else { return false }
            made = writeGray(fresh.gray, Self.mapWidth, Self.mapHeight, to: url)
            if made { writeNote(t, missing: fresh.missing, tries: 1) }
        case .map:
            guard let gray = gridsatMap(t) else { return false }
            made = writeGray(gray, Self.mapWidth, Self.mapHeight, to: url)
        case .flow:
            guard produce(.map, source, t), produce(.map, source, t + source.step) else { return false }
            // worked out again if a retry replaced one of the maps meanwhile (a few times at most)
            var written = false
            for _ in 0..<3 {
                lock.lock(); let generation = mapGeneration; lock.unlock()
                guard let a = readGray(fileURL(.map, source, t)), let b = readGray(fileURL(.map, source, t + source.step)),
                      let flow = Self.take(a.withUnsafeBufferPointer { pa in
                          b.withUnsafeBufferPointer { pb in df_clouds_flow(pa.baseAddress, pa.count, pb.baseAddress, pb.count) }
                      }) else { return false }
                lock.lock()
                let current = mapGeneration == generation
                if current { written = (try? Data(flow).write(to: url, options: .atomic)) != nil }
                lock.unlock()
                if current { break }
            }
            made = written
        }
        lock.lock(); let trim = made && !deferTrim; lock.unlock()
        if trim { Self.trim(keep: nil) }
        return made
    }

    /// Keeps the folder under the core's cap, keeping the frames in `keep` (Unix seconds).
    private static func trim(keep: (Double, Double)?) {
        _ = directory.path.withCString { df_clouds_trim_cache($0, keep?.0 ?? .nan, keep?.1 ?? .nan) }
    }

    /// Fetches every frame and flow a span needs, a few at a time, so parallel renders find them
    /// all cached (`--prefetch-history`).
    package func prefetch(from start: Date, seconds: Double, source: Source) {
        let first = (start.timeIntervalSince1970 / source.step).rounded(.down) * source.step
        let last = start.timeIntervalSince1970 + seconds
        var times: [Double] = []
        var t = first
        while t <= last { times.append(t); t += source.step }
        lock.lock(); deferTrim = true; lock.unlock()
        defer { lock.lock(); deferTrim = false; lock.unlock() }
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
        // the span itself stays, even when it is more than the cap holds
        Self.trim(keep: (first, t))
        let ok = times.filter { FileManager.default.fileExists(atPath: fileURL(.flow, source, $0).path) }.count
        print("\(source.rawValue): \(ok) of \(times.count) frame pairs ready in \(Self.directory.path)")
    }

    // MARK: the frames (made by the core: deepfield_core::cloud_history)

    private func gridsatMap(_ t: Double) -> [UInt8]? {
        guard let url = Self.string(df_clouds_gridsat_url(t)).flatMap(URL.init(string:)),
              let data = Self.download(url, limit: df_clouds_download_limit(0)) else { return nil }
        return Self.take(data.withUnsafeBytes { df_clouds_gridsat_map($0.bindMemory(to: UInt8.self).baseAddress, data.count, t) })
    }

    /// The GIBS frames at `t` that download, as one map, and the satellites that didn't (bit i for
    /// the i-th); nil when none did.
    private func gibsMap(_ t: Double) -> (gray: [UInt8], missing: UInt32)? {
        guard let cmap = loadColormap(), let json = Self.string(df_clouds_gibs_urls(t)),
              let list = (try? JSONSerialization.jsonObject(with: Data(json.utf8))) as? [[Any]] else { return nil }
        // the satellites' frames that download, as RGBA
        var lons: [Double] = [], frames: [[UInt8]] = [], missing: UInt32 = 0
        for (i, item) in list.enumerated() {
            guard item.count == 2, let u = item[0] as? String, let url = URL(string: u), let lon = item[1] as? Double,
                  let data = Self.download(url, limit: df_clouds_download_limit(1)), let rgba = Self.decodeRGBA(data, Self.mapWidth, Self.mapHeight)
            else { missing |= 1 << UInt32(i); continue }
            lons.append(lon)
            frames.append(rgba)
        }
        guard !frames.isEmpty else { return nil }
        // pointers to each frame for the one call, kept alive by nesting
        func withPointers<R>(_ i: Int, _ ptrs: [UnsafePointer<UInt8>?], _ body: ([UnsafePointer<UInt8>?]) -> R) -> R {
            if i == frames.count { return body(ptrs) }
            return frames[i].withUnsafeBufferPointer { withPointers(i + 1, ptrs + [$0.baseAddress], body) }
        }
        guard let gray = Self.take(withPointers(0, []) { ptrs in df_clouds_gibs_map(cmap, t, frames.count, lons, ptrs, Self.mapWidth * Self.mapHeight * 4) })
        else { return nil }
        return (gray, missing)
    }

    /// GIBS paints its infrared frames with a color scale; its colormap gives the temperature
    /// (degrees C) behind each color, so the frames turn back into temperatures exactly.
    private func loadColormap() -> OpaquePointer? {
        lock.lock()
        if let c = colormap { lock.unlock(); return c }
        lock.unlock()
        func read(_ data: Data) -> OpaquePointer? {
            String(data: data, encoding: .utf8)?.withCString { df_clouds_colormap_new($0) }
        }
        // checked before it's saved, and a saved one that doesn't read is removed, so one bad
        // answer can't turn past clouds off until the file is deleted by hand
        let file = Self.directory.appendingPathComponent("band13-colormap.xml")
        var map = (try? Data(contentsOf: file)).flatMap(read)
        if map == nil {
            try? FileManager.default.removeItem(at: file)
            guard let fetched = Self.download(URL(string: String(cString: df_clouds_colormap_url()))!, limit: df_clouds_download_limit(2)),
                  let fresh = read(fetched) else { return nil }
            try? FileManager.default.createDirectory(at: Self.directory, withIntermediateDirectories: true)
            try? fetched.write(to: file, options: .atomic)
            map = fresh
        }
        guard let map else { return nil }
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
                if tooLarge { Log.warning("a cloud history download was over \(limit) bytes, not retrying") }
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

    /// Encoded in memory and saved with `.atomic` (a temporary file of its own, then a rename), so
    /// a reader never sees half a map and two writers of the same map don't share a temporary file.
    private func writeGray(_ px: [UInt8], _ W: Int, _ H: Int, to url: URL) -> Bool {
        guard let image = Self.grayImage(px, W, H) else { return false }
        let png = NSMutableData()
        guard let dest = CGImageDestinationCreateWithData(png, UTType.png.identifier as CFString, 1, nil) else { return false }
        CGImageDestinationAddImage(dest, image, nil)
        guard CGImageDestinationFinalize(dest) else { return false }
        return (try? (png as Data).write(to: url, options: .atomic)) != nil
    }

    private func readGray(_ url: URL) -> [UInt8]? {
        guard case .whole = Self.check(url, .map),
              let src = CGImageSourceCreateWithURL(url as CFURL, nil),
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
