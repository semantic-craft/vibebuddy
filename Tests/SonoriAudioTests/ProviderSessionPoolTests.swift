import Foundation
import Testing
@testable import SonoriAudio

/// Records every session the pool creates and every session that becomes invalid.
private final class SessionLedger: NSObject, URLSessionDelegate, @unchecked Sendable {
    private let lock = NSLock()
    private var created: [ObjectIdentifier] = []
    private var invalidated: Set<ObjectIdentifier> = []
    var createdCount: Int { lock.withLock { created.count } }
    func isInvalidated(_ session: URLSession) -> Bool { lock.withLock { invalidated.contains(ObjectIdentifier(session)) } }
    var anyInvalidated: Bool { lock.withLock { !invalidated.isEmpty } }
    func urlSession(_ session: URLSession, didBecomeInvalidWithError error: Error?) {
        _ = lock.withLock { invalidated.insert(ObjectIdentifier(session)) }
    }
    func makePool() -> ProviderSessionPool {
        ProviderSessionPool { [self] in
            let config = URLSessionConfiguration.ephemeral
            config.protocolClasses = [PoolStubProtocol.self]
            let session = URLSession(configuration: config, delegate: self, delegateQueue: nil)
            lock.withLock { created.append(ObjectIdentifier(session)) }
            return session
        }
    }
    /// Invalidation is reported asynchronously on the delegate queue.
    func waitUntilInvalidated(_ session: URLSession) async -> Bool {
        for _ in 0..<100 where !isInvalidated(session) { try? await Task.sleep(for: .milliseconds(20)) }
        return isInvalidated(session)
    }
}

/// `/hang` never answers (until cancelled); `/hold` answers once `released` is set
/// (unless stopped first); every other path returns two audio bytes.
private final class PoolStubProtocol: URLProtocol, @unchecked Sendable {
    static let started = Flag()
    static let released = Flag()
    private let stopped = Flag()
    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func startLoading() {
        switch request.url?.path {
        case "/hang": Self.started.set()
        case "/hold":
            Self.started.set()
            DispatchQueue.global().async { [self] in
                for _ in 0..<500 where !Self.released.isSet && !stopped.isSet { Thread.sleep(forTimeInterval: 0.01) }
                if !stopped.isSet { answer() }
            }
        default: answer()
        }
    }
    private func answer() {
        client?.urlProtocol(self, didReceive: HTTPURLResponse(url: request.url!, statusCode: 200, httpVersion: nil, headerFields: nil)!, cacheStoragePolicy: .notAllowed)
        client?.urlProtocol(self, didLoad: Data([1, 2])); client?.urlProtocolDidFinishLoading(self)
    }
    override func stopLoading() { stopped.set() }
}
private final class Flag: @unchecked Sendable {
    private let lock = NSLock(); private var value = false
    func set() { lock.withLock { value = true } }
    func reset() { lock.withLock { value = false } }
    var isSet: Bool { lock.withLock { value } }
}

@Suite("#142 provider session reuse", .serialized)
struct ProviderSessionPoolTests {
    private func post(_ url: String, key: String) async throws -> Data {
        try await SpeechSynthesisHTTP.post(URL(string: url)!, headers: ["Authorization": "Bearer " + key], body: ["input": "stub"])
    }

    @Test func sameServiceAndKeyReuseOneSession() async throws {
        let ledger = SessionLedger(), pool = ledger.makePool()
        try await SpeechSynthesisHTTP.$poolOverride.withValue(pool) { () async throws -> Void in
            #expect(try await post("https://api.openai.com/v1/audio/speech", key: "stub-a") == Data([1, 2]))
            #expect(try await post("https://api.openai.com/v1/audio/speech", key: "stub-a") == Data([1, 2]))
        }
        #expect(ledger.createdCount == 1)
        #expect(pool.services == ["https://api.openai.com"])
        #expect(!ledger.anyInvalidated)
    }

