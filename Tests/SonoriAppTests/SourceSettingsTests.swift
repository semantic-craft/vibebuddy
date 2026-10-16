import XCTest
import SonoriCore
@testable import SonoriApp

private final class ReadCounter: @unchecked Sendable {
    private let lock = NSLock()
    private var value = 0
    var count: Int { lock.lock(); defer { lock.unlock() }; return value }
    func record() { lock.lock(); value += 1; lock.unlock() }
}

@MainActor final class SourceSettingsTests: XCTestCase {
    func setup() throws -> (URL, SourceRoots, InboxStore) {
        let home = FileManager.default.temporaryDirectory.appendingPathComponent("SourceSettings-\(UUID())")
        try FileManager.default.createDirectory(at: home, withIntermediateDirectories: true)
        let store = try InboxStore(url: home.appendingPathComponent("inbox.json"))
        // These regressions exercise the retained manual-confirmation mode.
        try store.update { state in
            var prefs = SourcePreferences(); prefs.autoReceive = ["codex": false, "cursor": false, "antigravity": false]
            state.sourcePreferences = prefs
        }
        return (home, SourceRoots(home: home, localScope: "fixture"), store)
    }
    func codex(_ file: URL, session: String = "session", turns: [String]) throws {
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        var text = "{\"type\":\"session_meta\",\"payload\":{\"id\":\"\(session)\"}}\n"
        for turn in turns {
            for event in ["task_started", "task_complete"] {
                let row: [String: Any] = ["type": "event_msg", "timestamp": "2026-10-12T00:00:00Z", "payload": ["type": event, "turn_id": turn, "last_agent_message": "Synthetic \(turn)"]]
                text += String(decoding: try JSONSerialization.data(withJSONObject: row), as: UTF8.self) + "\n"
            }
        }
        try Data(text.utf8).write(to: file)
    }
    func testDisableAndReenableDuringRestartBaselineKeepsNextReceiptSilent() async throws {
        let (home, roots, store) = try setup(); defer { try? FileManager.default.removeItem(at: home) }
        let file = roots.directory(.codex).appendingPathComponent("session.jsonl")
        try codex(file, turns: ["old"])
        let initial = FileSourceMonitor(store: store, sourceRoots: roots)
        await initial.attach(file)
        try FileManager.default.setAttributes([.modificationDate: Date().addingTimeInterval(-120)], ofItemAtPath: file.path)
        let reopened = try InboxStore(url: home.appendingPathComponent("inbox.json"))
        let entered = expectation(description: "restart fingerprint started")
        let gate = DispatchSemaphore(value: 0); defer { gate.signal() }
        let fingerprints = ReadCounter()
        let model = FileSourceMonitor(store: reopened, sourceRoots: roots,
            sourceFingerprint: { connection in
                let stamp = SourceReader.fingerprint(connection)
                fingerprints.record()
                if fingerprints.count == 1 { entered.fulfill(); _ = gate.wait(timeout: .now() + 5) }
                return stamp
            })
        let polling = Task { await model.poll() }
        await fulfillment(of: [entered], timeout: 2)
        model.setSourceEnabled(.codex, false)
        try codex(file, turns: ["old", "while-disabled"])
        model.setSourceEnabled(.codex, true)
        gate.signal(); await polling.value
        await model.poll()
        XCTAssertEqual(reopened.snapshot.reports.count, 2)
        XCTAssertTrue(reopened.snapshot.queue.isEmpty, "A stale restart baseline must not turn disabled-period reports into live speech")
        XCTAssertEqual(reopened.snapshot.reports.last?.isLiveReceipt, false)
    }

    func testDisablingSourceStopsRemainingBatchedFingerprints() async throws {
        let (home, roots, store) = try setup(); defer { try? FileManager.default.removeItem(at: home) }
        let connections = ["first", "second"].map {
            SourceConnection(path: home.appendingPathComponent($0).path, scope: "fixture", sessionID: $0, source: "codex")
        }
        try store.update { $0.connections = connections }
        let entered = expectation(description: "batched fingerprint started")
        let gate = DispatchSemaphore(value: 0); defer { gate.signal() }
        let fingerprints = ReadCounter()
        let monitor = FileSourceMonitor(store: store, sourceRoots: roots,
            sourceRead: { connection, _ in CodexBatch(identity: connection.identity, reports: []) },
            sourceFingerprint: { _ in
                fingerprints.record()
                if fingerprints.count == 3 { entered.fulfill(); _ = gate.wait(timeout: .now() + 5) }
                return "fixed"
            })
        let now = Date()
        await monitor.poll(now: now)
        XCTAssertEqual(fingerprints.count, 2)
        let polling = Task { await monitor.poll(now: now.addingTimeInterval(60)) }
        await fulfillment(of: [entered], timeout: 2)
        monitor.setSourceEnabled(.codex, false)
        gate.signal(); await polling.value
        XCTAssertEqual(fingerprints.count, 3, "Stopping reception must also stop the remaining metadata reads")
        XCTAssertTrue(store.snapshot.reports.isEmpty)
    }

