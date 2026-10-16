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
        XCTAssertEqual(services.statuses[.grok], "读取中…")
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
        XCTAssertEqual(denied.statuses[.grok], "需要钥匙串授权")
        XCTAssertFalse(denied.configured.contains(.grok))
        let timedOut = VoiceServices(credentials: FailingVoiceCredentials(SpeechSynthesisFailure.keychainTimedOut))
        await timedOut.refreshNow()
        XCTAssertEqual(timedOut.statuses[.grok], "钥匙串读取超时")
        let other = VoiceServices(credentials: FailingVoiceCredentials(SpeechSynthesisFailure.configuration))
        await other.refreshNow()
        XCTAssertEqual(other.statuses[.grok], "出错 · 无法读取钥匙串")
    }

    /// #156：SecItem 永不返回时，读取在预算内以超时失败结束，不挂住调用方。
    func testKeychainReadTimesOutWhenSecurityNeverAnswers() async throws {
        let store = KeychainVoiceCredentials(rawRead: { _ in
            Thread.sleep(forTimeInterval: 1.5)
            return "late-key"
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
        try services.save("new-key", provider: .grok)
        let key = await services.storedKey(.grok)
        XCTAssertEqual(key, "new-key")
        XCTAssertEqual(credentials.readCount, readsAfterRefresh, "save 后应读缓存而不是重读底层")
        try services.disconnect(.grok)
        let cleared = await services.storedKey(.grok)
        XCTAssertNil(cleared)
        await services.refreshNow()
        XCTAssertEqual(services.statuses[.grok], "未连接")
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