    @Test func differentServicesNeverShareASession() async throws {
        let ledger = SessionLedger(), pool = ledger.makePool()
        try await SpeechSynthesisHTTP.$poolOverride.withValue(pool) { () async throws -> Void in
            _ = try await post("https://api.openai.com/v1/audio/speech", key: "stub-a")
            _ = try await post("https://api.minimax.cn/v1/t2a_v2", key: "stub-a")
        }
        #expect(ledger.createdCount == 2)
        #expect(pool.services == ["https://api.openai.com", "https://api.minimax.cn"])
        #expect(pool.session(service: "https://api.openai.com", credential: "Bearer stub-a")
                !== pool.session(service: "https://api.minimax.cn", credential: "Bearer stub-a"))
    }

    @Test func changedCredentialGetsFreshSessionAndOldOneIsInvalidated() async throws {
        let ledger = SessionLedger(), pool = ledger.makePool()
        let first = pool.session(service: "https://api.openai.com", credential: "Bearer old")
        #expect(pool.session(service: "https://api.openai.com", credential: "Bearer old") === first)
        let second = pool.session(service: "https://api.openai.com", credential: "Bearer new")
        #expect(second !== first)
        #expect(await ledger.waitUntilInvalidated(first))
        #expect(!ledger.isInvalidated(second))
        #expect(ledger.createdCount == 2)
    }

    /// Edge rotates the JWT in `Authorization`; the next request then carries a new
    /// fingerprint. A synthesis still running on the old session must finish.
    @Test func changedCredentialLetsTheOldSessionsInFlightRequestFinish() async throws {
        let ledger = SessionLedger(), pool = ledger.makePool()
        PoolStubProtocol.started.reset(); PoolStubProtocol.released.reset()
        let old = pool.session(service: "https://api.openai.com", credential: "Bearer old")
        let inFlight = Task { try await old.data(from: URL(string: "https://api.openai.com/hold")!).0 }
        for _ in 0..<100 where !PoolStubProtocol.started.isSet { try await Task.sleep(for: .milliseconds(20)) }
        #expect(PoolStubProtocol.started.isSet)
        let created = ledger.createdCount
        let fresh = pool.session(service: "https://api.openai.com", credential: "Bearer new")
        #expect(fresh !== old)
        #expect(ledger.createdCount == created + 1)
        PoolStubProtocol.released.set()
        #expect(try await inFlight.value == Data([1, 2]))
        #expect(await ledger.waitUntilInvalidated(old))
        #expect(!ledger.isInvalidated(fresh))
    }

    @Test func deletingCredentialsInvalidatesSessions() async throws {
        let ledger = SessionLedger(), pool = ledger.makePool()
        let openai = pool.session(service: "https://api.openai.com", credential: "Bearer a")
        let minimax = pool.session(service: "https://api.minimax.cn", credential: "Bearer a")
        pool.invalidate(service: "https://api.openai.com")
        #expect(await ledger.waitUntilInvalidated(openai))
        #expect(pool.services == ["https://api.minimax.cn"])
        pool.invalidateAll()
        #expect(await ledger.waitUntilInvalidated(minimax))
        #expect(pool.services.isEmpty)
        #expect(pool.session(service: "https://api.openai.com", credential: "Bearer a") !== openai)
    }

    @Test func onlyCredentialHeadersBindTheSessionAndKeysAreNotStored() {
        let ledger = SessionLedger(), pool = ledger.makePool()
        var a = URLRequest(url: URL(string: "https://speech.platform.bing.com/x")!)
        a.setValue("signature-1", forHTTPHeaderField: "X-MT-Signature")
        var b = a; b.setValue("signature-2", forHTTPHeaderField: "X-MT-Signature")
        #expect(pool.session(for: a) === pool.session(for: b))
        for header in ProviderSessionPool.credentialHeaders {
            var keyed = URLRequest(url: URL(string: "https://example.invalid/")!)
            keyed.setValue("secret-key", forHTTPHeaderField: header.lowercased())
            #expect(ProviderSessionPool.credential(of: keyed) == "secret-key")
        }
        #expect(!ProviderSessionPool.fingerprint("secret-key").contains("secret"))
        #expect(ProviderSessionPool.fingerprint("secret-key").count == 64)
    }

    @Test func cancellingOneRequestKeepsTheSessionUsable() async throws {
        let ledger = SessionLedger(), pool = ledger.makePool()
        PoolStubProtocol.started.reset()
        try await SpeechSynthesisHTTP.$poolOverride.withValue(pool) { () async throws -> Void in
            let skipped = Task { try await post("https://api.openai.com/hang", key: "stub-a") }
            for _ in 0..<100 where !PoolStubProtocol.started.isSet { try await Task.sleep(for: .milliseconds(20)) }
            #expect(PoolStubProtocol.started.isSet)
            skipped.cancel()
            await #expect(throws: CancellationError.self) { try await skipped.value }
            #expect(try await post("https://api.openai.com/v1/audio/speech", key: "stub-a") == Data([1, 2]))
        }
        #expect(ledger.createdCount == 1)
        #expect(!ledger.anyInvalidated)
    }

    @Test func deletingAVoiceKeyLetsOtherVendorsInFlightSynthesisFinish() async throws {
        let ledger = SessionLedger(), pool = ledger.makePool()
        PoolStubProtocol.started.reset(); PoolStubProtocol.released.reset()
        let minimax = pool.session(service: "https://api.minimax.cn", credential: "Bearer stub-b")
        try await SpeechSynthesisHTTP.$poolOverride.withValue(pool) { () async throws -> Void in
            let inFlight = Task { try await post("https://api.openai.com/hold", key: "stub-a") }
            for _ in 0..<100 where !PoolStubProtocol.started.isSet { try await Task.sleep(for: .milliseconds(20)) }
            #expect(PoolStubProtocol.started.isSet)
            pool.retireAll()  // what `SpeechSynthesis.invalidateSessions()` runs
            #expect(pool.services.isEmpty)
            PoolStubProtocol.released.set()
            #expect(try await inFlight.value == Data([1, 2]))
        }
        let created = ledger.createdCount
        #expect(pool.session(service: "https://api.minimax.cn", credential: "Bearer stub-b") !== minimax)
        #expect(ledger.createdCount == created + 1)
        #expect(await ledger.waitUntilInvalidated(minimax))
    }

    @Test func qwenPoolSessionsKeepNoCookiesOrCredentials() {
        let service = "wss://qwen-config-test.invalid"
        defer { QwenSpeechTransport.pool.invalidate(service: service) }
        let config = QwenSpeechTransport.pool.session(service: service, credential: nil).configuration
        #expect(config.urlCache == nil)
        #expect(config.httpCookieStorage == nil)
        #expect(config.urlCredentialStorage == nil)
        #expect(config.httpShouldSetCookies == false)
    }
}
