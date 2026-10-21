import XCTest
@testable import SonoriCore

/// Report intake: one set of rules for every hook platform.
@MainActor final class ReportIntakeTests: XCTestCase {
    private let roots = SourceRoots(home: URL(fileURLWithPath: "/fixture"), localScope: "local:fixture")
    private func store() throws -> InboxStore {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriIntakeTest-\(UUID())")
        addTeardownBlock { try? FileManager.default.removeItem(at: directory) }
        return try InboxStore(url: directory.appendingPathComponent("inbox.json"))
    }
    private func hook(_ agent: String, session: String = "synthetic-session", turn: String = "turn-one") throws -> HookCompletion {
        let fields: [String: Any] = ["hook_event_name": "Stop", "session_id": session, "turn_id": turn,
                                     "last_assistant_message": "Synthetic completion", "timestamp": "2026-10-14T00:00:00Z"]
        return try XCTUnwrap(HookPayload.decode(JSONSerialization.data(withJSONObject: fields), agent: agent))
    }

    /// A hook-created session is marked new and dated, so the lineup can show it as new.
    func testHookCreatedSessionIsNewAndDated() throws {
        let store = try store()
        try HookIngest.receive(hook("codex"), in: store, roots: roots, silent: true)
        let session = try XCTUnwrap(store.snapshot.agents.first { $0.id.source == "codex" && $0.id.isMergedSession })
        XCTAssertEqual(session.isNewSession, true)
        XCTAssertNotNil(session.joinedAt)
        XCTAssertEqual(session.id.accountScope, "local:fixture:codex-rollout", "Codex keeps the scope its 0.7 speakers were filed under")
    }

    /// A hook platform the user never enabled stores nothing and queues nothing.
    func testDisabledOptInPlatformsNeverQueue() throws {
        let store = try store()
        try store.update { state in
            state.automatic = true
            state.sourcePreferences = SourcePreferences()
        }
        for source in ["claude-code", "deepseek-harness"] {
            let id = AgentIdentity(source: source, accountScope: "fixture", stableAgentID: "s")
            try store.save(store.newProfile(id: id, name: source, availableVoices: []))
            XCTAssertTrue(try store.receive(Report(nativeID: "n", agent: id, text: "done", occurredAt: .now, sourceStatus: "fixture"), historical: false))
        }
        XCTAssertTrue(store.snapshot.queue.isEmpty)
    }

    func testDisabledPlatformIsAnOutcomeNotAnError() throws {
        let store = try store()
        XCTAssertEqual(try HookIngest.receive(hook("claude-code"), in: store, roots: roots), .disabled) // opt-in, never enabled
        let id = AgentIdentity(source: "deepseek-harness", accountScope: "fixture", stableAgentID: "s")
        let batch = ReportBatch(identity: id, reports: [Report(nativeID: "n", agent: id, text: "t", occurredAt: .now, sourceStatus: "fixture")])
        XCTAssertEqual(try store.admit(batch), .disabled)
        XCTAssertTrue(store.snapshot.agents.isEmpty)
    }

    /// A platform that is on by default (Codex) speaks a hook report at once; a retry is a duplicate.
    func testHookReportIsLiveAndRetryIsDuplicate() throws {
        let store = try store()
        try store.update { $0.automatic = true }
        XCTAssertEqual(try HookIngest.receive(hook("codex"), in: store, roots: roots), .received(1))
        XCTAssertEqual(store.snapshot.queue.map(\.text), ["Synthetic completion"])
        XCTAssertEqual(try HookIngest.receive(hook("codex"), in: store, roots: roots), .duplicate)
        XCTAssertEqual(store.snapshot.queue.count, 1)
    }

    /// Only `Stop` with a final message is a completion; other events are acknowledged without a report.
    func testLifecycleEventsAndRetiredAgentsAreNotCompletions() throws {
        let lifecycle: [String: Any] = ["hook_event_name": "Notification", "session_id": "s", "message": "needs input"]
        XCTAssertNil(try HookPayload.decode(JSONSerialization.data(withJSONObject: lifecycle), agent: "codex"))
        let stop: [String: Any] = ["hook_event_name": "Stop", "session_id": "s", "turn_id": "t", "last_assistant_message": "done"]
        for retired in ["cursor", "zcode", "opencode", "grok-bot", "herdr"] {
            XCTAssertThrowsError(try HookPayload.decode(JSONSerialization.data(withJSONObject: stop), agent: retired)) { XCTAssertEqual($0 as? HookFailure, .unsupported) }
        }
    }
}
