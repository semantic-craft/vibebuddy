import XCTest
import SonoriCore
@testable import SonoriApp

@MainActor final class AutoReceiveTests: XCTestCase {
    func testDefaultReceptionInheritanceSwitchesAndCleanedSessionRevival() async throws {
        let fixture = SourceSettingsTests()
        let (home, roots, store) = try fixture.setup()
        defer { try? FileManager.default.removeItem(at: home) }
        var defaults = PlatformDefaults(); defaults.voice = VoiceProfile(voiceID: "fixture-platform", language: "zh-CN")
        try store.update { $0.sourcePreferences = SourcePreferences(); $0.sourcePreferences?.defaults = ["codex": defaults] }
        let file = roots.directory(.codex).appendingPathComponent("fixture.jsonl")
        try fixture.codex(file, turns: ["first"])
        let original = try Data(contentsOf: file)
        let model = AppModel(store: store, startMonitoring: false, voiceServices: VoiceServices(credentials: MemoryVoiceCredentials()), sourceRoots: roots)
        await model.refreshCandidates()
        let profile = try XCTUnwrap(store.snapshot.agents.first)
        XCTAssertEqual(profile.isNewSession, true)
        XCTAssertFalse(profile.hasOverrides)
        XCTAssertEqual(store.resolvedProfile(profile).voice.voiceID, "fixture-platform")
        XCTAssertEqual(store.snapshot.connections.count, 1)
        XCTAssertTrue(store.snapshot.queue.isEmpty)
        await model.poll()
        let receipt = try XCTUnwrap(store.snapshot.reports.first?.receivedAt)
        try store.cleanUpSessions(now: receipt.addingTimeInterval(30 * 86_400))
        XCTAssertTrue(store.snapshot.agents.isEmpty)
        await model.refreshCandidates(); await model.poll()
        XCTAssertTrue(store.snapshot.agents.isEmpty, "Discovery/duplicate polling must not resurrect removed profiles")
        XCTAssertEqual(try Data(contentsOf: file), original)
        try fixture.codex(file, turns: ["first", "second"])
        await model.poll()
        XCTAssertEqual(store.snapshot.agents.first?.isNewSession, true)
        XCTAssertEqual(store.snapshot.reports.count, 2)
        model.setAutoReceive(.codex, false)
        let next = roots.directory(.codex).appendingPathComponent("next.jsonl")
        try fixture.codex(next, session: "fixture-next", turns: ["first"])
        await model.refreshCandidates()
        XCTAssertEqual(store.snapshot.agents.count, 1)
        model.setAutoReceive(.codex, true); model.setSourceEnabled(.codex, false)
        await model.refreshCandidates()
        XCTAssertEqual(store.snapshot.agents.count, 1)
        model.setSourceEnabled(.codex, true); await model.refreshCandidates()
        XCTAssertEqual(store.snapshot.agents.count, 2)
        let disconnected = try XCTUnwrap(store.snapshot.connections.first)
        model.disconnect(disconnected)
        await model.refreshCandidates()
        XCTAssertFalse(store.snapshot.connections.contains { $0.identity == disconnected.identity })
        await model.attach(URL(fileURLWithPath: disconnected.path))
        XCTAssertTrue(store.snapshot.connections.contains { $0.identity == disconnected.identity })
    }

    func testOnlyShortLivedCandidatesAutoAttachAndDisableDiscardsInFlightRead() async throws {
        let fixture = SourceSettingsTests()
        let (home, roots, store) = try fixture.setup()
        defer { try? FileManager.default.removeItem(at: home) }
        try store.update { $0.sourcePreferences = SourcePreferences() }
        let identities = ["codex", "cursor", "antigravity", "grok-bot-cache", "yobiru"].map {
            AgentIdentity(source: $0, accountScope: "fixture", stableAgentID: "fixture-\($0)")
        }
        let model = AppModel(store: store, startMonitoring: false, voiceServices: VoiceServices(credentials: MemoryVoiceCredentials()), sourceRoots: roots,
            sourceScan: { _, _ in
                var result = SourceDiscoveryResult()
                result.candidates = identities.map { SourceCandidate(identity: $0, url: home.appendingPathComponent($0.source), name: "Fixture", modifiedAt: .now) }
                return result
            }, sourceAttach: { _, _, expected, _, _ in CodexBatch(identity: expected!, reports: []) })
        await model.refreshCandidates()
        XCTAssertEqual(Set(store.snapshot.agents.map { $0.id.source }), ["codex", "cursor", "antigravity"])
        XCTAssertTrue(store.snapshot.agents.allSatisfy { $0.isNewSession == true && !$0.hasOverrides })
        XCTAssertNil(store.snapshot.sourcePreferences?.grokScope)

        let other = try InboxStore(url: home.appendingPathComponent("other.json"))
        let entered = expectation(description: "auto attach started")
        let gate = DispatchSemaphore(value: 0)
        let delayed = AppModel(store: other, startMonitoring: false, voiceServices: VoiceServices(credentials: MemoryVoiceCredentials()), sourceRoots: roots,
            sourceScan: { _, _ in
                var result = SourceDiscoveryResult()
                result.candidates = [SourceCandidate(identity: identities[0], url: home.appendingPathComponent("delayed"), name: "Fixture", modifiedAt: .now)]
                return result
            }, sourceAttach: { _, _, expected, _, _ in
                entered.fulfill(); _ = gate.wait(timeout: .now() + 5)
                return CodexBatch(identity: expected!, reports: [])
            })
        let pending = Task { await delayed.refreshCandidates() }
        await fulfillment(of: [entered], timeout: 2)
        delayed.setSourceEnabled(.codex, false)
        gate.signal(); await pending.value
        XCTAssertTrue(other.snapshot.agents.isEmpty)
        XCTAssertTrue(other.snapshot.connections.isEmpty)
    }
}
