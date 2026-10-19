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
    func commitInBackground(_ completion: @escaping @Sendable (String?) -> Void) {
        lock.withLock { staged = nil }
        completion(nil)
    }

    func unblockAndWait() {
        gate.signal()
        _ = finished.wait(timeout: .now() + 10)
    }
}

/// Writes through the store's real persistence, but every commit (waited or
/// background) first parks until `release()`, like a disk that stops answering.
/// The park is bounded so a regression fails the test instead of hanging it.
private final class GatedWriter: InboxWriting, @unchecked Sendable {
    private let inner: BackgroundInboxWriter
    private let condition = NSCondition()
    private var released = false
    private var started = 0, finished = 0
    var commitsStarted: Int { condition.withLock { started } }
    var commitsFinished: Int { condition.withLock { finished } }

    init(persistence: InboxPersistence) { inner = BackgroundInboxWriter(persistence: persistence) }

    func release() {
        condition.withLock { released = true; condition.broadcast() }
    }
    func submit(_ snapshot: InboxSnapshot) { inner.submit(snapshot) }
    func commitNow() throws { try gatedCommit() }
    func commitInBackground(_ completion: @escaping @Sendable (String?) -> Void) {
        DispatchQueue.global(qos: .utility).async { [self] in
            do { try gatedCommit(); completion(nil) } catch { completion("\(error)") }
        }
    }
    private func gatedCommit() throws {
        condition.lock()
        started += 1
        let deadline = Date().addingTimeInterval(2)
        while !released && condition.wait(until: deadline) {}
        condition.unlock()
        defer { condition.withLock { finished += 1 } }
        try inner.commitNow()
    }
}

@MainActor
final class InboxWriterTests: XCTestCase {
    /// Spins the main run loop (timers, main-queue blocks) until `done` or 5 s.
    private func spin(until done: () -> Bool) {
        let deadline = Date().addingTimeInterval(5)
        while !done() && Date() < deadline { RunLoop.main.run(until: Date().addingTimeInterval(0.01)) }
    }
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
        XCTAssertGreaterThan(store.commitCount, 0, "a commit actually ran, so the thread check is not vacuous")
        XCTAssertFalse(writer.lastCommitRanOnMain)
    }

    /// Review item 1 (#147): when the coalescing window elapses in cooperative
    /// mode, the commit runs on the writer queue and the main thread does not
    /// wait for it. Fails on the previous code, where the window called the
    /// waiting `flush()` and the main thread sat inside the blocked commit.
    func testCoalescingWindowCommitsWithoutBlockingTheMainThread() throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let url = root.appendingPathComponent("inbox.json")
        let store = try InboxStore(url: url)
        let agent = profile()
        try store.save(agent)
        let report = Report(nativeID: "a", agent: agent.id, text: "one", occurredAt: .now)
        try store.receive(report, historical: true)

        let writer = GatedWriter(persistence: store.persistence)
        store.writer = writer
        store.persistDelay = 0.05
        try store.markRead(report.id, true)

        spin { writer.commitsStarted > 0 }
        XCTAssertEqual(writer.commitsStarted, 1, "the coalescing window elapsed and handed the commit to the writer")
        XCTAssertEqual(writer.commitsFinished, 0, "the main thread regained control while the writer is still blocked")

        let begin = Date()
        let next = try store.update { $0.automatic = false }
        XCTAssertFalse(next.isEmpty)
        XCTAssertLessThan(Date().timeIntervalSince(begin), 0.5, "another update returns at once while the writer is blocked")
        RunLoop.main.run(until: Date().addingTimeInterval(0.2)) // the second window elapses too
        XCTAssertEqual(writer.commitsFinished, 0, "no commit completed before the writer was released")
        XCTAssertEqual(try InboxStore(url: url).snapshot.reports.first?.isRead, false, "disk is untouched while the writer is blocked")

        writer.release()
        spin {
            guard writer.commitsStarted == writer.commitsFinished,
                  let disk = try? InboxStore(url: url).snapshot else { return false }
            return disk.reports.first?.isRead == true && disk.automatic == false
        }
        let disk = try InboxStore(url: url).snapshot
        XCTAssertEqual(disk.reports.first?.isRead, true, "after release the disk reads back the latest state")
        XCTAssertEqual(disk.automatic, false, "including the update made while the writer was blocked")
        XCTAssertNil(store.persistFailure)
    }

    /// A hook receipt is acknowledged only after it reaches disk, but the main thread
    /// keeps running while the writer commits it (it used to wait inside `flush`).
    func testHookReceiptWaitsForDiskWithoutBlockingTheMainThread() throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let url = root.appendingPathComponent("inbox.json")
        let store = try InboxStore(url: url)
        let writer = GatedWriter(persistence: store.persistence)
        store.writer = writer
        store.persistDelay = 0.05
        let fields: [String: Any] = ["hook_event_name": "Stop", "session_id": "synthetic-session", "turn_id": "turn-one",
                                     "last_assistant_message": "Synthetic completion", "timestamp": "2026-10-14T00:00:00Z"]
        let completion = try XCTUnwrap(HookPayload.decode(JSONSerialization.data(withJSONObject: fields), agent: "codex"))
        let roots = SourceRoots(home: URL(fileURLWithPath: "/fixture"), localScope: "local:fixture")
        final class Outcome { var inserted: Bool? }
        let outcome = Outcome()
        Task { @MainActor in outcome.inserted = (try? await HookIngest.receive(completion, in: store, roots: roots, silent: true)).map { $0.count > 0 } }

        spin { writer.commitsStarted > 0 }
        XCTAssertEqual(writer.commitsFinished, 0, "the main thread regained control while the receipt's commit is blocked")
        XCTAssertNil(outcome.inserted, "the receipt is not acknowledged before its commit")

        writer.release()
        spin { outcome.inserted != nil }
        XCTAssertEqual(outcome.inserted, true)
        XCTAssertEqual(try InboxStore(url: url).snapshot.reports.count, 1, "acknowledged only once on disk")
    }

    /// A background window commit that fails reports back on the main thread via
    /// `persistFailure`; the disk keeps the previous generation and a later
    /// flush persists the window instead of losing it.
    func testCoalescingWindowFailureIsReportedOnTheMainThread() throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let url = root.appendingPathComponent("inbox.json")
        let store = try InboxStore(url: url)
        let agent = profile()
        try store.save(agent)
        let report = Report(nativeID: "a", agent: agent.id, text: "one", occurredAt: .now)
        try store.receive(report, historical: true)
        let committedManifest = try Data(contentsOf: url)
        let commits = store.commitCount

        try FileManager.default.removeItem(at: url)
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: false)
        store.persistDelay = 0.05
        try store.markRead(report.id, true)
        spin { store.persistFailure != nil }
        XCTAssertNotNil(store.persistFailure, "the writer's failure came back to the main thread")
        XCTAssertEqual(store.commitCount, commits, "the failed window is not counted as a commit")
        XCTAssertTrue(store.snapshot.reports.first?.isRead == true, "memory keeps the published window")

        try FileManager.default.removeItem(at: url)
        try committedManifest.write(to: url)
        XCTAssertEqual(try InboxStore(url: url).snapshot.reports.first?.isRead, false, "disk stayed at the previous generation")
        store.flush()
        XCTAssertNil(store.persistFailure)
        XCTAssertEqual(try InboxStore(url: url).snapshot.reports.first?.isRead, true, "the window is retried, not lost")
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
