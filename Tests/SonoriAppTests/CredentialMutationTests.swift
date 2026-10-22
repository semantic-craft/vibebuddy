import XCTest
import SonoriAudio
import SonoriCore
@testable import SonoriApp

private final class MutationGate: @unchecked Sendable {
    private let lock = NSLock()
    private let gate = DispatchSemaphore(value: 0)
    private var started = false
    private var finished = false
    private var value: String? = "old"
    private let timeout: TimeInterval
    init(timeout: TimeInterval = 1) { self.timeout = timeout }
    var pending: Bool { lock.withLock { started && !finished } }
    var entered: Bool { lock.withLock { started } }
    var key: String? { lock.withLock { value } }
    func write(_ key: String?) {
        lock.withLock { started = true }
        // Bounded so reverting to synchronous execution fails instead of hanging.
        _ = gate.wait(timeout: .now() + timeout)
        lock.withLock { value = key; finished = true }
    }
    func set(_ key: String?) { lock.withLock { value = key } }
    func release() { gate.signal() }
}

private final class BlockedRead: @unchecked Sendable {
    private let lock = NSLock()
    private let gate = DispatchSemaphore(value: 0)
    private var started = false
    var entered: Bool { lock.withLock { started } }
    func read() -> String? {
        lock.withLock { started = true }
        _ = gate.wait(timeout: .now() + 2)
        return "old"
    }
    func release() { gate.signal() }
}

private final class TextConfigurationGate: @unchecked Sendable {
    private let lock = NSLock()
    private let gate = DispatchSemaphore(value: 0)
    private var primary = "old"
    private var fallbackStarted = false
    var entered: Bool { lock.withLock { fallbackStarted } }
    func read(_ id: UUID, primaryID: UUID) -> String? { lock.withLock { id == primaryID ? primary : nil } }
    func save(_ value: String, id: UUID, primaryID: UUID) throws {
        if id == primaryID { lock.withLock { primary = value }; return }
        lock.withLock { fallbackStarted = true }
        _ = gate.wait(timeout: .now() + 2)
        throw TextProcessingFailure.configuration
    }
    func release() { gate.signal() }
}

private struct CredentialEchoSynth: SpeechSynthesizer {
    func synthesize(_ text: String, apiKey: String) async throws -> Data { Data(apiKey.utf8) }
}

