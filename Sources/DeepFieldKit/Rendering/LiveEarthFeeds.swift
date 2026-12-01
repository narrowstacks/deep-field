import CDeepFieldCore
import Foundation
import ImageIO
import Metal
import UniformTypeIdentifiers

/// Live Earth's two live layers: the latest global cloud map and NOAA's aurora forecast. Each is
/// fetched while the scene is showing and its layer is on, saved to Application Support, and
/// read back from there on later launches, so the scene keeps its last clouds and aurora with no
/// connection. Before the first fetch ever succeeds, a copy bundled in Resources/Earth stands in.
///
/// Sources (both free, no key):
/// - clouds: https://clouds.matteason.co.uk, a global infrared cloud composite from geostationary
///   weather satellites, refreshed every 3 hours (centered on 0 degrees, like our maps)
/// - aurora: NOAA SWPC's OVATION model, the chance of aurora overhead on a 1 degree grid for the
///   next half hour or so, refreshed every few minutes
package final class LiveEarthFeeds {
    package static let shared = LiveEarthFeeds()

    package enum Feed: Int32, CaseIterable {
        case clouds, aurora

        /// The feed's source and files, from the core (deepfield_core::live_earth_feeds) so both
        /// apps fetch and cache the same.
        private struct Info: Decodable {
            let url: String, file_name: String, fallback_name: String, refresh_seconds: Double, max_bytes: Int
        }

        private static let info: [Feed: Info] = Dictionary(uniqueKeysWithValues: allCases.map { feed in
            let p = df_live_earth_feed(feed.rawValue)!
            defer { df_string_free(p) }
            return (feed, try! JSONDecoder().decode(Info.self, from: Data(bytes: p, count: strlen(p))))
        })

        var url: URL { URL(string: Self.info[self]!.url)! }
        /// The image kept on disk (the aurora's JSON is turned into an image first).
        var fileName: String { Self.info[self]!.file_name }
        var fallbackName: String { Self.info[self]!.fallback_name }
        /// How often the source changes, so how often it's worth asking.
        var refreshInterval: TimeInterval { Self.info[self]!.refresh_seconds }
        /// The most bytes the answer may have, so a wrong one can't fill memory.
        var maxBytes: Int { Self.info[self]!.max_bytes }
    }

    struct State {
        var texture: MTLTexture?
        /// When the data on disk was fetched; nil while showing the bundled copy.
        var fetched: Date?
        var lastAttempt: Date?
        var inFlight = false
        var failed = false
        var loaded = false
    }

    private let lock = NSLock()
    private var states: [Feed: State] = [:]
    /// Off for command-line renders, so a snapshot never reaches the network.
    package var allowNetwork = true
    /// Off for command-line renders too (unless `--live-earth-cache`), so they read the bundled
    /// maps and come out the same every time.
    package var useCache = true

    private init() {}

    static var directory: URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        return base.appendingPathComponent("DeepField/LiveEarth", isDirectory: true)
    }

    private func cacheURL(_ feed: Feed) -> URL { Self.directory.appendingPathComponent(feed.fileName) }

    /// The feed's texture for this frame. Loads it from disk the first time and asks for a fresh
    /// copy in the background when it's out of date; the new one shows on a later frame.
    func texture(_ feed: Feed, _ device: MTLDevice, _ queue: MTLCommandQueue) -> MTLTexture? {
        lock.lock()
        var st = states[feed] ?? State()
        if !st.loaded {
            st.loaded = true
            let cached = cacheURL(feed)
            if useCache, let tex = EarthMaps.load(cached, device, queue) {
                st.texture = tex
                st.fetched = (try? cached.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate
            } else if let url = EarthMaps.bundled(feed.fallbackName) {
                st.texture = EarthMaps.load(url, device, queue)
            }
        }
        let now = Date()
        let stale = st.fetched.map { now.timeIntervalSince($0) > feed.refreshInterval } ?? true
        // after a failure, wait a while before trying again
        let retryOK = st.lastAttempt.map { now.timeIntervalSince($0) > (st.failed ? 600 : 60) } ?? true
        let fetch = allowNetwork && stale && retryOK && !st.inFlight
        if fetch {
            st.inFlight = true
            st.lastAttempt = now
        }
        states[feed] = st
        lock.unlock()
        if fetch { refresh(feed, device, queue) }
        return st.texture
    }

    /// When the feed's data was fetched (nil: the bundled copy, or never loaded), and whether the
    /// last attempt to update it failed.
    package func status(_ feed: Feed) -> (fetched: Date?, failed: Bool) {
        lock.lock()
        defer { lock.unlock() }
        let st = states[feed]
        let onDisk = (try? cacheURL(feed).resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate
        return (st?.fetched ?? onDisk, st?.failed ?? false)
    }

    private func refresh(_ feed: Feed, _ device: MTLDevice, _ queue: MTLCommandQueue, done: (() -> Void)? = nil) {
        var request = URLRequest(url: feed.url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 60)
        request.setValue("DeepField", forHTTPHeaderField: "User-Agent")
        BoundedDownload.fetch(request, maxBytes: feed.maxBytes) { [weak self] data, _, error in
            guard let self else { return }
            var texture: MTLTexture?
            if let data, error == nil, let file = self.store(feed, data) {
                texture = EarthMaps.load(file, device, queue)
            }
            self.lock.lock()
            var st = self.states[feed] ?? State()
            st.inFlight = false
            st.failed = texture == nil
            if let texture {
                st.texture = texture
                st.fetched = Date()
            }
            self.states[feed] = st
            self.lock.unlock()
            if texture == nil {
                Log.warning("couldn't update the Live Earth \(feed) map: \(error?.localizedDescription ?? "bad response")")
            }
            done?()
        }
    }

    /// Writes the fetched data to the cache as an image, replacing the old one only when the
    /// new one is good.
    private func store(_ feed: Feed, _ data: Data) -> URL? {
        let fm = FileManager.default
        try? fm.createDirectory(at: Self.directory, withIntermediateDirectories: true)
        let url = cacheURL(feed)
        switch feed {
        case .clouds:
            guard let src = CGImageSourceCreateWithData(data as CFData, nil), EarthMaps.sizeAllowed(src),
                  let image = CGImageSourceCreateImageAtIndex(src, 0, nil), image.width >= 512 else { return nil }
            do { try data.write(to: url, options: .atomic) } catch { return nil }
        case .aurora:
            guard let pixels = Self.auroraGrid(data) else { return nil }
            guard let provider = CGDataProvider(data: Data(pixels) as CFData),
                  let image = CGImage(width: 360, height: 181, bitsPerComponent: 8, bitsPerPixel: 8, bytesPerRow: 360,
                                      space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGBitmapInfo(rawValue: 0),
                                      provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
            else { return nil }
            // encoded in memory and saved with its own temporary file, so the app and a command-line
            // fetch writing at once can't mix their files
            let png = NSMutableData()
            guard let dest = CGImageDestinationCreateWithData(png, UTType.png.identifier as CFString, 1, nil)
            else { return nil }
            CGImageDestinationAddImage(dest, image, nil)
            guard CGImageDestinationFinalize(dest) else { return nil }
            do { try (png as Data).write(to: url, options: .atomic) } catch { return nil }
        }
        return url
    }

    /// NOAA's OVATION JSON as a 360x181 grid: column i is longitude i degrees east, row j latitude
    /// 90 - j, value the percent chance of aurora overhead scaled to 0...255 (the core parses it).
    package static func auroraGrid(_ data: Data) -> [UInt8]? {
        let b = data.withUnsafeBytes { df_aurora_grid($0.bindMemory(to: UInt8.self).baseAddress, data.count) }
        defer { df_buffer_free(b) }
        guard let p = b.data, b.size == 360 * 181 else { return nil }
        return Array(UnsafeBufferPointer(start: p, count: b.size))
    }

    /// `--fetch-live-earth`: fetch both feeds now and wait, so the cache is fresh.
    package func fetchNow(_ device: MTLDevice, _ queue: MTLCommandQueue) -> Bool {
        let group = DispatchGroup()
        for feed in Feed.allCases {
            group.enter()
            lock.lock()
            states[feed, default: State()].inFlight = true
            lock.unlock()
            refresh(feed, device, queue) { group.leave() }
        }
        group.wait()
        var ok = true
        for feed in Feed.allCases {
            let s = status(feed)
            print("\(feed): \(s.failed ? "failed" : "saved to \(cacheURL(feed).path)")")
            ok = ok && !s.failed
        }
        return ok
    }
}
