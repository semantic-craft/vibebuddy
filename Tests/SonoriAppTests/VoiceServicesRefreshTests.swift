import XCTest
import SonoriAudio
import SonoriCore
@testable import SonoriApp

/// 读取挂起（不是占住线程）直到测试放行；模拟 SecItemCopyMatching 等一个永不上屏的
/// SecurityAgent 对话框（#156）。首次读取挂住，放行后其余读取直接通过。
@MainActor private final class BlockedVoiceCredentials: VoiceCredentialStore {
    private let lock = NSLock()
    private var entered = 0
    private var continuation: CheckedContinuation<Void, Never>?
    private var released = false
    var isReadBlocked: Bool { lock.withLock { entered > 0 } }
    func read(_ provider: VoiceProvider) async throws -> String? {
        lock.withLock { entered += 1 }
        defer { lock.withLock { entered -= 1 } }
        let shouldPark = lock.withLock { !released }
        if shouldPark {
            await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
                lock.withLock { self.continuation = continuation }
            }
        }
        return "blocked-key"
    }
    func release() {
        let parked = lock.withLock { released = true; let c = continuation; continuation = nil; return c }
        parked?.resume()
    }
    func save(_ key: String, for provider: VoiceProvider) throws {}
    func remove(_ provider: VoiceProvider) throws {}
}

/// 统计底层读取次数的凭据存储，值保存在内存里。
@MainActor private final class CountingVoiceCredentials: VoiceCredentialStore {
    let memory = MemoryVoiceCredentials()
    private(set) var readCount = 0
    func read(_ provider: VoiceProvider) async throws -> String? {
        readCount += 1
        return try await memory.read(provider)
    }
    func save(_ key: String, for provider: VoiceProvider) throws { try memory.save(key, for: provider) }
    func remove(_ provider: VoiceProvider) throws { try memory.remove(provider) }
}

/// #157 审查：按 provider 可控阻塞的凭据存储——读取挂起直到测试放行，save/remove 走内存。
/// 模拟某家的钥匙串读取卡在 SecurityAgent 时，另一家被保存或断开。
@MainActor private final class GatedVoiceCredentials: VoiceCredentialStore {
    private let lock = NSLock()
    private var gated: Set<VoiceProvider> = []
    private var parked: [VoiceProvider: CheckedContinuation<Void, Never>] = [:]
    private let memory = MemoryVoiceCredentials()
    func gate(_ provider: VoiceProvider) { lock.withLock { _ = gated.insert(provider) } }
    func isReadBlocked(_ provider: VoiceProvider) -> Bool { lock.withLock { parked[provider] != nil } }
    func release(_ provider: VoiceProvider) {
        let continuation: CheckedContinuation<Void, Never>? = lock.withLock {
            gated.remove(provider)
            return parked.removeValue(forKey: provider)
        }
        continuation?.resume()
    }
    func read(_ provider: VoiceProvider) async throws -> String? {
        let shouldPark = lock.withLock { gated.contains(provider) }
        // 在挂起前取值：对应真实 SecItemCopyMatching 已读出旧条目、等授权返回后才交付。
        let value = try await memory.read(provider)
        if shouldPark {
            await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
                lock.withLock { parked[provider] = continuation }
            }
        }
        return value
    }
    func save(_ key: String, for provider: VoiceProvider) throws { try memory.save(key, for: provider) }
    func remove(_ provider: VoiceProvider) throws { try memory.remove(provider) }
}

/// 每家第一次读取按注入错误失败，之后成功返回可用密钥；统计底层读取次数。
@MainActor private final class OnceFailingVoiceCredentials: VoiceCredentialStore {
    private let error: Error
    private var failedProviders: Set<VoiceProvider> = []
    private(set) var readCount = 0
    init(_ error: Error) { self.error = error }
    func read(_ provider: VoiceProvider) async throws -> String? {
        readCount += 1
        if !failedProviders.contains(provider) {
            failedProviders.insert(provider)
            throw error
        }
        return "recovered-key"
    }
    func save(_ key: String, for provider: VoiceProvider) throws {}
    func remove(_ provider: VoiceProvider) throws {}
}