@MainActor final class CredentialMutationTests: XCTestCase {
    private func waitFor(_ condition: () -> Bool) async throws {
        let end = Date().addingTimeInterval(3)
        while !condition(), Date() < end { try await Task.sleep(for: .milliseconds(5)) }
        XCTAssertTrue(condition())
    }
    func testVoiceSaveAndDeleteKeepMainActorResponsiveAndWaitForActualResult() async throws {
        for deleting in [false, true] {
            let gate = MutationGate()
            let credentials = KeychainVoiceCredentials(rawRead: { _ in VoiceKeychainRead(gate.key) },
                rawSave: { key, _ in gate.write(key) }, rawRemove: { _ in gate.write(nil) })
            let services = VoiceServices(credentials: credentials)
            let operation = Task {
                if deleting { try await services.disconnect(.grok) }
                else { try await services.save("new", provider: .grok) }
            }
            try await waitFor { gate.entered }
            XCTAssertTrue(gate.pending, "main actor must advance while SecItem is still waiting")
            XCTAssertTrue(services.mutating.contains(.grok))
            XCTAssertEqual(gate.key, "old", "submission is not successful persistence")
            // Cancellation cannot make an already-running SecItem mutation disappear.
            operation.cancel()
            gate.release()
            try await operation.value
            let stored = await services.storedKey(.grok)
            XCTAssertEqual(stored, deleting ? nil : "new")
            XCTAssertFalse(services.mutating.contains(.grok))
        }
    }
    func testTextSaveAndDeleteKeepMainActorResponsiveAndWaitForActualResult() async throws {
        for deleting in [false, true] {
            let gate = MutationGate(), id = UUID()
            let credentials = TextServiceCredentials(inMemory: false, rawRead: { _ in gate.key },
                rawSave: { key, _ in gate.write(key) }, rawRemove: { _ in gate.write(nil) })
            let operation = Task {
                if deleting { try await credentials.remove(id) }
                else { try await credentials.save("new", id: id) }
            }
            try await waitFor { gate.entered }
            XCTAssertTrue(gate.pending)
            XCTAssertTrue(credentials.writing)
            operation.cancel()
            gate.release()
            try await operation.value
            let stored = try await credentials.read(id)
            XCTAssertEqual(stored, deleting ? nil : "new")
            XCTAssertFalse(credentials.writing)
        }
    }
    func testDuplicateVoiceMutationIsRejectedUntilSaveFinishesThenDeleteWins() async throws {
        let gate = MutationGate()
        let credentials = KeychainVoiceCredentials(rawRead: { _ in VoiceKeychainRead(gate.key) }, rawSave: { key, _ in gate.write(key) }, rawRemove: { _ in gate.write(nil) })
        let services = VoiceServices(credentials: credentials)
        let saving = Task { try await services.save("new", provider: .grok) }
        try await waitFor { gate.entered }
        do { try await services.disconnect(.grok); XCTFail("must not overtake pending save") }
        catch { XCTAssertTrue(error is CredentialMutationFailure) }
        gate.release()
        try await saving.value
        gate.release()
        try await services.disconnect(.grok)
        let stored = await services.storedKey(.grok)
        XCTAssertNil(stored)
    }
    func testTextConfigurationRollbackAlsoWaitsOffMainActor() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("CredentialRollback-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        var settings = TextServiceSettings()
        settings.endpoint = "https://example.test/fixture"; settings.model = "fixture"
        try store.update { $0.textService = settings }
        let id = settings.id, gate = MutationGate()
        let credentials = TextServiceCredentials(inMemory: false, rawRead: { $0 == id ? gate.key : nil },
            rawSave: { key, target in
                if target != id { throw TextProcessingFailure.configuration }
                if key == "old" { gate.write(key) } else { gate.set(key) }
            }, rawRemove: { target in if target == id { gate.set(nil) } })
        let proposed = settings
        let task = Task { try await credentials.configure(proposed, key: "new", reading: ReadingSettings(), store: store, fallbackKey: "reject") }
        try await waitFor { gate.entered }
        XCTAssertTrue(gate.pending, "rollback must not block MainActor either")
        gate.release()
        do { try await task.value; XCTFail("fallback write must fail") } catch {}
        XCTAssertEqual(gate.key, "old")
        XCTAssertEqual(store.snapshot.textService, settings)
        XCTAssertFalse(credentials.writing)
    }

    func testFailedVoiceWriteDoesNotPublishNewCredentialAndCanRetry() async throws {
        let gate = MutationGate()
        let credentials = KeychainVoiceCredentials(rawRead: { _ in VoiceKeychainRead(gate.key) }, rawSave: { _, _ in throw SpeechSynthesisFailure.keychainDenied }, rawRemove: { _ in gate.write(nil) })
        let services = VoiceServices(credentials: credentials)
        do { try await services.save("new", provider: .grok); XCTFail("expected denial") } catch {}
        XCTAssertFalse(services.mutating.contains(.grok))
        let stored = await services.storedKey(.grok)
        XCTAssertEqual(stored, "old")
        gate.release()
        try await services.disconnect(.grok)
        let removed = await services.storedKey(.grok)
        XCTAssertNil(removed)
    }

    func testTimedOutRawReadDoesNotHoldSubsequentMutationQueue() async throws {
        let voiceRead = BlockedRead(), voiceWrite = MutationGate()
        let voice = KeychainVoiceCredentials(rawRead: { _ in VoiceKeychainRead(voiceRead.read()) },
            rawSave: { key, _ in voiceWrite.set(key) }, rawRemove: { _ in voiceWrite.set(nil) }, readTimeout: 0.05)
        let voiceTask = Task { try await voice.read(.grok) }
        try await waitFor { voiceRead.entered }
        do { _ = try await voiceTask.value; XCTFail("read should time out") }
        catch { XCTAssertEqual(error as? SpeechSynthesisFailure, .keychainTimedOut) }
        try await voice.save("new", for: .grok)
        XCTAssertEqual(voiceWrite.key, "new", "a timed-out read must not hold save")
        voiceRead.release()

        let textRead = BlockedRead(), textWrite = MutationGate(), id = UUID()
        let text = TextServiceCredentials(inMemory: false, rawRead: { _ in textRead.read() },
            rawSave: { value, _ in textWrite.set(value) }, rawRemove: { _ in textWrite.set(nil) }, readTimeout: 0.05)
        let textTask = Task { try await text.read(id) }
        try await waitFor { textRead.entered }
        do { _ = try await textTask.value; XCTFail("read should time out") }
        catch { XCTAssertEqual(error as? TextProcessingFailure, .keychainTimedOut) }
        try await text.save("new", id: id)
        XCTAssertEqual(textWrite.key, "new")
        textRead.release()
    }

