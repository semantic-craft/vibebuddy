import XCTest
@testable import SonoriCore

/// A writer whose "disk" never answers until released, so tests can prove that
/// `update` returns without waiting for a commit (#136).
private final class BlockingWriter: InboxWriting, @unchecked Sendable {
    private let lock = NSLock()
    private var staged: InboxSnapshot?
    private let gate = DispatchSemaphore(value: 0)
    private let finished = DispatchSemaphore(value: 0)
    private(set) var submitCount = 0
    private var wroteOnMain = false

    var hasStagedSnapshot: Bool { lock.withLock { staged != nil } }
    var isWroteOnMain: Bool { lock.withLock { wroteOnMain } }

    func submit(_ snapshot: InboxSnapshot) {
        lock.withLock {
            staged = snapshot
            submitCount += 1
        }
        DispatchQueue.global().async { [self] in
            gate.wait() // simulates a very slow disk
            let snapshot = lock.withLock { () -> InboxSnapshot? in
                let value = staged; staged = nil; return value
            }
            if snapshot != nil { lock.withLock { wroteOnMain = Thread.isMainThread } }
            finished.signal()
        }
    }

    func commitNow() throws { lock.withLock { staged = nil } }

    func unblockAndWait() {
        gate.signal()
        _ = finished.wait(timeout: .now() + 10)
    }
}

@MainActor
final class InboxWriterTests: XCTestCase {
    private func folder() throws -> URL {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("Writer-\(UUID())")
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: false)
        return url
    }
    private func profile() -> AgentProfile {
        AgentProfile(id: .init(source: "codex", accountScope: "fixture", stableAgentID: "writer"), name: "Writer", voice: VoiceProfile(voiceID: "v", language: "zh-CN"))
    }

    /// Acceptance: with a blocked writer injected, `update` returns immediately,
    /// memory is published, and nothing reaches the disk until the writer runs.
    func testUpdateReturnsWhileInjectedWriterIsBlocked() throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let url = root.appendingPathComponent("inbox.json")
        let store = try InboxStore(url: url)
        let agent = profile()
        try store.save(agent)
        let report = Report(nativeID: "a", agent: agent.id, text: "one", occurredAt: .now)
        try store.receive(report, historical: true)

        let writer = BlockingWriter()
        store.persistDelay = 2
        store.writer = writer
        try store.markRead(report.id, true)
        XCTAssertEqual(writer.submitCount, 1)
        XCTAssertTrue(writer.hasStagedSnapshot)
        XCTAssertTrue(store.snapshot.reports.first?.isRead == true, "memory publishes without waiting for the writer")
        XCTAssertEqual(try InboxStore(url: url).snapshot.reports.first?.isRead, false, "nothing written while the writer is blocked")

        writer.unblockAndWait()
        XCTAssertFalse(writer.isWroteOnMain, "the writer's commit path never runs on the main thread")
    }

    /// Acceptance: the default writer encodes, hashes and writes off the MainActor.
    func testDefaultWriterCommitsOffTheMainActor() throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        try store.save(profile())
        let writer = try XCTUnwrap(store.writer as? BackgroundInboxWriter)
        XCTAssertFalse(writer.lastCommitRanOnMain)
    }

    /// Acceptance: an update that changes nothing produces an empty change set and
    /// no write at all ("empty change, no write" semantics preserved).
    func testEmptyChangeSetSkipsTheWriterAndDisk() throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let url = root.appendingPathComponent("inbox.json")
        let store = try InboxStore(url: url)
        try store.save(profile())
        // The first pass after a save materializes `retainsSession` on the profile
        // (existing update semantics); baselines start after it settles.
        _ = try store.update { _ in }
        let baselineCommits = store.commitCount, baselineBytes = store.writtenBytes
        let fileBefore = try Data(contentsOf: url)

        let noOp = try store.update { _ in }
        XCTAssertTrue(noOp.isEmpty)
        let churn = try store.update { $0.paused = $0.paused }
        XCTAssertTrue(churn.isEmpty)

        XCTAssertEqual(store.commitCount, baselineCommits)
        XCTAssertEqual(store.writtenBytes, baselineBytes)
        XCTAssertEqual(try Data(contentsOf: url), fileBefore)
    }

    func testChangeSetDescribesAddsChangesAndRemovals() throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let agent = profile()
        try store.save(agent)
        let report = Report(nativeID: "a", agent: agent.id, text: "one", occurredAt: .now)
        try store.receive(report, historical: true)

        let added = try store.update { $0.reports.append(Report(nativeID: "b", agent: agent.id, text: "two", occurredAt: .now)) }
        XCTAssertEqual(added.addedReports.count, 1)
        XCTAssertFalse(added.addedReports.contains(report.id))

        let marked = try store.update { $0.reports[0].isRead = true }
        XCTAssertEqual(marked.changedReports, [report.id])
        XCTAssertTrue(marked.changedBodies.isEmpty)

        let body = try store.update { $0.reports[0].text = "edited" }
        XCTAssertEqual(body.changedBodies, [report.id])

        let job = SpeechJob(report: report, profile: agent)
        let queued = try store.update { $0.queue.append(job) }
        XCTAssertEqual(queued.addedQueueJobs, [job.id])

        var renamed = agent; renamed.name = "Renamed"
        let agentChange = try store.update { $0.agents[0] = renamed }
        XCTAssertEqual(agentChange.changedAgents, [agent.id])

        let settings = try store.update { $0.automatic = false }
        XCTAssertTrue(settings.settingsChanged)

        let removal = try store.update { $0.reports.removeAll() }
        XCTAssertEqual(removal.removedReports.count, 2)
        XCTAssertTrue(removal.removedReports.contains(report.id))
    }

    /// Acceptance: a failed flush keeps the disk at the previous generation,
    /// records the failure, and a retry after the filesystem recovers persists
    /// the window instead of losing it.
    func testFlushFailureKeepsPreviousGenerationAndRecoversOnRetry() throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let url = root.appendingPathComponent("inbox.json")
        let store = try InboxStore(url: url)
        let agent = profile()
        try store.save(agent)
        let report = Report(nativeID: "a", agent: agent.id, text: "one", occurredAt: .now)
        try store.receive(report, historical: true)
        let committedManifest = try Data(contentsOf: url)

        store.persistDelay = 2
        try store.markRead(report.id, true)
        try FileManager.default.removeItem(at: url)
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: false)
        store.flush()
        XCTAssertNotNil(store.persistFailure)
        XCTAssertTrue(store.snapshot.reports.first?.isRead == true, "memory keeps the published window")
        try FileManager.default.removeItem(at: url)
        try committedManifest.write(to: url)
        XCTAssertEqual(try InboxStore(url: url).snapshot.reports.first?.isRead, false, "disk stayed at the previous generation")

        store.flush()
        XCTAssertNil(store.persistFailure)
        XCTAssertEqual(try InboxStore(url: url).snapshot.reports.first?.isRead, true, "the window is retried, not lost")
    }
}
