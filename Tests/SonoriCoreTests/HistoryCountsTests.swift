import XCTest
@testable import SonoriCore

private final class CountsGate: @unchecked Sendable {
    let semaphore = DispatchSemaphore(value: 0)
    private let lock = NSLock()
    private var entered = false
    private var finished = false
    var started: Bool { lock.withLock { entered } }
    var pending: Bool { lock.withLock { entered && !finished } }
    func block() {
        lock.withLock { entered = true }
        _ = semaphore.wait(timeout: .now() + 1)
        lock.withLock { finished = true }
    }
}

@MainActor final class HistoryCountsTests: XCTestCase {
    func testCountsWaitForWriterWithoutBlockingMainActor() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("Counts-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"), database: root.appendingPathComponent("inbox.sqlite"))
        let writer = try XCTUnwrap(store.database), gate = CountsGate()
        writer.perform(draining: false, { _ in gate.block() }) { _ in }
        let end = Date().addingTimeInterval(2)
        while !gate.started, Date() < end { try await Task.sleep(for: .milliseconds(5)) }
        let task = Task { try await store.historyCounts() }
        try await Task.sleep(for: .milliseconds(30))
        XCTAssertTrue(gate.pending, "a queued database read must not occupy MainActor")
        gate.semaphore.signal()
        let counts = try await task.value
        XCTAssertEqual(counts.total, 0)
    }

    func testCountsIncludePendingEvictionAndReplayWithoutFlushingCoalescedWrites() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("CountsPending-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"), database: root.appendingPathComponent("inbox.sqlite"))
        store.isPinned = { _ in false }
        store.persistDelay = 60
        let now = Date.now, identity = AgentIdentity(source: "fixture", accountScope: "test", stableAgentID: "one")
        let reports = (0..<2001).map { Report(nativeID: "\($0)", agent: identity, text: "fixture", occurredAt: now, receivedAt: now.addingTimeInterval(-Double($0))) }
        try store.update { $0.reports = reports }
        let commits = store.commitCount
        let counts = try await store.historyCounts()
        XCTAssertEqual(counts, InboxHistoryCounts(hot: 2000, cold: 1, unread: 2001))
        XCTAssertEqual(store.commitCount, commits, "displaying counts must preserve the write coalescing window")
        store.flush()
        try store.enqueue(reports[2000])
        let afterReplay = store.commitCount
        let replayed = try await store.historyCounts()
        XCTAssertEqual(replayed.total, 2001, "replayed cold row must not be counted twice")
        XCTAssertEqual(replayed.unread, 2001)
        XCTAssertEqual(store.commitCount, afterReplay)
        store.flush()
        let persisted = try await store.historyCounts()
        XCTAssertEqual(replayed, persisted)
    }

    func testJSONFallbackCountsUnreadWithoutDatabase() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("CountsJSON-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let identity = AgentIdentity(source: "fixture", accountScope: "test", stableAgentID: "one")
        try store.update { $0.reports = [Report(nativeID: "one", agent: identity, text: "fixture", occurredAt: .now)] }
        let counts = try await store.historyCounts()
        XCTAssertEqual(counts, InboxHistoryCounts(hot: 1, cold: 0, unread: 1))
    }
}