/// 按注入的错误读取失败。
@MainActor private final class FailingVoiceCredentials: VoiceCredentialStore {
    let error: Error
    init(_ error: Error) { self.error = error }
    func read(_ provider: VoiceProvider) async throws -> String? { throw error }
    func save(_ key: String, for provider: VoiceProvider) throws {}
    func remove(_ provider: VoiceProvider) throws {}
}

@MainActor final class VoiceServicesRefreshTests: XCTestCase {
    private var requiredProviders: [VoiceProvider] { VoiceServices.providers.filter { $0.requiresApiKey } }

    /// #156：凭据读取被挂住时，refresh() 必须先返回、主线程继续推进，
    /// 读取本身在后台进行。测试体运行在 MainActor 上：能带着「读取仍挂起」
    /// 的状态走到断言行，就证明主线程没有被同步读取占住。
    func testRefreshReturnsWhileTheCredentialReadIsStillBlocked() async throws {
        let credentials = BlockedVoiceCredentials()
        let services = VoiceServices(credentials: credentials)
        services.refresh()
        try await waitFor("凭据读取应在 refresh 返回后仍挂起（否则主线程被同步读取阻塞）") { credentials.isReadBlocked }
        XCTAssertEqual(services.statuses[.grok], .reading)
        credentials.release()
    }

    /// #156：同一会话内第二次刷新必须命中缓存，不得重新读取（重新触发授权）。
    func testRefreshReusesCachedCredentialsWithinTheSession() async throws {
        let credentials = CountingVoiceCredentials()
        let services = VoiceServices(credentials: credentials)
        services.refresh()
        try await waitFor("首次刷新应完成一轮读取") { credentials.readCount >= self.requiredProviders.count }
        services.refresh()
        await waitForReadsToSettle { credentials.readCount }
        XCTAssertEqual(credentials.readCount, requiredProviders.count, "第二次刷新不应重新读取钥匙串")
    }

    /// #156：授权被拒和读取超时都要落到可读状态，而不是卡死或笼统的「出错」。
    func testRefreshShowsReadableStatusWhenKeychainAccessIsDeniedOrTimesOut() async throws {
        let denied = VoiceServices(credentials: FailingVoiceCredentials(SpeechSynthesisFailure.keychainDenied))
        await denied.refreshNow()
        XCTAssertEqual(denied.statuses[.grok], .keychainDenied)
        XCTAssertFalse(denied.configured.contains(.grok))
        let timedOut = VoiceServices(credentials: FailingVoiceCredentials(SpeechSynthesisFailure.keychainTimedOut))
        await timedOut.refreshNow()
        XCTAssertEqual(timedOut.statuses[.grok], .keychainTimedOut)
        let other = VoiceServices(credentials: FailingVoiceCredentials(SpeechSynthesisFailure.configuration))
        await other.refreshNow()
        XCTAssertEqual(other.statuses[.grok], .keychainUnreadable)
    }

    /// #156：SecItem 永不返回时，读取在预算内以超时失败结束，不挂住调用方。
    func testKeychainReadTimesOutWhenSecurityNeverAnswers() async throws {
        let store = KeychainVoiceCredentials(rawRead: { _ in
            Thread.sleep(forTimeInterval: 1.5)
            return VoiceKeychainRead("late-key")
        }, readTimeout: 0.2)
        let started = Date()
        do {
            _ = try await store.read(.grok)
            XCTFail("挂起的 SecItem 读取应当超时失败")
        } catch {
            XCTAssertEqual(error as? SpeechSynthesisFailure, .keychainTimedOut)
        }
        XCTAssertLessThan(Date().timeIntervalSince(started), 1)
    }

