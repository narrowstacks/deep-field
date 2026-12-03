import CDeepFieldCore
import Foundation

/// The core's cloud history store (deepfield_core::cloud_history::store): it picks the source for
/// a past moment, fetches and caches its frames through the app's `Fetch`, fetches a map made from
/// only some satellites again later, keeps the folder under its size cap, and hands back the bytes
/// to upload. Each change is handed out once, so a caller shared by several threads holds one lock
/// across `request` and `applyChanges`.
package final class CloudStore {
    /// What one GET found: the body of a 2xx answer, an answer longer than allowed (final, not
    /// asked again), or why there was none.
    package enum Answer {
        case body(Data), tooLarge, failed(String)
    }

    /// One GET of a URL, allowed at most `maxBytes` and `timeout` seconds. Called on the store's
    /// worker threads (or the caller's, while waiting), so it blocks until it has the answer.
    package typealias Fetch = (_ url: String, _ maxBytes: Int, _ timeout: TimeInterval) -> Answer

    /// A texture the store hands out: a map or a flow of one source's frame.
    package struct Frame: Hashable {
        let layer: Int32, source: Int32, t: Int64
        var isMap: Bool { layer == 0 }

        init(_ f: DFCloudFrame) { (layer, source, t) = (f.layer, f.source, f.t) }
    }

    /// The frames either side of a moment, the motion between them, and how far between them it
    /// is (0 at `a`, 1 at `b`).
    package struct Moment {
        let a: Frame, b: Frame, flow: Frame, fraction: Float
    }

    package struct Prefetched: Decodable {
        let source: String, ready: Int, pairs: Int
    }

    /// The sizes of the store's maps (gray pixels) and flows (two float32s each).
    static let (mapWidth, mapHeight) = coreSize(df_clouds_map_size)
    static let (flowWidth, flowHeight) = coreSize(df_clouds_flow_size)

    private static func coreSize(_ get: (UnsafeMutablePointer<Int>?, UnsafeMutablePointer<Int>?) -> Void) -> (Int, Int) {
        var w = 0, h = 0
        get(&w, &h)
        return (w, h)
    }

    private let handle: OpaquePointer

    /// The fetch, kept alive for the store's workers until the core releases it.
    private final class FetchBox {
        let fetch: Fetch
        init(_ fetch: @escaping Fetch) { self.fetch = fetch }
    }

    /// A store over the history folder `directory` (made when first written to).
    package init?(directory: URL, fetch: @escaping Fetch) {
        let ctx = Unmanaged.passRetained(FetchBox(fetch)).toOpaque()
        let callbacks = DFFetch(ctx: ctx, get: { ctx, url, maxBytes, timeout, body, put in
            guard let ctx, let url else { return 2 }
            let fetch = Unmanaged<FetchBox>.fromOpaque(ctx).takeUnretainedValue().fetch
            switch fetch(String(cString: url), maxBytes, timeout) {
            case .body(let data):
                data.withUnsafeBytes { put?(body, $0.bindMemory(to: UInt8.self).baseAddress, $0.count) }
                return 0
            case .tooLarge:
                return 1
            case .failed(let why):
                Array(why.utf8).withUnsafeBufferPointer { put?(body, $0.baseAddress, $0.count) }
                return 2
            }
        }, release: { ctx in
            if let ctx { Unmanaged<FetchBox>.fromOpaque(ctx).release() }
        })
        // the core releases the fetch even when it can't open the store
        guard let h = directory.path.withCString({ df_cloud_store_open($0, callbacks) }) else { return nil }
        handle = h
    }

    deinit { df_cloud_store_free(handle) }

    /// Command-line renders wait for downloads in `request`; the app has them made in the
    /// background and asks again on later frames.
    package var wait = false {
        didSet { df_cloud_store_set_wait(handle, wait) }
    }

    /// The frames for `date` seen from above `home` (a unit vector) at `distance` Earth radii, or
    /// nil when the moment is too recent for past clouds or its frames are still coming. Apply
    /// `applyChanges` after it: the frames named are then all loaded.
    package func request(_ date: Date, home: SIMD3<Double>, distance: Double, now: Date) -> Moment? {
        var m = DFCloudMoment()
        guard df_cloud_store_request(handle, date.timeIntervalSince1970, home.x, home.y, home.z, distance,
                                     now.timeIntervalSince1970, &m) else { return nil }
        return Moment(a: Frame(m.a), b: Frame(m.b), flow: Frame(m.flow), fraction: m.fraction)
    }

    /// Hands every change since the last call to `apply`, in order: a frame's bytes to upload, or
    /// nil to drop its texture. The bytes are freed when `apply` returns.
    package func applyChanges(_ apply: (Frame, UnsafeRawBufferPointer?) -> Void) {
        var frame = DFCloudFrame(), bytes = DFBuffer()
        while df_cloud_store_change(handle, &frame, &bytes) {
            defer { df_buffer_free(bytes) }
            apply(Frame(frame), bytes.data.map { UnsafeRawBufferPointer(start: $0, count: bytes.size) })
        }
    }

    /// For an upload that couldn't be made into a texture: the frame no longer counts as loaded,
    /// and is handed out again after the usual wait for a failure.
    package func forget(_ frame: Frame) {
        df_cloud_store_forget(handle, DFCloudFrame(layer: frame.layer, source: frame.source, t: frame.t))
    }

    /// Fetches every frame and flow a span needs (`--prefetch-history`); nil when its start is too
    /// recent for past clouds.
    package func prefetch(from start: Date, seconds: Double, home: SIMD3<Double>, distance: Double, now: Date = Date()) -> Prefetched? {
        CoreCall.decode(Prefetched.self, df_cloud_store_prefetch(handle, start.timeIntervalSince1970, seconds, home.x, home.y,
                                                                 home.z, distance, now.timeIntervalSince1970),
                        "past clouds' prefetch", nullIsAnswer: true)
    }
}
