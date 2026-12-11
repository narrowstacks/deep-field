import Foundation
import Metal

/// Live Earth's two live layers, the latest global cloud map and NOAA's aurora forecast (see
/// crates/core/src/live_earth_feeds.rs for the sources). The core's store (`FeedStore`) decides when to
/// fetch, caches them in Application Support and falls back to the copies bundled in
/// Resources/Earth; this gives it URLSession for the network (`CoreFetch.download`) and turns the
/// image files it hands back into textures, decoded with ImageIO.
package final class LiveEarthFeeds {
    package static let shared = LiveEarthFeeds()

    /// The core's feed index.
    package enum Feed: Int32, CaseIterable {
        case clouds, aurora
    }

    private let store = FeedStore(directory: LiveEarthFeeds.directory, bundled: EarthMaps.directory(), fetch: CoreFetch.download)
    /// Held across asking the store and making the texture: several displays' renderers share
    /// this, and the store hands each image out once.
    private let lock = NSLock()
    private var textures: [Feed: MTLTexture] = [:]
    /// Feeds whose new image is being decoded in the background; the store isn't asked for
    /// another meanwhile, so the newest image is the last to land.
    private var decoding: Set<Feed> = []

    /// Off for command-line renders, so a snapshot never reaches the network.
    package var allowNetwork = true {
        didSet { store?.setOptions(network: allowNetwork, cache: useCache) }
    }
    /// Off for command-line renders too (unless `--live-earth-cache`), so they read the bundled
    /// maps and come out the same every time.
    package var useCache = true {
        didSet { store?.setOptions(network: allowNetwork, cache: useCache) }
    }

    private init() {}

    static var directory: URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        return base.appendingPathComponent("DeepField/LiveEarth", isDirectory: true)
    }

    /// The feed's texture for this frame. The store reads it from disk the first time and fetches
    /// a fresh copy in the background when it's out of date; the new one shows on a later frame.
    func texture(_ feed: Feed, _ device: MTLDevice, _ queue: MTLCommandQueue) -> MTLTexture? {
        guard let store else { return nil }
        lock.lock()
        defer { lock.unlock() }
        // a cached copy that won't decode gives way to the bundled one at once
        while !decoding.contains(feed), let image = store.update(feed) {
            // the first map loads here, as it always has; a fetched one replacing it is decoded
            // off the render thread, and the old one shows until it's ready
            if textures[feed] != nil {
                decoding.insert(feed)
                DispatchQueue.global(qos: .utility).async { [self] in
                    let tex = EarthMaps.load(image.data, device, queue)
                    // answered before taking the lock: accepting a fetched map moves its file
                    // into the cache
                    answer(feed, image, made: tex != nil)
                    lock.lock()
                    defer { lock.unlock() }
                    decoding.remove(feed)
                    if let tex { textures[feed] = tex }
                }
                break
            }
            let tex = EarthMaps.load(image.data, device, queue)
            answer(feed, image, made: tex != nil)
            if let tex {
                textures[feed] = tex
                break
            }
        }
        return textures[feed]
    }

    /// Tells the store whether an image became a texture: a fetched one is saved to the cache only
    /// then.
    private func answer(_ feed: Feed, _ image: FeedStore.Image, made: Bool) {
        if made {
            store?.accept(feed, image.id)
        } else {
            Log.warning("couldn't make a texture of the Live Earth \(feed) map, keeping the old one")
            store?.reject(feed, image.id)
        }
    }

    /// When the feed's data was fetched (nil: the bundled copy), and whether the last attempt to
    /// update it failed.
    package func status(_ feed: Feed) -> (fetched: Date?, failed: Bool) {
        store?.status(feed) ?? (nil, false)
    }

    /// `--fetch-live-earth`: fetch both feeds now and wait, so the cache is fresh. Each is saved
    /// only when it decodes, as the wallpaper would make its texture.
    package func fetchNow() -> Bool {
        guard let store else { return false }
        var saved: [Feed: String] = [:]
        let lock = NSLock()
        DispatchQueue.concurrentPerform(iterations: Feed.allCases.count) { i in
            let feed = Feed.allCases[i]
            let path = store.fetch(feed).flatMap { image -> String? in
                guard EarthMaps.decodes(image.data) else {
                    store.reject(feed, image.id)
                    return nil
                }
                return store.accept(feed, image.id)
            }
            lock.lock()
            saved[feed] = path
            lock.unlock()
        }
        for feed in Feed.allCases {
            print("\(feed): \(saved[feed].map { "saved to \($0)" } ?? "failed")")
        }
        return saved.count == Feed.allCases.count
    }
}
