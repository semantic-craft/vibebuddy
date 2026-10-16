import XCTest
import SonoriCore
@testable import SonoriApp

/// #157 审查：可控阻塞的文本凭据原始读取。挂起用信号量占住工作线程——对应真实
/// SecItemCopyMatching 等一个永不上屏的 SecurityAgent 对话框（#156）。
private final class BlockedRawTextRead: @unchecked Sendable {
    private let lock = NSLock()
    private var entered = 0
    private let gate = DispatchSemaphore(value: 0)
    private var released = false
    var isBlocked: Bool { lock.withLock { entered > 0 } }
    func read(_ id: UUID) -> String? {
        lock.withLock { entered += 1 }
        let shouldPark = lock.withLock { !released }
        if shouldPark { gate.wait() }
        return "blocked-text-key"
    }
    func release() {
        lock.withLock { released = true }
        gate.signal()
    }
}

@MainActor final class TextCredentialsReadTests: XCTestCase {
    private let fixtureID = UUID(uuidString: "1E0B7A58-1D64-4F3E-9A2C-51A4E3D9F001")!

    /// #156 同类冻结（#157 审查必须修 2）：原始读取挂住时，`read` 的调用方不被主线程
    /// 同步阻塞。测试体运行在 MainActor 上：能带着「读取仍挂起」的状态走到断言行，
    /// 就证明主线程没有被同步 SecItem 读取占住。
    func testReadReturnsWhileTheRawKeychainReadIsStillBlocked() async throws {
        let raw = BlockedRawTextRead()
        let credentials = TextServiceCredentials(inMemory: false, rawRead: { raw.read($0) })
        let readTask = Task { try await credentials.read(fixtureID) }
        try await waitFor("原始读取应挂起，且挂起期间本测试（MainActor）仍能推进") { raw.isBlocked }
        raw.release()
        let key = try await readTask.value
        XCTAssertEqual(key, "blocked-text-key")
    }

    /// 预算内原始读取不返回时，`read` 以 keychainTimedOut 失败，给出可读错误而不是卡住。
    func testReadTimesOutWithReadableFailureWhenSecurityNeverAnswers() async throws {
        let credentials = TextServiceCredentials(inMemory: false, rawRead: { _ in
            Thread.sleep(forTimeInterval: 1.5)
            return "late-key"
        }, readTimeout: 0.2)
        let started = Date()
        do {
            _ = try await credentials.read(fixtureID)
            XCTFail("挂起的原始读取应当超时失败")
        } catch {
            XCTAssertEqual(error as? TextProcessingFailure, .keychainTimedOut)
        }
        XCTAssertLessThan(Date().timeIntervalSince(started), 1)
    }

    private func waitFor(_ label: String, timeout: TimeInterval = 2, _ condition: () -> Bool) async throws {
        let deadline = Date().addingTimeInterval(timeout)
        while !condition() {
            guard Date() < deadline else { XCTFail(label); return }
            try await Task.sleep(for: .milliseconds(10))
        }
    }
}