    func testTransientReadFailurePreservesLiveBaseline() async throws {
        let (home, roots, store) = try setup(); defer { try? FileManager.default.removeItem(at: home) }
        let file = roots.directory(.codex).appendingPathComponent("session.jsonl")
        try codex(file, turns: ["old"])
        let model = FileSourceMonitor(store: store, sourceRoots: roots)
        await model.attach(file)
        await model.poll()
        try Data("partial\n".utf8).write(to: file)
        await model.poll()
        try codex(file, turns: ["old", "live"])
        await model.poll()
        XCTAssertEqual(store.snapshot.reports.count, 2)
        XCTAssertEqual(store.snapshot.queue.map(\.reportID), [store.snapshot.reports[1].id])
        XCTAssertEqual(store.snapshot.reports[1].isLiveReceipt, true)
    }
    func testDiscoveryNeedsConfirmationThenDisablingStopsAllReadsAndRestoresQuietly() async throws {
        let (home, roots, store) = try setup(); defer { try? FileManager.default.removeItem(at: home) }
        let file = roots.directory(.codex).appendingPathComponent("session.jsonl")
        try codex(file, turns: ["old"])
        let counter = ReadCounter()
        let model = FileSourceMonitor(store: store, sourceRoots: roots,
            sourceRead: { counter.record(); return try SourceReader.read($0, now: $1) }, sourceFingerprint: { counter.record(); return SourceReader.fingerprint($0) })
        model.setAutomaticDiscovery(true); await model.refreshCandidates(); await model.poll()
        XCTAssertEqual(model.candidates.count, 1)
        XCTAssertTrue(store.snapshot.connections.isEmpty); XCTAssertTrue(store.snapshot.reports.isEmpty); XCTAssertEqual(counter.count, 0)
        await model.confirmCandidates(Set(model.candidates.map(\.identity))); await model.poll()
        XCTAssertEqual(store.snapshot.reports.count, 1); XCTAssertTrue(store.snapshot.queue.isEmpty)
        let profile = try XCTUnwrap(store.snapshot.agents.first)
        XCTAssertTrue(model.isConnected(profile))
        model.setSourceEnabled(.codex, false)
        let reads = counter.count
        try codex(file, turns: ["old", "while-disabled"])
        await model.poll(); await model.refreshCandidates()
        XCTAssertEqual(counter.count, reads); XCTAssertFalse(model.isConnected(profile))
        XCTAssertEqual(store.snapshot.reports.count, 1)
        model.setSourceEnabled(.codex, true); await model.poll()
        XCTAssertEqual(store.snapshot.reports.count, 2); XCTAssertTrue(store.snapshot.queue.isEmpty)
        model.setAutomaticDiscovery(false)
        try codex(file, turns: ["old", "while-disabled", "live"]); await model.poll()
        XCTAssertEqual(store.snapshot.queue.count, 1, "Discovery off must not disable approved connections")
        let connection = try XCTUnwrap(store.snapshot.connections.first)
        model.disconnect(connection); let disconnectedReads = counter.count
        await model.poll()
        XCTAssertEqual(counter.count, disconnectedReads); XCTAssertFalse(model.isConnected(profile))
        let restored = try InboxStore(url: home.appendingPathComponent("inbox.json"))
        XCTAssertFalse(restored.snapshot.sourcePreferences?.automaticDiscovery ?? true)
    }
    func testSameIdentityRotationPreservesVoiceButNewSessionNeedsApproval() async throws {
        let (home, roots, store) = try setup(); defer { try? FileManager.default.removeItem(at: home) }
        let old = roots.directory(.codex).appendingPathComponent("old.jsonl")
        try codex(old, turns: ["old"])
        let model = FileSourceMonitor(store: store, sourceRoots: roots)
        await model.attach(old); await model.poll()
        var profile = try XCTUnwrap(store.snapshot.agents.first); profile.name = "User nickname"; try store.save(profile)
        let newer = roots.directory(.codex).appendingPathComponent("newer.jsonl")
        try codex(newer, turns: ["old", "rotated"])
        try FileManager.default.setAttributes([.modificationDate: Date(timeIntervalSince1970: 1)], ofItemAtPath: old.path)
        let unapproved = roots.directory(.codex).appendingPathComponent("other.jsonl")
        try codex(unapproved, session: "other-session", turns: ["other"])
        model.setAutomaticDiscovery(true); await model.refreshCandidates(); await model.poll()
        XCTAssertEqual(store.snapshot.connections.map { URL(fileURLWithPath: $0.path).resolvingSymlinksInPath() }, [newer.resolvingSymlinksInPath()])
        XCTAssertEqual(store.snapshot.agents.map(\.name), ["User nickname"])
        XCTAssertEqual(store.snapshot.reports.count, 2); XCTAssertTrue(store.snapshot.queue.isEmpty)
    }
    func testCursorInitialUnsettledCompletionIsSilentAndLaterCompletionIsLive() async throws {
        let (home, roots, store) = try setup(); defer { try? FileManager.default.removeItem(at: home) }
        let id = UUID().uuidString
        let file = roots.directory(.cursor).appendingPathComponent("workspace/agent-transcripts/\(id)/\(id).jsonl")
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        let first = Data("{\"role\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"first fixture\"}]}}".utf8)
        try first.write(to: file)
        let time = Date()
        try FileManager.default.setAttributes([.modificationDate: time], ofItemAtPath: file.path)
        let model = FileSourceMonitor(store: store, sourceRoots: roots)
        await model.attach(file, source: "cursor", now: time)
        for second in stride(from: 0, through: 30, by: 3) { await model.poll(now: time.addingTimeInterval(Double(second))) }
        XCTAssertEqual(store.snapshot.reports.count, 1); XCTAssertTrue(store.snapshot.queue.isEmpty)
        let next = first + Data("\n{\"role\":\"user\",\"message\":{\"content\":[]}}\n{\"role\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"next fixture\"}]}}".utf8)
        try next.write(to: file)
        try FileManager.default.setAttributes([.modificationDate: time.addingTimeInterval(31)], ofItemAtPath: file.path)
        for second in stride(from: 33, through: 63, by: 3) { await model.poll(now: time.addingTimeInterval(Double(second))) }
        XCTAssertEqual(store.snapshot.reports.count, 2); XCTAssertEqual(store.snapshot.queue.count, 1)
        XCTAssertEqual(try Data(contentsOf: file), next)
    }
    func testCursorUnknownTimeQuietTenMinutesIsWarmAndStillReceivesLive() async throws {
        let (home, roots, store) = try setup(); defer { try? FileManager.default.removeItem(at: home) }
        let id = UUID().uuidString
        let file = roots.directory(.cursor).appendingPathComponent("workspace/agent-transcripts/\(id)/\(id).jsonl")
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        func turn(_ text: String) -> Data {
            Data("{\"role\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"\(text)\"}]}}\n{\"type\":\"turn_ended\"}\n".utf8)
        }
        let first = turn("first fixture")
        try first.write(to: file)
        let time = Date()
        let monitor = FileSourceMonitor(store: store, sourceRoots: roots)
        await monitor.attach(file, source: "cursor", now: time)
        XCTAssertEqual(store.snapshot.reports.first?.sourceTimeUnknown, true)
        // Keep the app polling normally; a single large time jump would instead test offline recovery.
        for second in stride(from: 0, through: 603, by: 3) {
            await monitor.poll(now: time.addingTimeInterval(Double(second)))
        }
        // Ten quiet minutes is the warm tier (#140): checked every 15 s, so a new completion
        // arrives within one warm interval and is still a live receipt, not offline recovery.
        try (first + turn("second fixture")).write(to: file)
        for second in stride(from: 606, through: 621, by: 3) {
            await monitor.poll(now: time.addingTimeInterval(Double(second)))
        }
        XCTAssertEqual(store.snapshot.reports.count, 2)
        XCTAssertEqual(store.snapshot.queue.count, 1)
        XCTAssertEqual(store.snapshot.reports.last?.isLiveReceipt, true)
    }
    /// #140: a connection quiet for over 24 h that discovery lists stops reading fingerprints;
    /// when discovery sees its file change it is polled again and only the new turn is live.
    func testDormantConnectionReadsNoFingerprintsUntilDiscoverySeesItChange() async throws {
        let (home, roots, store) = try setup(); defer { try? FileManager.default.removeItem(at: home) }
        let file = roots.directory(.codex).appendingPathComponent("session.jsonl")
        try codex(file, turns: ["old"])
        let fingerprints = ReadCounter()
        let model = FileSourceMonitor(store: store, sourceRoots: roots,
            sourceFingerprint: { connection in fingerprints.record(); return SourceReader.fingerprint(connection) })
        await model.attach(file)
        model.setAutomaticDiscovery(true)
        try FileManager.default.setAttributes([.modificationDate: Date().addingTimeInterval(-2 * 24 * 60 * 60)], ofItemAtPath: file.path)
        await model.refreshCandidates()
        await model.poll()
        XCTAssertEqual(store.snapshot.reports.count, 1)
        let baseline = fingerprints.count
        await model.poll(); await model.poll()
        XCTAssertEqual(fingerprints.count, baseline, "A dormant connection must not be fingerprinted")

        try codex(file, turns: ["old", "live"])
        await model.poll()
        XCTAssertEqual(store.snapshot.reports.count, 1, "Only discovery brings a dormant connection back")
        await model.refreshCandidates()
        await model.poll()
        XCTAssertEqual(store.snapshot.reports.count, 2)
        XCTAssertEqual(store.snapshot.queue.map(\.text), ["Synthetic live"], "The new turn is live; history is not replayed")
        XCTAssertEqual(store.snapshot.reports.last?.isLiveReceipt, true)
    }
    /// #140: the loop sleeps until the earliest check while everything is quiet, and returns to
    /// a 3 s cadence as soon as one connection changes.
    func testLoopWaitsForEarliestCheckAndReturnsToThreeSecondsOnChange() async throws {
        let (home, roots, store) = try setup(); defer { try? FileManager.default.removeItem(at: home) }
        let quiet = home.appendingPathComponent("quiet.jsonl"), busy = home.appendingPathComponent("busy.jsonl")
        for url in [quiet, busy] {
            try Data("synthetic-only\n".utf8).write(to: url)
            try FileManager.default.setAttributes([.modificationDate: Date().addingTimeInterval(-3_600)], ofItemAtPath: url.path)
        }
        try store.update { state in
            state.connections = [quiet, busy].map { SourceConnection(path: $0.path, scope: "fixture", sessionID: $0.lastPathComponent, source: "codex") }
        }
        let model = FileSourceMonitor(store: store, sourceRoots: roots,
            sourceRead: { connection, _ in CodexBatch(identity: connection.identity, reports: []) })
        let time = Date()
        await model.poll(now: time)
        XCTAssertGreaterThanOrEqual(model.nextPollDelay(now: time), 54, "Idle connections are next due in a minute, not 3 s")
        try Data("synthetic-only\nappended\n".utf8).write(to: busy)
        await model.poll(now: time.addingTimeInterval(60))
        XCTAssertLessThanOrEqual(model.nextPollDelay(now: time.addingTimeInterval(60)), 3)
    }
    func testConfirmingGrokPinsAccountAcrossRestartAndCacheReplacement() async throws {
        let (home, roots, store) = try setup(); defer { try? FileManager.default.removeItem(at: home) }
        let directory = roots.directory(.grok)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        func encode(_ text: String) -> String {
            let alphabet = Array("ABCDEFGHIJKLMNOPQRSTUVWXYZ234567")
            var result = "", bits = 0, buffer = 0
            for byte in text.utf8 {
                buffer = (buffer << 8) | Int(byte); bits += 8
                while bits >= 5 { bits -= 5; result.append(alphabet[(buffer >> bits) & 31]); buffer &= (1 << bits) - 1 }
            }
            if bits > 0 { result.append(alphabet[(buffer << (5 - bits)) & 31]) }
            return result
        }
        func account(_ name: String) throws -> URL {
            let prefix = "sand.client.slice.account.\(name)"
            let roster = directory.appendingPathComponent(encode(prefix + ".roster.last-roster") + ".blob")
            let file = directory.appendingPathComponent(encode(prefix + ".transcript.replicas.bot") + ".blob")
            try JSONSerialization.data(withJSONObject: ["value": ["rows": [["id": "bot", "name": "Same nickname", "isGroup": false]]]]).write(to: roster)
            try JSONSerialization.data(withJSONObject: ["value": ["entries": []]]).write(to: file)
            return file
        }
        let first = try account("first")
        let model = FileSourceMonitor(store: store, sourceRoots: roots)
        model.setAutomaticDiscovery(true); await model.refreshCandidates()
        let candidate = try XCTUnwrap(model.candidates.first)
        await model.confirmCandidates([candidate.id])
        XCTAssertEqual(store.snapshot.sourcePreferences?.grokScope, candidate.identity.accountScope)
        try FileManager.default.removeItem(at: first)
        let other = try account("other")
        let restored = try InboxStore(url: home.appendingPathComponent("inbox.json"))
        let restarted = FileSourceMonitor(store: restored, sourceRoots: roots)
        await restarted.refreshCandidates()
        XCTAssertEqual(restarted.candidates.map(\.id), [candidate.id])
        // The confirmed account's roster can offer an absent transcript without changing scope.
        await restarted.confirmCandidates([candidate.id])
        XCTAssertEqual(restored.snapshot.connections.count, 1)
        try Data("malformed foreign transcript must not be parsed".utf8).write(to: other)
        await restarted.attach(other, source: "grok-bot-cache")
        XCTAssertTrue(restarted.notice.contains("身份已变化"), "Reject foreign scope before parsing foreign data")
        XCTAssertEqual(restored.snapshot.connections.count, 1)
        XCTAssertEqual(restored.snapshot.agents.map(\.id), [candidate.id])
        XCTAssertEqual(restored.snapshot.sourcePreferences?.grokScope, candidate.identity.accountScope)
        // A transcript may arrive only after confirming a roster-only bot; first intake stays silent.
        try JSONSerialization.data(withJSONObject: ["value": ["entries": [["id": "late", "kind": "send-message", "author": ["id": "bot"], "timestampMs": 1_700_000_000_000, "message": ["type": "text", "content": "late fixture"]]]]]).write(to: first)
        await restarted.poll()
        XCTAssertEqual(restored.snapshot.reports.map(\.text), ["late fixture"])
        XCTAssertTrue(restored.snapshot.queue.isEmpty)
    }

