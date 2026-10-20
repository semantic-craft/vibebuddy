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
    func testSpeakersPersistWhileReportsAndQueueStayInMemory() throws {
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
        XCTAssertTrue(restarted.snapshot.reports.isEmpty, "reports are live only; nothing is kept across launches")
        XCTAssertTrue(restarted.snapshot.queue.isEmpty)
    }
    func testReplayUsesCurrentVoice() throws {
        let url = location(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let store = try InboxStore(url: url); var agent = profile("a"); try store.save(agent)
        let item = report(agent); try store.receive(item, historical: false)
        let job = try XCTUnwrap(store.snapshot.queue.first)
        try store.started(job); try store.finish(job, state: .played)
        agent.voice.voiceID = "replacement"; try store.save(agent)
        try store.enqueue(item.id)
        XCTAssertEqual(store.snapshot.queue.first?.voice.voiceID, "replacement")
    }
    func testReportTrimmedFromMemoryIsNeverReceivedAgain() throws {
        let url = location(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let store = try InboxStore(url: url); let agent = profile("a"); try store.save(agent)
        try store.update { $0.automatic = false }
        let base = Date(timeIntervalSince1970: 1_800_000_000)
        let reports = (0..<4).map { n in Report(nativeID: "turn-\(n)", agent: agent.id, text: "turn \(n)", occurredAt: base.addingTimeInterval(Double(n)), receivedAt: base.addingTimeInterval(Double(n))) }
        XCTAssertEqual(try store.receive(reports, historical: { _ in true }), 4)
        XCTAssertEqual(store.snapshot.reports.map(\.nativeID), ["turn-2", "turn-3"], "a session keeps its newest \(LiveRetention.reportsPerSession)")
        // The source tail is re-read: the trimmed turns come back as an otherwise live batch.
        try store.update { $0.automatic = true }
        XCTAssertEqual(try store.receive(reports, historical: { _ in false }), 0)
        XCTAssertTrue(store.snapshot.queue.isEmpty, "a trimmed report must not be spoken again")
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
        // A relaunch keeps no report: the first poll reads sources as history, so nothing is spoken twice.
        let restarted = try InboxStore(url: url)
        XCTAssertTrue(try restarted.receive(report(a), historical: true))
        XCTAssertTrue(restarted.snapshot.queue.isEmpty)
    }
    func testQueueCapsAtTenAndOverflowStaysOnlyWhileLive() throws {
        let url = location(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let store = try InboxStore(url: url); let agent = profile("a"); try store.save(agent)
        try store.receive(report(agent, nativeID: "old"), historical: true)
        for index in 0..<12 { try store.receive(report(agent, nativeID: "new-\(index)"), historical: false) }
        XCTAssertEqual(store.snapshot.queue.count, 10)
        // Queued reports are never trimmed; beyond them the session keeps only its newest two.
        XCTAssertEqual(store.snapshot.reports.count, 12)
        XCTAssertEqual(store.snapshot.reports.filter { $0.playback == .unplayed }.map(\.nativeID), ["new-10", "new-11"])
        XCTAssertThrowsError(try store.enqueue(store.snapshot.reports.last!.id)) { XCTAssertEqual($0 as? InboxFailure, .queueFull) }
    }
    func testRelaunchDropsPendingJobsAndNeverStartsPaused() throws {
        let url = location(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        XCTAssertFalse(InboxSnapshot().paused, "a fresh state listens; nothing should be held before the user ever pauses (#236)")
        let store = try InboxStore(url: url); let agent = profile("a"); try store.save(agent)
        try store.receive(report(agent), historical: false)
        try store.update { $0.paused = true }
        try store.started(XCTUnwrap(store.snapshot.queue.first))
        let recovered = try InboxStore(url: url)
        XCTAssertFalse(recovered.snapshot.paused, "a pause (or 停止全部) is for the current run only; a relaunch would otherwise hold every new report in silence (#236)")
        XCTAssertTrue(recovered.snapshot.queue.isEmpty, "an interrupted job is not replayed after a relaunch")
        try recovered.receive(report(agent, nativeID: "turn-2"), historical: false)
        XCTAssertEqual(recovered.snapshot.queue.count, 1, "the first report after a relaunch is queued for playback")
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

extension InboxTests {
    /// #237: a passed connection test survives a relaunch; a changed summary configuration voids its own.
    func testVerifiedConnectionsPersistAndSummaryChangeVoidsItsOwn() throws {
        let url = location(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let store = try InboxStore(url: url)
        let when = Date(timeIntervalSince1970: 1_760_000_000)
        try store.setConnectionVerified(InboxStore.voiceConnectionKey("grok"), at: when)
        try store.setConnectionVerified(InboxStore.summaryConnectionKey, at: when)
        let reopened = try InboxStore(url: url)
        XCTAssertEqual(reopened.connectionVerified(InboxStore.voiceConnectionKey("grok")), when, "the voice test is kept across launches")
        XCTAssertEqual(reopened.connectionVerified(InboxStore.summaryConnectionKey), when)
        var service = TextServiceSettings(); service.endpoint = "https://example.invalid/"; service.model = "m"
        try reopened.update { $0.textService = service }
        XCTAssertNil(reopened.connectionVerified(InboxStore.summaryConnectionKey), "a new summary configuration is untested")
        XCTAssertEqual(reopened.connectionVerified(InboxStore.voiceConnectionKey("grok")), when, "the voice test is untouched")
        try reopened.setConnectionVerified(InboxStore.voiceConnectionKey("grok"), at: nil)
        XCTAssertNil(try InboxStore(url: url).snapshot.verifiedConnections)
    }
}

extension InboxTests {
    /// #239: a session's `retainsSession` (0.7 import or a pre-#176 edit) kept it in the file forever; a relaunch releases it. Speakers keep theirs.
    func testRelaunchReleasesSessionPinsButNotSpeakerPins() throws {
        let url = location(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let store = try InboxStore(url: url)
        var session = profile("01a12cd9", scope: "local:fixture:codex-rollout"); session.retainsSession = true
        var speaker = AgentProfile(id: .platformSpeaker("codex"), name: "Codex", voice: store.defaultVoice); speaker.retainsSession = true; speaker.overridesDefaults = false
        try store.save(session); try store.save(speaker)
        let reopened = try InboxStore(url: url)
        XCTAssertNil(reopened.snapshot.agents.first { $0.id == session.id }?.retainsSession, "the session is no longer pinned to the file")
        XCTAssertEqual(reopened.snapshot.agents.first { $0.id == speaker.id }?.retainsSession, true, "a speaker keeps its pin")
        XCTAssertNil(try InboxStore(url: url).snapshot.agents.first { $0.id == session.id }?.retainsSession, "the release is written back, not redone on every launch")
    }
}
