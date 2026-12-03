import CDeepFieldCore
import Foundation

/// The core's store for Live Earth's live feeds (deepfield_core::live_earth_feeds::FeedStore): it
/// decides when to fetch the cloud map and aurora forecast through the app's `CoreFetch.Get`,
/// caches them, falls back to the bundled copies, and hands back each new image file's bytes once.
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

    /// The feed's new image file to make its texture from, or nil when there's none: the cached
    /// (or bundled) copy first, then each fetched copy once. Starts a fetch in the background when
    /// the data is out of date.
    package func update(_ feed: LiveEarthFeeds.Feed) -> Data? {
        let b = df_feed_store_update(handle, feed.rawValue)
        defer { df_buffer_free(b) }
        return b.data.map { Data(bytes: $0, count: b.size) }
    }

    /// For an image `update` gave that couldn't be made into a texture: a cached copy gives way to
    /// the bundled one, and a fetched one counts as a failed fetch.
    package func reject(_ feed: LiveEarthFeeds.Feed) {
        df_feed_store_reject(handle, feed.rawValue)
    }

    /// When the feed's data was fetched (nil: the bundled copy), and whether the last attempt to
    /// update it failed.
    package func status(_ feed: LiveEarthFeeds.Feed) -> (fetched: Date?, failed: Bool) {
        var when = 0.0, failed = false
        let fetched = df_feed_store_status(handle, feed.rawValue, &when, &failed)
        return (fetched ? Date(timeIntervalSince1970: when) : nil, failed)
    }

    /// Fetches the feed now and waits (`--fetch-live-earth`): the file it was saved to, or nil.
    package func fetch(_ feed: LiveEarthFeeds.Feed) -> String? {
        CoreCall.answerText(df_feed_store_fetch(handle, feed.rawValue))
    }
}