    func testDisableDuringReadDiscardsResultAndDoesNotReadAgain() async throws {
        let (home, roots, store) = try setup(); defer { try? FileManager.default.removeItem(at: home) }
        let file = roots.directory(.codex).appendingPathComponent("session.jsonl")
        try codex(file, turns: ["old"])
        let entered = expectation(description: "read started")
        let gate = DispatchSemaphore(value: 0)
        let counter = ReadCounter()
        let model = FileSourceMonitor(store: store, sourceRoots: roots, sourceRead: { connection, now in
            counter.record(); entered.fulfill(); _ = gate.wait(timeout: .now() + 5)
            return try SourceReader.read(connection, now: now)
        })
        await model.attach(file)
        try codex(file, turns: ["old", "in-flight"])
        let polling = Task { await model.poll() }
        await fulfillment(of: [entered], timeout: 2)
        model.setSourceEnabled(.codex, false); gate.signal(); await polling.value
        XCTAssertEqual(store.snapshot.reports.count, 1)
        await model.poll(); XCTAssertEqual(counter.count, 1)
        XCTAssertEqual(model.connectionState(try XCTUnwrap(store.snapshot.connections.first)), .disabled)
    }
    func testDisconnectLaterConnectionDuringEarlierReadStopsItsIO() async throws {
        let (home, roots, store) = try setup(); defer { try? FileManager.default.removeItem(at: home) }
        let first = roots.directory(.codex).appendingPathComponent("first.jsonl")
        let second = roots.directory(.codex).appendingPathComponent("second.jsonl")
        try codex(first, session: "first", turns: ["old"])
        try codex(second, session: "second", turns: ["old"])
        let entered = expectation(description: "first read started")
        let gate = DispatchSemaphore(value: 0)
        let laterReads = ReadCounter()
        let model = FileSourceMonitor(store: store, sourceRoots: roots,
            sourceRead: { connection, now in
                if connection.sessionID == "first" { entered.fulfill(); _ = gate.wait(timeout: .now() + 5) }
                else { laterReads.record() }
                return try SourceReader.read(connection, now: now)
            }, sourceFingerprint: { connection in
                if connection.sessionID == "second" { laterReads.record() }
                return SourceReader.fingerprint(connection)
            })
        await model.attach(first); await model.attach(second)
        let secondConnection = try XCTUnwrap(store.snapshot.connections.last)
        let polling = Task { await model.poll() }
        await fulfillment(of: [entered], timeout: 2)
        model.disconnect(secondConnection); gate.signal(); await polling.value
        XCTAssertEqual(laterReads.count, 0, "Disconnected later entries must not even be fingerprinted")
    }

