import CDeepFieldCore
import Foundation

/// The app's HTTP client as the core's download stores take it (`DFFetch`): the past clouds'
/// (`CloudStore`) and Live Earth's live feeds' (`FeedStore`).
package enum CoreFetch {
    /// What one GET found: the body of a 2xx answer, an answer longer than allowed (final, not
    /// asked again), or why there was none.
    package enum Answer {
        case body(Data), tooLarge, failed(String)
    }

    /// One GET of a URL, allowed at most `maxBytes` and `timeout` seconds. Called on a store's
    /// worker threads (or the caller's, while waiting), so it blocks until it has the answer.
    package typealias Get = (_ url: String, _ maxBytes: Int, _ timeout: TimeInterval) -> Answer

    /// The fetch, kept alive for the store's workers until the core releases it.
    private final class Box {
        let get: Get
        init(_ get: @escaping Get) { self.get = get }
    }

    /// `get` as the C callbacks. The core calls `release` once, even when it can't open the store.
    static func callbacks(_ get: @escaping Get) -> DFFetch {
        let ctx = Unmanaged.passRetained(Box(get)).toOpaque()
        return DFFetch(ctx: ctx, get: { ctx, url, maxBytes, timeout, body, put in
            guard let ctx, let url else { return 2 }
            let get = Unmanaged<Box>.fromOpaque(ctx).takeUnretainedValue().get
            switch get(String(cString: url), maxBytes, timeout) {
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
            if let ctx { Unmanaged<Box>.fromOpaque(ctx).release() }
        })
    }

    /// The stores' GET, through URLSession: the app's User-Agent and no local cache, stopped once
    /// past `maxBytes`. It blocks its thread (a store worker, or a command-line render's) until the
    /// answer; the session answers on its own queue, so blocking the main thread can't deadlock it.
    static func download(_ url: String, maxBytes: Int, timeout: TimeInterval) -> Answer {
        guard let u = URL(string: url) else { return .failed("not a URL: \(url)") }
        var request = URLRequest(url: u, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: timeout)
        request.setValue("DeepField", forHTTPHeaderField: "User-Agent")
        var answer = Answer.failed("no answer")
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