    func testRepairReadTimeoutDoesNotHoldWritesOrRecreateLater() async throws {
        let read = BlockedRead(), repaired = MutationGate(), saved = MutationGate()
        let voice = KeychainVoiceCredentials(rawRead: { _ in VoiceKeychainRead("old", needsRepair: true) },
            rawRepairRead: { _ in VoiceKeychainRead(read.read(), needsRepair: true) },
            rawRecreate: { value, _ in repaired.set(value + "-repaired") },
            rawSave: { value, _ in saved.set(value) }, readTimeout: 0.05)
        let reading = Task { try await voice.read(.grok) }
        try await waitFor { read.entered }
        do { _ = try await reading.value; XCTFail("repair read should time out") }
        catch { XCTAssertEqual(error as? SpeechSynthesisFailure, .keychainTimedOut) }
        let saving = Task { try await voice.save("new", for: .gemini) }
        try await Task.sleep(for: .milliseconds(100))
        XCTAssertEqual(saved.key, "new", "an authorization read must not hold unrelated credential writes")
        read.release()
        try await saving.value
        try await keychainMutation {} // Drain any already submitted repair.
        XCTAssertEqual(repaired.key, "old", "a timed-out read must not recreate a credential later")
    }

    func testQueuedRepairExpiresWithoutMutatingWhenQueueBecomesAvailable() async throws {
        let occupied = MutationGate(), repaired = MutationGate()
        let blocker = Task { try await keychainMutation { occupied.write("busy") } }
        try await waitFor { occupied.entered }
        let voice = KeychainVoiceCredentials(rawRead: { _ in VoiceKeychainRead("old", needsRepair: true) },
            rawRecreate: { value, _ in repaired.set(value + "-repaired") }, readTimeout: 0.05)
        do { _ = try await voice.read(.grok); XCTFail("queued repair should time out") }
        catch { XCTAssertEqual(error as? SpeechSynthesisFailure, .keychainTimedOut) }
        occupied.release()
        try await blocker.value
        try await keychainMutation {}
        XCTAssertEqual(repaired.key, "old", "expired queued repair must not start later")
    }

    func testStartedRepairWaitsForActualResultInsteadOfReportingTimeout() async throws {
        let repair = MutationGate()
        let voice = KeychainVoiceCredentials(rawRead: { _ in VoiceKeychainRead("old", needsRepair: true) },
            rawRecreate: { value, _ in repair.write(value + "-repaired") }, readTimeout: 0.05)
        var finished = false
        let reading = Task { defer { finished = true }; return try await voice.read(.grok) }
        try await waitFor { repair.entered }
        try await Task.sleep(for: .milliseconds(100))
        XCTAssertFalse(finished, "once a mutation starts its outcome must remain pending")
        repair.release()
        let value = try await reading.value
        XCTAssertEqual(value, "old")
        XCTAssertEqual(repair.key, "old-repaired")
    }

    func testRepairRecheckCannotOverwriteSaveOrResurrectDeletionFromAnotherStore() async throws {
        for deleting in [false, true] {
            let recheck = BlockedRead(), stored = MutationGate()
            let reader = KeychainVoiceCredentials(rawRead: { _ in
                let key = stored.key
                return VoiceKeychainRead(key, needsRepair: key == "old")
            }, rawRepairRead: { _ in VoiceKeychainRead(recheck.read(), needsRepair: true) },
                rawRecreate: { value, _ in stored.set(value) }, readTimeout: 1)
            // Distinct instances still share the production mutation revisions.
            let writer = KeychainVoiceCredentials(rawRead: { _ in VoiceKeychainRead(stored.key) },
                rawSave: { value, _ in stored.set(value) }, rawRemove: { _ in stored.set(nil) })
            let services = VoiceServices(credentials: reader)
            let reading = Task { await services.storedKey(.grok) }
            try await waitFor { recheck.entered }
            if deleting { try await writer.remove(.grok) }
            else { try await writer.save("new", for: .grok) }
            recheck.release()
            let stale = await reading.value
            XCTAssertNil(stale, "a superseded read must not publish the old key")
            XCTAssertEqual(stored.key, deleting ? nil : "new", "a stale repair must not undo a completed credential change")
            let retried = await services.storedKey(.grok)
            XCTAssertEqual(retried, deleting ? nil : "new", "a transient superseded result must not poison the cache")
        }
    }