    func testDisableDuringFingerprintDoesNotStartBodyRead() async throws {
        let (home, roots, store) = try setup(); defer { try? FileManager.default.removeItem(at: home) }
        let file = roots.directory(.codex).appendingPathComponent("session.jsonl")
        try codex(file, turns: ["old"])
        let entered = expectation(description: "fingerprint started")
        let gate = DispatchSemaphore(value: 0)
        let reads = ReadCounter()
        let model = FileSourceMonitor(store: store, sourceRoots: roots,
            sourceRead: { connection, now in reads.record(); return try SourceReader.read(connection, now: now) },
            sourceFingerprint: { connection in entered.fulfill(); _ = gate.wait(timeout: .now() + 5); return SourceReader.fingerprint(connection) })
        await model.attach(file)
        let polling = Task { await model.poll() }
        await fulfillment(of: [entered], timeout: 2)
        model.setSourceEnabled(.codex, false); gate.signal(); await polling.value
        XCTAssertEqual(reads.count, 0, "Disabling during metadata I/O must stop subsequent body I/O")
    }

    func testUnchangedCursorUserTailSkipsBodyUntilRevisionOrSettlingDeadline() async throws {
        let (home, roots, store) = try setup(); defer { try? FileManager.default.removeItem(at: home) }
        let id = UUID().uuidString
        let file = roots.directory(.cursor).appendingPathComponent("workspace/agent-transcripts/\(id)/\(id).jsonl")
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        let time = Date()
        let user = Data("{\"role\":\"user\",\"message\":{\"content\":[]}}\n".utf8)
        try user.write(to: file)
        try FileManager.default.setAttributes([.modificationDate: time.addingTimeInterval(-60)], ofItemAtPath: file.path)
        let reads = ReadCounter()
        let model = FileSourceMonitor(store: store, sourceRoots: roots,
            sourceRead: { connection, now in reads.record(); return try SourceReader.read(connection, now: now) })
        await model.attach(file, source: "cursor", now: time)
        for second in stride(from: 0, through: 27, by: 3) { await model.poll(now: time.addingTimeInterval(Double(second))) }
        XCTAssertEqual(reads.count, 1, "An unchanged settled user tail must not be parsed every poll")
        let answer = Data("{\"role\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"settled fixture\"}]}}".utf8)
        try (user + answer).write(to: file)
        try FileManager.default.setAttributes([.modificationDate: time.addingTimeInterval(28)], ofItemAtPath: file.path)
        for second in stride(from: 30, through: 57, by: 3) { await model.poll(now: time.addingTimeInterval(Double(second))) }
        XCTAssertEqual(reads.count, 2); XCTAssertTrue(store.snapshot.reports.isEmpty)
        await model.poll(now: time.addingTimeInterval(60))
        XCTAssertEqual(reads.count, 3); XCTAssertEqual(store.snapshot.reports.count, 1)
        XCTAssertTrue(store.snapshot.queue.isEmpty)
    }