    /// 拒绝族 OSStatus 映射为「需要授权」，其余保持笼统失败。
    func testSecurityStatusesMapToReadableFailures() {
        XCTAssertEqual(KeychainVoiceCredentials.failure(for: errSecAuthFailed), .keychainDenied)
        XCTAssertEqual(KeychainVoiceCredentials.failure(for: errSecUserCanceled), .keychainDenied)
        XCTAssertEqual(KeychainVoiceCredentials.failure(for: errSecInteractionNotAllowed), .keychainDenied)
        XCTAssertEqual(KeychainVoiceCredentials.failure(for: errSecNotAvailable), .configuration)
    }

    /// 会话缓存的失效路径：save 后读缓存值、disconnect 后视为未保存，均不重读底层。
    func testSaveAndDisconnectSupersedeTheCachedCredential() async throws {
        let credentials = CountingVoiceCredentials()
        let services = VoiceServices(credentials: credentials)
        await services.refreshNow()
        let readsAfterRefresh = credentials.readCount
        XCTAssertEqual(readsAfterRefresh, requiredProviders.count)
        try await services.save("new-key", provider: .grok)
        let key = await services.storedKey(.grok)
        XCTAssertEqual(key, "new-key")
        XCTAssertEqual(credentials.readCount, readsAfterRefresh, "save 后应读缓存而不是重读底层")
        try await services.disconnect(.grok)
        let cleared = await services.storedKey(.grok)
        XCTAssertNil(cleared)
        await services.refreshNow()
        XCTAssertEqual(services.statuses[.grok], .unconfigured)
    }

    /// #157 审查必须修 1：A 家读取挂起时保存 B 家，不得把 A 卡在「读取中…」——
    /// 代际必须按 provider 记，跨家保存不能作废在途读取。
    func testSavingOneProviderDoesNotStallAnotherProviderPendingRead() async throws {
        let credentials = GatedVoiceCredentials()
        credentials.gate(.grok)
        try credentials.save("gated-key", for: .grok)
        let services = VoiceServices(credentials: credentials)
        services.refresh()
        try await waitFor("grok 的读取应挂起") { credentials.isReadBlocked(.grok) }
        try await services.save("qwen-key", provider: .qwen)
        credentials.release(.grok)
        try await waitFor("放行后 grok 应脱离「读取中…」并应用读取结果") {
            services.statuses[.grok] != .reading && services.configured.contains(.grok)
        }
        XCTAssertEqual(services.statuses[.grok], .untested(keyless: false))
    }

    /// #157 审查必须修 1：读取挂起期间本家被断开，readKey 不得把已删密钥交给
    /// storedKey／合成路径。
    func testStoredKeyDoesNotReturnTheKeyDeletedDuringAPendingRead() async throws {
        let credentials = GatedVoiceCredentials()
        credentials.gate(.grok)
        try credentials.save("gated-key", for: .grok)
        let services = VoiceServices(credentials: credentials)
        let pending = Task { await services.storedKey(.grok) }
        try await waitFor("grok 的读取应挂起") { credentials.isReadBlocked(.grok) }
        try await services.disconnect(.grok)
        credentials.release(.grok)
        let key = await pending.value
        XCTAssertNil(key, "断开期间完成的读取不得再返回被删密钥")
    }

    /// #157 审查建议 4：一家读取超时通常意味着 SecurityAgent 整体卡住，同一轮
    /// 剩余服务商直接标为同样状态，不再串行排满一串注定挂起的读取。
    func testRefreshShortCircuitsRemainingProvidersAfterOneTimesOut() async throws {
        let credentials = OnceFailingVoiceCredentials(SpeechSynthesisFailure.keychainTimedOut)
        let services = VoiceServices(credentials: credentials)
        await services.refreshNow()
        XCTAssertEqual(credentials.readCount, 1, "首家超时后同轮剩余服务商不应再发起底层读取")
        XCTAssertEqual(services.statuses[.minimax], .keychainTimedOut)
        XCTAssertEqual(services.statuses[.grok], .keychainTimedOut)
    }

