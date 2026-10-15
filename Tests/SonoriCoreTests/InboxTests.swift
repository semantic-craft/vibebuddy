import XCTest
@testable import SonoriCore

@MainActor final class InboxTests: XCTestCase {
    func location() -> URL { FileManager.default.temporaryDirectory.appendingPathComponent("SonoriTests-\(UUID())/inbox.json") }
    func profile(_ id: String, scope: String = "account-a") -> AgentProfile {
        AgentProfile(id: AgentIdentity(source: "codex", accountScope: scope, stableAgentID: id), name: "同名", voice: VoiceProfile(voiceID: "voice-\(id)", language: "zh-CN"))
    }
    func report(_ profile: AgentProfile, text: String = "真实与示例需区分", nativeID: String = "turn") -> Report {
        Report(nativeID: nativeID, agent: profile.id, text: text, occurredAt: Date(timeIntervalSince1970: 1))
    }
    func testMarkAllReadPersistsBeyondHistoryPageWithoutChangingPlaybackOrContent() throws {
        let url = location()
        defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let store = try InboxStore(url: url)
        let first = profile("first"), second = profile("second", scope: "account-b")
        try store.save(first); try store.save(second)
        try store.update { state in
            state.reports = (0..<75).map { index in
                var item = report(index.isMultiple(of: 2) ? first : second, nativeID: "history-\(index)")
                item.receivedAt = item.occurredAt
                item.isRead = index == 0
                if index == 1 { item.playback = .failed; item.failure = "Fixture failure" }
                if index == 2 { item.playback = .played }
                return item
            }
        }
        try store.enqueue(store.snapshot.reports[3].id)
        var expected = store.snapshot
        for i in expected.reports.indices { expected.reports[i].isRead = true }
        let encoder = JSONEncoder(); encoder.outputFormatting = [.sortedKeys]
        try store.markAllRead()
        XCTAssertEqual(try encoder.encode(store.snapshot), try encoder.encode(expected), "Only read flags may change, including reports outside the recent 50")
        let reopened = try InboxStore(url: url)
        XCTAssertEqual(try encoder.encode(reopened.snapshot), try encoder.encode(expected))
        try reopened.markAllRead()
        XCTAssertEqual(try encoder.encode(reopened.snapshot), try encoder.encode(expected), "Repeated marking must be harmless")
        let fresh = report(second, nativeID: "after-mark-all")
        try reopened.receive(fresh, historical: true)
        XCTAssertFalse(try XCTUnwrap(reopened.snapshot.reports.last).isRead, "Future receipts remain unread")
    }

    func testMarkAllReadOnEmptyInboxDoesNotCreateAStore() throws {
        let url = location()
        let store = try InboxStore(url: url)
        try store.markAllRead()
        XCTAssertTrue(store.snapshot.reports.isEmpty)
        XCTAssertFalse(FileManager.default.fileExists(atPath: url.path))
    }