    func testMultiSelectionSurvivesRefreshWhileFirstAttachmentIsReading() async throws {
        let (home, roots, store) = try setup(); defer { try? FileManager.default.removeItem(at: home) }
        let first = roots.directory(.codex).appendingPathComponent("first.jsonl")
        let second = roots.directory(.codex).appendingPathComponent("second.jsonl")
        try codex(first, session: "first", turns: ["old"]); try codex(second, session: "second", turns: ["old"])
        let entered = expectation(description: "first attachment reading")
        let gate = DispatchSemaphore(value: 0); defer { gate.signal() }
        let counter = ReadCounter()
        let model = FileSourceMonitor(store: store, sourceRoots: roots,
            sourceAttach: { url, source, expected, now, scope in
                counter.record()
                if counter.count == 1 { entered.fulfill(); _ = gate.wait(timeout: .now() + 5) }
                return try SourceReader.readSelected(url, source: source, roots: roots, expectedIdentity: expected, now: now, allowedGrokScope: scope)
            })
        model.setAutomaticDiscovery(true); await model.refreshCandidates()
        let chosen = Set(model.candidates.map(\.id))
        let confirmation = Task { await model.confirmCandidates(chosen) }
        await fulfillment(of: [entered], timeout: 2)
        for file in [first, second] { try FileManager.default.setAttributes([.modificationDate: Date(timeIntervalSince1970: 1)], ofItemAtPath: file.path) }
        await model.refreshCandidates()
        gate.signal(); await confirmation.value
        XCTAssertEqual(Set(store.snapshot.connections.map(\.identity)), chosen)
        XCTAssertEqual(counter.count, 2); XCTAssertTrue(store.snapshot.queue.isEmpty)
        await model.confirmCandidates([AgentIdentity(source: "codex", accountScope: "fixture", stableAgentID: "gone")])
        XCTAssertTrue(model.notice.contains("1 个所选会话已不在候选"))
        XCTAssertEqual(counter.count, 2)
    }

