import CDeepFieldCore
import Foundation

/// The core's store for Live Earth's live feeds (deepfield_core::live_earth_feeds::FeedStore): it
/// decides when to fetch the cloud map and aurora forecast through the app's `CoreFetch.Get`,
/// caches them, falls back to the bundled copies, and hands back each new image file's bytes once,
/// to be answered for by id.
package final class FeedStore {
    private let handle: OpaquePointer

    /// A store over the cache folder `directory` (made when first written to), with the bundled
    /// copies in `bundled`.
    package init?(directory: URL, bundled: URL?, fetch: @escaping CoreFetch.Get) {
        let callbacks = CoreFetch.callbacks(fetch)
        let h = directory.path.withCString { dir in
            guard let bundled else { return df_feed_store_open(dir, nil, callbacks) }
            return bundled.path.withCString { df_feed_store_open(dir, $0, callbacks) }
        }
        guard let h else { return nil }
        handle = h
    }

    deinit { df_feed_store_free(handle) }

    /// Whether the store may fetch, and read the cache (command-line renders turn both off).
    package func setOptions(network: Bool, cache: Bool) {
        df_feed_store_set_options(handle, network, cache)
    }

    /// An image file's bytes and the id to answer for it with.
    package struct Image {
        package let id: UInt64
        package let data: Data
    }

    /// The feed's new image file to make its texture from, or nil when there's none: the cached
    /// (or bundled) copy first, then each fetched copy once. Starts a fetch in the background when
    /// the data is out of date. Answer each with `accept` or `reject`; a fetched copy is saved to
    /// the cache only once accepted.
    package func update(_ feed: LiveEarthFeeds.Feed) -> Image? {
        var id: UInt64 = 0
        return Self.image(df_feed_store_update(handle, feed.rawValue, &id), id)
    }

    private static func image(_ b: DFBuffer, _ id: UInt64) -> Image? {
        defer { df_buffer_free(b) }
        return b.data.map { Image(id: id, data: Data(bytes: $0, count: b.size)) }
    }

    /// For image `id`, made into a texture: a fetched copy is saved to the cache. The cache file
    /// now holding it, or nil when none does.
    @discardableResult
    package func accept(_ feed: LiveEarthFeeds.Feed, _ id: UInt64) -> String? {
        CoreCall.answerText(df_feed_store_accept(handle, feed.rawValue, id))
    }

    /// For image `id`, which couldn't be made into a texture: a cached copy gives way to the
    /// bundled one, and a fetched one counts as a failed fetch and isn't saved.
    package func reject(_ feed: LiveEarthFeeds.Feed, _ id: UInt64) {
        df_feed_store_reject(handle, feed.rawValue, id)
    }

    /// When the feed's data was fetched (nil: the bundled copy), and whether the last attempt to
    /// update it failed.
    package func status(_ feed: LiveEarthFeeds.Feed) -> (fetched: Date?, failed: Bool) {
        var when = 0.0, failed = false
        let fetched = df_feed_store_status(handle, feed.rawValue, &when, &failed)
        return (fetched ? Date(timeIntervalSince1970: when) : nil, failed)
    }

    /// Fetches the feed now and waits (`--fetch-live-earth`): the image, saved to the cache only
    /// once accepted, or nil.
    package func fetch(_ feed: LiveEarthFeeds.Feed) -> Image? {
        var id: UInt64 = 0
        return Self.image(df_feed_store_fetch(handle, feed.rawValue, &id), id)
    }
}
