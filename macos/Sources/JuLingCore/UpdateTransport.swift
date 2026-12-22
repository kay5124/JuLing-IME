import Foundation
import JuLingModels

enum DownloadResponse {
    case body(Data)
    case redirect(String)
}

struct LimitedBody {
    let limit: Int
    private(set) var data = Data()

    mutating func append(_ chunk: Data) throws {
        guard chunk.count <= limit - data.count else { throw JuLingBackendError("更新檔超過大小限制") }
        data.append(chunk)
    }
}

final class UpdateTransport: NSObject, URLSessionDataDelegate, @unchecked Sendable {
    private var body: LimitedBody
    private let continuation: CheckedContinuation<DownloadResponse, Error>
    private var failure: Error?
    private var location: String?

    private init(limit: Int, continuation: CheckedContinuation<DownloadResponse, Error>) {
        body = LimitedBody(limit: limit)
        self.continuation = continuation
    }

    static func load(_ url: URL, limit: Int) async throws -> DownloadResponse {
        let config = URLSessionConfiguration.ephemeral
        config.httpCookieStorage = nil
        config.urlCache = nil
        config.httpShouldSetCookies = false
        config.requestCachePolicy = .reloadIgnoringLocalCacheData
        config.timeoutIntervalForRequest = 15
        config.timeoutIntervalForResource = 180
        config.httpAdditionalHeaders = ["User-Agent": "JuLing-IME-Updater"]
        return try await withCheckedThrowingContinuation { continuation in
            let delegate = UpdateTransport(limit: limit, continuation: continuation)
            let session = URLSession(configuration: config, delegate: delegate, delegateQueue: nil)
            session.dataTask(with: url).resume()
        }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask,
                    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
                    completionHandler: @escaping (URLRequest?) -> Void) {
        location = response.value(forHTTPHeaderField: "Location")
        completionHandler(nil)
    }

    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive response: URLResponse,
                    completionHandler: @escaping (URLSession.ResponseDisposition) -> Void) {
        guard let http = response as? HTTPURLResponse else {
            failure = JuLingBackendError("無效的更新回應")
            return completionHandler(.cancel)
        }
        if [301, 302, 303, 307, 308].contains(http.statusCode) {
            location = http.value(forHTTPHeaderField: "Location")
            return completionHandler(.cancel)
        }
        guard http.statusCode == 200, http.expectedContentLength <= Int64(body.limit) else {
            failure = JuLingBackendError("更新下載失敗或超過大小限制")
            return completionHandler(.cancel)
        }
        completionHandler(.allow)
    }

    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
        guard failure == nil else { return }
        do { try body.append(data) }
        catch {
            failure = error
            dataTask.cancel()
        }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        defer { session.finishTasksAndInvalidate() }
        if let failure { continuation.resume(throwing: failure) }
        else if let location { continuation.resume(returning: .redirect(location)) }
        else if let error { continuation.resume(throwing: error) }
        else { continuation.resume(returning: .body(body.data)) }
    }
}