    func testSlowDiscoveryDoesNotBlockPollingOrSilenceLiveReports() async throws {
        let (home, roots, store) = try setup(); defer { try? FileManager.default.removeItem(at: home) }
        let file = roots.directory(.codex).appendingPathComponent("session.jsonl")
        try codex(file, turns: ["old"])
        let entered = expectation(description: "scan started")
        let gate = DispatchSemaphore(value: 0); defer { gate.signal() }
        let finished = ReadCounter()
        let model = FileSourceMonitor(store: store, sourceRoots: roots,
            sourceScan: { _, _ in entered.fulfill(); _ = gate.wait(timeout: .now() + 5); finished.record(); return SourceDiscoveryResult() })
        await model.attach(file); model.setAutomaticDiscovery(true)
        let time = Date()
        await model.monitorSources(now: time)
        await fulfillment(of: [entered], timeout: 2)
        for second in stride(from: 3, through: 18, by: 3) {
            try codex(file, turns: ["old"] + stride(from: 3, through: second, by: 3).map { "live-\($0)" })
            await model.monitorSources(now: time.addingTimeInterval(Double(second)))
        }
        XCTAssertEqual(finished.count, 0, "Polls complete while the scan is still blocked")
        XCTAssertEqual(store.snapshot.queue.count, 6, "New reports must remain live across a slow scan")
        gate.signal()
    }

