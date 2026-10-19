import Foundation

public actor EdgeTTSTokenStore {
    public struct EndpointInfo: Sendable, Equatable {
        public let region: String
        public let token: String
        public let expiresAt: Date

        public init(region: String, token: String, expiresAt: Date) {
            self.region = region
            self.token = token
            self.expiresAt = expiresAt
        }
    }

    public typealias EndpointFetcher = @Sendable () async throws -> EndpointInfo

    /// Refresh token if within 3 minutes of expiry.
    public static let refreshBufferInterval: TimeInterval = 180

    private let fetcher: EndpointFetcher
    private var cached: EndpointInfo?
    private var inFlightFetch: Task<EndpointInfo, any Error>?

    public init(fetcher: @escaping EndpointFetcher) {
        self.fetcher = fetcher
    }

    public func token(now: Date = Date()) async throws -> EndpointInfo {
        if let cached, now < cached.expiresAt.addingTimeInterval(-Self.refreshBufferInterval) {
            return cached
        }

        if let inFlight = inFlightFetch {
            return try await inFlight.value
        }

        let task = Task {
            try await fetcher()
        }
        inFlightFetch = task

        do {
            let fresh = try await task.value
            self.cached = fresh
            self.inFlightFetch = nil
            return fresh
        } catch {
            self.inFlightFetch = nil
            if let cached, now < cached.expiresAt {
                return cached
            }
            throw error
        }
    }

    public func invalidate() {
        self.cached = nil
        self.inFlightFetch = nil
    }

    /// Drops the cached token only if it is still `token`: two pieces rejected with the
    /// same stale token refresh it once, and a later rejection never drops a newer token.
    public func invalidate(token: String) {
        guard cached?.token == token else { return }
        invalidate()
    }
}