    /// #157 审查建议 3：「钥匙串读取超时，请重试」要真能重试——显式刷新丢弃超时
    /// 缓存重新读取；授权被拒仍保留缓存，避免反复弹同一个授权框。
    func testExplicitRefreshReReadsTimedOutButKeepsDeniedCached() async throws {
        let timedOut = OnceFailingVoiceCredentials(SpeechSynthesisFailure.keychainTimedOut)
        let services = VoiceServices(credentials: timedOut)
        await services.refreshNow()
        XCTAssertEqual(services.statuses[.minimax], .keychainTimedOut)
        services.refresh()
        try await waitFor("显式刷新应重新读取超时的凭据") { timedOut.readCount > 1 }
        try await waitFor("重读成功后 minimax 应恢复可用") { services.statuses[.minimax] == .untested(keyless: false) }
        let denied = OnceFailingVoiceCredentials(SpeechSynthesisFailure.keychainDenied)
        let deniedServices = VoiceServices(credentials: denied)
        await deniedServices.refreshNow()
        XCTAssertEqual(denied.readCount, self.requiredProviders.count)
        deniedServices.refresh()
        await waitForReadsToSettle { denied.readCount }
        XCTAssertEqual(denied.readCount, self.requiredProviders.count, "被拒凭据保留缓存，显式刷新不得重读（避免反复弹授权框）")
    }

    private func waitFor(_ label: String, timeout: TimeInterval = 2, _ condition: @MainActor () -> Bool) async throws {
        let deadline = Date().addingTimeInterval(timeout)
        while !condition() {
            guard Date() < deadline else { XCTFail(label); return }
            try await Task.sleep(for: .milliseconds(10))
        }
    }

    private func waitForReadsToSettle(timeout: TimeInterval = 3, _ current: @MainActor () -> Int) async {
        var last = -1
        var changedAt = Date()
        let deadline = Date().addingTimeInterval(timeout)
        while Date() < deadline {
            let now = current()
            if now != last { last = now; changedAt = Date() }
            else if Date().timeIntervalSince(changedAt) > 0.15 { return }
            try? await Task.sleep(for: .milliseconds(25))
        }
    }
}

/// #237: the last passed test lives in the ledger, so a new `VoiceServices` (a relaunch) shows it.
@MainActor private final class MemoryLedger: ConnectionLedger {
    var dates: [VoiceProvider: Date] = [:]
    func verifiedAt(_ provider: VoiceProvider) -> Date? { dates[provider] }
    func setVerified(_ provider: VoiceProvider, at date: Date?) { dates[provider] = date }
}
private struct PassingSynth: SpeechSynthesizer {
    func synthesize(_ text: String, apiKey: String) async throws -> Data { Data([1]) }
}

extension VoiceServicesRefreshTests {
    func testPassedTestIsKeptForTheNextLaunchUntilTheKeyChanges() async throws {
        let credentials = MemoryVoiceCredentials()
        try credentials.save("grok-key", for: .grok)
        let ledger = MemoryLedger()
        let voice = VoiceProfile(voiceID: "eve", language: "ja-JP", provider: "grok")
        let first = VoiceServices(credentials: credentials, confirmEdge: { true }, makeSynthesizer: { _ in PassingSynth() })
        first.ledger = ledger
        _ = try await first.synthesize("测试", voice: voice, settings: VoiceProviderSettings())
        XCTAssertEqual(first.statuses[.grok], .verified(at: nil))
        XCTAssertNotNil(ledger.dates[.grok], "a passed request is the test and is recorded")

        let relaunched = VoiceServices(credentials: credentials, confirmEdge: { true }, makeSynthesizer: { _ in PassingSynth() })
        relaunched.ledger = ledger
        await relaunched.refreshNow()
        XCTAssertTrue(relaunched.statuses[.grok]?.text.hasPrefix("已连接 · 上次测试 ") == true, "the next launch shows the kept test, not 待测试: \(relaunched.statuses[.grok]?.text ?? "nil")")
        XCTAssertEqual(relaunched.statuses[.qwen], .unconfigured, "a provider without a key is unaffected")

        try await relaunched.save("new-grok-key", provider: .grok)
        XCTAssertEqual(relaunched.statuses[.grok], .untested(keyless: false), "a replaced key is untested")
        XCTAssertNil(ledger.dates[.grok])
    }
}