    func testYobiruPanelUsesInjectedInboxAndDedicatedInstructions() throws {
        let (home, roots, store) = try setup(); defer { try? FileManager.default.removeItem(at: home) }
        let directory = roots.home.appendingPathComponent(".tailmsg/inbox")
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        let model = AppModel(store: store, startMonitoring: false, voiceServices: VoiceServices(credentials: MemoryVoiceCredentials()), sourceRoots: roots)
        let panel = model.makeSourcePanel(source: "yobiru")
        XCTAssertEqual(panel.directoryURL?.resolvingSymlinksInPath(), directory.resolvingSymlinksInPath())
        XCTAssertTrue(panel.message.contains("发送者")); XCTAssertTrue(panel.message.contains("批量和静默"))
        XCTAssertEqual(panel.allowedContentTypes.first?.preferredFilenameExtension, "json")
        XCTAssertFalse(panel.canChooseDirectories); XCTAssertFalse(panel.allowsMultipleSelection)
    }

    func testReadFailureDoesNotExposeErrorPathInUI() async throws {
        let (home, roots, store) = try setup(); defer { try? FileManager.default.removeItem(at: home) }
        let file = roots.directory(.codex).appendingPathComponent("session.jsonl")
        try codex(file, turns: ["old"])
        let model = FileSourceMonitor(store: store, sourceRoots: roots,
            sourceRead: { _, _ in throw NSError(domain: NSCocoaErrorDomain, code: 257, userInfo: [NSFilePathErrorKey: "/private/fixture-sensitive.json", NSLocalizedDescriptionKey: "cannot open /private/fixture-sensitive.json"]) })
        await model.attach(file); await model.poll()
        let connection = try XCTUnwrap(store.snapshot.connections.first)
        XCTAssertFalse(model.connectionState(connection).label.contains("/private/"))
        XCTAssertFalse(model.connectionState(connection).label.contains("fixture-sensitive"))
        XCTAssertTrue(model.connectionState(connection).label.contains("访问权限"))
    }

}