    func testStartedRepairReportsPendingSystemWorkUntilItsActualOutcome() async throws {
        let repair = MutationGate(timeout: 7)
        let voice = KeychainVoiceCredentials(rawRead: { _ in VoiceKeychainRead("old", needsRepair: true) },
            rawRecreate: { value, _ in repair.write(value + "-repaired") }, readTimeout: 0.2)
        let services = VoiceServices(credentials: voice)
        let reading = Task { await services.storedKey(.grok) }
        try await waitFor { repair.entered }
        try await Task.sleep(for: .milliseconds(5200))
        XCTAssertEqual(services.statuses[.grok], .waitingForKeychain)
        repair.release()
        let key = await reading.value
        XCTAssertEqual(key, "old")
        XCTAssertEqual(services.statuses[.grok], .untested(keyless: false), "completed repair must clear the pending warning")
    }

    func testSynthesisWaitsForPendingVoiceSaveAndUsesConfirmedKey() async throws {
        let gate = MutationGate()
        let credentials = KeychainVoiceCredentials(rawRead: { _ in VoiceKeychainRead(gate.key) },
            rawSave: { key, _ in gate.write(key) }, rawRemove: { _ in gate.write(nil) })
        let services = VoiceServices(credentials: credentials, makeSynthesizer: { _ in CredentialEchoSynth() })
        let saving = Task { try await services.save("new", provider: .grok) }
        try await waitFor { gate.entered }
        var finished = false
        let speaking = Task {
            let data = try await services.synthesize("fixture", voice: VoiceProfile(voiceID: "eve", language: "en-US", provider: "grok"), settings: VoiceProviderSettings())
            finished = true
            return data
        }
        try await Task.sleep(for: .milliseconds(50))
        XCTAssertFalse(finished, "playback must await the actual keychain outcome")
        gate.release()
        try await saving.value
        let audio = try await speaking.value
        XCTAssertEqual(String(data: audio, encoding: .utf8), "new")
    }

    func testTimedOutOldVoiceReadWaitsForSupersedingSave() async throws {
        let blockedRead = BlockedRead(), write = MutationGate()
        let credentials = KeychainVoiceCredentials(rawRead: { _ in VoiceKeychainRead(blockedRead.read()) },
            rawSave: { key, _ in write.write(key) }, rawRemove: { _ in }, readTimeout: 0.05)
        let services = VoiceServices(credentials: credentials)
        let reading = Task { await services.storedKey(.grok) }
        try await waitFor { blockedRead.entered }
        let saving = Task { try await services.save("new", provider: .grok) }
        try await waitFor { write.entered }
        try await Task.sleep(for: .milliseconds(100))
        write.release(); blockedRead.release()
        try await saving.value
        let resolved = await reading.value
        XCTAssertEqual(resolved, "new", "an old timeout must not hide the confirmed save")
    }

    func testSummaryReadCannotObserveHalfAppliedKeyChange() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("CredentialConsistency-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        var settings = TextServiceSettings()
        settings.endpoint = "https://example.test/fixture"; settings.model = "fixture"
        try store.update { $0.textService = settings }
        let gate = TextConfigurationGate(), id = settings.id
        let credentials = TextServiceCredentials(inMemory: false,
            rawRead: { gate.read($0, primaryID: id) },
            rawSave: { try gate.save($0, id: $1, primaryID: id) },
            rawRemove: { _ in })
        let revision = credentials.configurationRevision
        let configuring = Task { try await credentials.configure(settings, key: "new", reading: ReadingSettings(), store: store, fallbackKey: "reject") }
        try await waitFor { gate.entered }
        var readFinished = false
        let reading = Task { let value = try await credentials.read(id); readFinished = true; return value }
        try await Task.sleep(for: .milliseconds(50))
        XCTAssertFalse(readFinished, "a summary cannot read the new key with old settings")
        gate.release()
        do { try await configuring.value; XCTFail("fallback write should fail") } catch {}
        let afterRollback = try await reading.value
        XCTAssertEqual(afterRollback, "old")
        do {
            _ = try await credentials.read(id, ifUnchangedSince: revision)
            XCTFail("a queued summary with an old destination must reject a changed configuration")
        } catch { XCTAssertEqual(error as? TextProcessingFailure, .configuration) }
    }
}
