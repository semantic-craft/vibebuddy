import Foundation
import Testing
@testable import SonoriAudio

@Suite("Edge TTS Token Store")
struct EdgeTTSTokenStoreTests {
    @Test("Fetches token on first access and reuses cached token while fresh")
    func fetchesAndReusesCachedToken() async throws {
        let callCount = LockIsolated(0)
        let now = Date()
        let fakeExpiry = now.addingTimeInterval(3600) // 1 hour later

        let store = EdgeTTSTokenStore {
            callCount.withValue { $0 += 1 }
            return EdgeTTSTokenStore.EndpointInfo(
                region: "eastus",
                token: "token-\(callCount.value)",
                expiresAt: fakeExpiry
            )
        }

        let first = try await store.token(now: now)
        let second = try await store.token(now: now.addingTimeInterval(60))

        #expect(first.token == "token-1")
        #expect(second.token == "token-1")
        #expect(callCount.value == 1)
    }

    @Test("Deduplicates concurrent requests under single-flight")
    func deduplicatesConcurrentRequests() async throws {
        let callCount = LockIsolated(0)
        let now = Date()

        let store = EdgeTTSTokenStore {
            callCount.withValue { $0 += 1 }
            try await Task.sleep(nanoseconds: 50_000_000) // 50ms delay
            return EdgeTTSTokenStore.EndpointInfo(
                region: "eastus",
                token: "concurrent-token",
                expiresAt: now.addingTimeInterval(3600)
            )
        }

        try await withThrowingTaskGroup(of: EdgeTTSTokenStore.EndpointInfo.self) { group in
            for _ in 0..<10 {
                group.addTask {
                    try await store.token(now: now)
                }
            }
            for try await info in group {
                #expect(info.token == "concurrent-token")
            }
        }

        #expect(callCount.value == 1)
    }

    @Test("Preemptively refreshes when token is within buffer interval of expiry")
    func preemptivelyRefreshesWithinBuffer() async throws {
        let callCount = LockIsolated(0)
        let now = Date()
        let fakeExpiry = now.addingTimeInterval(100) // only 100s remaining, less than 180s buffer

        let store = EdgeTTSTokenStore {
            callCount.withValue { $0 += 1 }
            return EdgeTTSTokenStore.EndpointInfo(
                region: "eastus",
                token: "token-\(callCount.value)",
                expiresAt: fakeExpiry
            )
        }

        _ = try await store.token(now: now)
        #expect(callCount.value == 1)

        // Call again when within buffer: should trigger refresh
        let refreshed = try await store.token(now: now.addingTimeInterval(10))
        #expect(refreshed.token == "token-2")
        #expect(callCount.value == 2)
    }

    @Test("Falls back to unexpired cached token when refresh fails")
    func fallsBackToUnexpiredCachedTokenOnFailure() async throws {
        let callCount = LockIsolated(0)
        let now = Date()
        // Expires in 150s (within 180s buffer, but still unexpired)
        let fakeExpiry = now.addingTimeInterval(150)

        struct NetworkError: Error, Equatable {}

        let store = EdgeTTSTokenStore {
            let count = callCount.withValue { count -> Int in
                count += 1
                return count
            }
            if count == 1 {
                return EdgeTTSTokenStore.EndpointInfo(
                    region: "eastus",
                    token: "valid-initial-token",
                    expiresAt: fakeExpiry
                )
            } else {
                throw NetworkError()
            }
        }

        let first = try await store.token(now: now)
        #expect(first.token == "valid-initial-token")

        // 10 seconds later, still unexpired, but refresh fails: should fallback
        let fallback = try await store.token(now: now.addingTimeInterval(10))
        #expect(fallback.token == "valid-initial-token")
        #expect(callCount.value == 2)
    }

    @Test("Throws when expired and refresh fails")
    func throwsWhenExpiredAndRefreshFails() async throws {
        let callCount = LockIsolated(0)
        let now = Date()
        let fakeExpiry = now.addingTimeInterval(50) // expires in 50s

        struct NetworkError: Error, Equatable {}

        let store = EdgeTTSTokenStore {
            let count = callCount.withValue { count -> Int in
                count += 1
                return count
            }
            if count == 1 {
                return EdgeTTSTokenStore.EndpointInfo(
                    region: "eastus",
                    token: "first-token",
                    expiresAt: fakeExpiry
                )
            } else {
                throw NetworkError()
            }
        }

        _ = try await store.token(now: now)

        // 60 seconds later, token is completely expired and refresh fails -> must throw
        await #expect(throws: NetworkError.self) {
            _ = try await store.token(now: now.addingTimeInterval(60))
        }
    }

    @Test("Invalidate clears cached token and forces fresh fetch")
    func invalidateClearsCachedToken() async throws {
        let callCount = LockIsolated(0)
        let now = Date()

        let store = EdgeTTSTokenStore {
            callCount.withValue { $0 += 1 }
            return EdgeTTSTokenStore.EndpointInfo(
                region: "eastus",
                token: "token-\(callCount.value)",
                expiresAt: now.addingTimeInterval(3600)
            )
        }

        _ = try await store.token(now: now)
        #expect(callCount.value == 1)

        await store.invalidate()

        let fresh = try await store.token(now: now)
        #expect(fresh.token == "token-2")
        #expect(callCount.value == 2)
    }
}

private final class LockIsolated<Value>: @unchecked Sendable {
    private let lock = NSLock()
    private var _value: Value

    init(_ value: Value) {
        self._value = value
    }

    var value: Value {
        lock.lock()
        defer { lock.unlock() }
        return _value
    }

    func withValue<R>(_ body: (inout Value) -> R) -> R {
        lock.lock()
        defer { lock.unlock() }
        return body(&_value)
    }
}
