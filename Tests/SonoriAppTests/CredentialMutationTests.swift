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
    var pending: Bool { lock.withLock { started && !finished } }
    var entered: Bool { lock.withLock { started } }
    var key: String? { lock.withLock { value } }
    func write(_ key: String?) {
        lock.withLock { started = true }
        // Bounded so reverting to synchronous execution fails instead of hanging.
        _ = gate.wait(timeout: .now() + 1)
        lock.withLock { value = key; finished = true }
    }
    func set(_ key: String?) { lock.withLock { value = key } }
    func release() { gate.signal() }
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
            let credentials = KeychainVoiceCredentials(rawRead: { _ in gate.key },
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
        let credentials = KeychainVoiceCredentials(rawRead: { _ in gate.key }, rawSave: { key, _ in gate.write(key) }, rawRemove: { _ in gate.write(nil) })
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
        let credentials = KeychainVoiceCredentials(rawRead: { _ in gate.key }, rawSave: { _, _ in throw SpeechSynthesisFailure.keychainDenied }, rawRemove: { _ in gate.write(nil) })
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
}
