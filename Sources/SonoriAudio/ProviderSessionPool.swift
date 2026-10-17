import CryptoKit
import Foundation

/// One long-lived `URLSession` per provider endpoint (#142).
///
/// Speech and text requests used to build and tear down a session per request,
/// which costs a TLS handshake and connection setup every time. The pool keeps
/// one session per service and reuses it, with three guarantees:
/// - Different services never share a session (keyed by scheme + host + port).
/// - A session is bound to the credential it was first used with. When the
///   credential for that service changes, the next request gets a fresh session
///   and the old one takes no new requests: it finishes the tasks already in
///   flight and is then invalidated (Edge rotates its `Authorization` JWT, which
///   must not cancel a synthesis still running on the same host). Only a SHA-256
///   fingerprint of the credential is kept.
/// - Cancelling one request (skip / stop) cancels only that task; the session
///   stays usable. Callers rely on structured-concurrency cancellation for that.
public final class ProviderSessionPool: @unchecked Sendable {
    private struct Entry { let session: URLSession; let credential: String }
    private let lock = NSLock()
    private var entries: [String: Entry] = [:]
    private let makeSession: @Sendable () -> URLSession

    public init(makeSession: @escaping @Sendable () -> URLSession) { self.makeSession = makeSession }

    /// Headers that carry a provider credential. Anything else (content type,
    /// Edge's time-based signature) must not churn the session.
    public static let credentialHeaders = ["Authorization", "X-Api-Key", "api-key", "x-goog-api-key"]

    /// The session for this request's service, bound to the credential it carries.
    public func session(for request: URLRequest) -> URLSession {
        session(service: Self.service(of: request.url), credential: Self.credential(of: request))
    }

    public func session(service: String, credential: String?) -> URLSession {
        let fingerprint = Self.fingerprint(credential)
        let (session, stale) = lock.withLock { () -> (URLSession, URLSession?) in
            if let entry = entries[service], entry.credential == fingerprint { return (entry.session, nil) }
            let fresh = autoreleasepool(invoking: makeSession)
            let stale = entries.updateValue(Entry(session: fresh, credential: fingerprint), forKey: service)?.session
            return (fresh, stale)
        }
        stale?.finishTasksAndInvalidate()
        return session
    }

    /// Drop and invalidate the session for one service, e.g. after its credential is deleted.
    public func invalidate(service: String) {
        let stale = lock.withLock { entries.removeValue(forKey: service)?.session }
        stale?.invalidateAndCancel()
    }

    /// Drop and invalidate every session, e.g. when credentials are removed and the
    /// caller cannot map a provider to its endpoint.
    public func invalidateAll() {
        removeAll().forEach { $0.invalidateAndCancel() }
    }

    /// Drop every session but let requests already in flight finish, e.g. after a
    /// voice key is deleted: another vendor's synthesis must not be cancelled. The
    /// next request for any service opens a fresh session.
    public func retireAll() {
        removeAll().forEach { $0.finishTasksAndInvalidate() }
    }

    private func removeAll() -> [URLSession] {
        lock.withLock { () -> [URLSession] in
            defer { entries.removeAll() }
            return entries.values.map(\.session)
        }
    }

    /// Services that currently hold a live session. For tests and diagnostics.
    public var services: Set<String> { lock.withLock { Set(entries.keys) } }

    public static func service(of url: URL?) -> String {
        guard let url else { return "" }
        let port = url.port.map { ":\($0)" } ?? ""
        return "\(url.scheme ?? "")://\(url.host ?? "")\(port)".lowercased()
    }

    static func credential(of request: URLRequest) -> String? {
        let values = credentialHeaders.compactMap { request.value(forHTTPHeaderField: $0) }
        return values.isEmpty ? nil : values.joined(separator: "\n")
    }

    static func fingerprint(_ credential: String?) -> String {
        guard let credential, !credential.isEmpty else { return "" }
        return SHA256.hash(data: Data(credential.utf8)).map { String(format: "%02x", $0) }.joined()
    }
}
