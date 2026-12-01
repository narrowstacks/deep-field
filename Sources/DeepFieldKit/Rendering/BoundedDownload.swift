import Foundation

/// A GET that stops as soon as the body passes a limit, so a wrong or hostile answer from a feed
/// host can't fill memory. The limits come from the core (deepfield_core::download_limits), the
/// same ones the Windows app uses.
package final class BoundedDownload: NSObject, URLSessionDataDelegate {
    package struct TooLarge: LocalizedError {
        package let limit: Int
        package var errorDescription: String? { "the answer is longer than \(limit) bytes" }
    }

    private let limit: Int
    private let completion: (Data?, HTTPURLResponse?, Error?) -> Void
    private var data = Data()
    private var response: HTTPURLResponse?
    private var failure: Error?
    private var session: URLSession?

    /// Fetches `request`, then calls `completion` once with the body (nil on any failure,
    /// including a non-2xx answer and a body over `maxBytes`).
    package static func fetch(_ request: URLRequest, maxBytes: Int, completion: @escaping (Data?, HTTPURLResponse?, Error?) -> Void) {
        let job = BoundedDownload(limit: maxBytes, completion: completion)
        let session = URLSession(configuration: .ephemeral, delegate: job, delegateQueue: nil)
        job.session = session
        session.dataTask(with: request).resume()
        session.finishTasksAndInvalidate()
    }

    private init(limit: Int, completion: @escaping (Data?, HTTPURLResponse?, Error?) -> Void) {
        self.limit = limit
        self.completion = completion
    }

    package func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive response: URLResponse,
                            completionHandler: @escaping (URLSession.ResponseDisposition) -> Void) {
        self.response = response as? HTTPURLResponse
        if response.expectedContentLength > Int64(limit) {
            failure = TooLarge(limit: limit)
            completionHandler(.cancel)
        } else {
            completionHandler(.allow)
        }
    }

    package func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive chunk: Data) {
        data.append(chunk)
        if data.count > limit {
            failure = TooLarge(limit: limit)
            data = Data()
            dataTask.cancel()
        }
    }

    package func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        let ok = response.map { (200..<300).contains($0.statusCode) } ?? false
        let err = failure ?? error
        completion(err == nil && ok ? data : nil, response, err)
        self.session = nil
    }
}