    func testIdentityRenameRestartAndImmutableQueue() throws {
        let url = location(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let store = try InboxStore(url: url)
        var first = profile("a"); let second = profile("b")
        try store.save(first); try store.save(second)
        try store.receive(report(first), historical: false); try store.receive(report(second), historical: false)
        first.name = "改名"; first.voice.voiceID = "new-voice"; try store.save(first)
        let restarted = try InboxStore(url: url)
        XCTAssertEqual(restarted.snapshot.agents.count, 2)
        XCTAssertEqual(restarted.snapshot.agents[0].name, "改名")
        XCTAssertEqual(restarted.snapshot.agents[0].voice.voiceID, "new-voice")
        XCTAssertEqual(restarted.snapshot.queue.map(\.voice.voiceID), ["voice-a", "voice-b"])
        XCTAssertTrue(restarted.snapshot.paused)
    }
    func testReadAndPlayedIndependentReplayUsesCurrentVoice() throws {
        let url = location(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let store = try InboxStore(url: url); var agent = profile("a"); try store.save(agent)
        let item = report(agent); try store.receive(item, historical: false)
        let job = try XCTUnwrap(store.snapshot.queue.first)
        try store.started(job); try store.finish(job, state: .played)
        XCTAssertFalse(store.snapshot.reports[0].isRead)
        agent.voice.voiceID = "replacement"; try store.save(agent)
        try store.markRead(item.id, true); try store.enqueue(item.id)
        XCTAssertEqual(store.snapshot.queue.first?.voice.voiceID, "replacement")
        XCTAssertTrue(store.snapshot.reports[0].isRead)
    }
    func testDuplicateConflictAndAccountIsolation() throws {
        let url = location(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let store = try InboxStore(url: url)
        let a = profile("a"); let b = profile("a", scope: "account-b")
        try store.save(a); try store.save(b)
        XCTAssertTrue(try store.receive(report(a), historical: false))
        XCTAssertFalse(try store.receive(report(a), historical: false))
        XCTAssertThrowsError(try store.receive(report(a, text: "conflicting retry"), historical: false))
        XCTAssertTrue(try store.receive(report(b), historical: false))
        XCTAssertEqual(store.snapshot.reports.count, 2); XCTAssertEqual(store.snapshot.queue.count, 2)
        let restarted = try InboxStore(url: url)
        XCTAssertFalse(try restarted.receive(report(a), historical: false))
    }
    func testHistoricalAndOverflowStayInInbox() throws {
        let url = location(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let store = try InboxStore(url: url); let agent = profile("a"); try store.save(agent)
        try store.receive(report(agent, nativeID: "old"), historical: true)
        for index in 0..<12 { try store.receive(report(agent, nativeID: "new-\(index)"), historical: false) }
        XCTAssertEqual(store.snapshot.reports.count, 13); XCTAssertEqual(store.snapshot.queue.count, 10)
        XCTAssertEqual(store.snapshot.reports.filter { $0.playback == .unplayed }.count, 3)
        XCTAssertThrowsError(try store.enqueue(store.snapshot.reports[0].id))
    }
    func testCrashRecoveryPreservesPendingWithoutStarting() throws {
        let url = location(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let store = try InboxStore(url: url); let agent = profile("a"); try store.save(agent)
        try store.receive(report(agent), historical: false)
        try store.update { $0.paused = false }
        try store.started(XCTUnwrap(store.snapshot.queue.first))
        let recovered = try InboxStore(url: url)
        XCTAssertTrue(recovered.snapshot.paused); XCTAssertEqual(recovered.snapshot.reports[0].playback, .queued)
        XCTAssertEqual(recovered.snapshot.queue.count, 1)
        XCTAssertFalse(recovered.snapshot.reports[0].isRead)
    }
    func testWriteFailureDoesNotAcknowledgeOrPublish() throws {
        let root = location().deletingLastPathComponent()
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        try Data("not-a-directory".utf8).write(to: root)
        XCTAssertThrowsError(try store.save(profile("a")))
        XCTAssertTrue(store.snapshot.agents.isEmpty)
    }
    func testCorruptionNeverOverwritten() throws {
        let url = location(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        let data = Data("broken-json".utf8); try data.write(to: url)
        XCTAssertThrowsError(try InboxStore(url: url))
        XCTAssertEqual(try Data(contentsOf: url), data)
    }
    func testQuietHoursAndGlobalAutomaticOnlyAffectNewEnqueues() throws {
        let url = location(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let store = try InboxStore(url: url); let agent = profile("a"); try store.save(agent)
        try store.update { $0.automatic = false }
        let item = report(agent); try store.receive(item, historical: false)
        XCTAssertTrue(store.snapshot.queue.isEmpty)
        try store.enqueue(item.id); XCTAssertEqual(store.snapshot.queue.count, 1)
        var state = InboxSnapshot(); state.quietHoursEnabled = true
        let date = Calendar.current.date(bySettingHour: 23, minute: 0, second: 0, of: .now)!
        XCTAssertTrue(state.isQuiet(at: date))
        XCTAssertFalse(state.isQuiet(at: Calendar.current.date(bySettingHour: 12, minute: 0, second: 0, of: date)!))
    }
    func testSecondWriterCannotAcquireSameStore() throws {
        let root = location().deletingLastPathComponent()
        defer { try? FileManager.default.removeItem(at: root) }
        var lease: StoreLease? = try StoreLease(directory: root)
        XCTAssertNotNil(lease)
        XCTAssertThrowsError(try StoreLease(directory: root))
        lease = nil
        XCTAssertNoThrow(try StoreLease(directory: root))
    }
    func testClearPendingPreservesCurrentAndReports() throws {
        let url = location(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let store = try InboxStore(url: url); let agent = profile("a"); try store.save(agent)
        for index in 0..<3 { try store.receive(report(agent, nativeID: "\(index)"), historical: false) }
        let job = try XCTUnwrap(store.snapshot.queue.first); try store.started(job)
        try store.removePending(except: job.id)
        XCTAssertEqual(store.snapshot.queue.count, 1); XCTAssertEqual(store.snapshot.reports.count, 3)
        XCTAssertEqual(store.snapshot.reports[0].playback, .playing)
        XCTAssertEqual(store.snapshot.reports[1].playback, .unplayed)
    }
}
