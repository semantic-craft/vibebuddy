import XCTest
@testable import SonoriCore

/// Report intake: one set of rules whether a report arrives by file read or by hook.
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

    /// Before intake, hook-created sessions skipped the new-session marker and join time
    /// that file reads set, so they never showed as new on the lineup.
    func testHookCreatedSessionIsNewLikeFileCreatedOne() throws {
        let store = try store()
        try HookIngest.receive(hook("opencode"), in: store, roots: roots, silent: true)
        let session = try XCTUnwrap(store.snapshot.agents.first { $0.id.source == "opencode" && $0.id.isMergedSession })
        XCTAssertEqual(session.isNewSession, true)
        XCTAssertNotNil(session.joinedAt)
    }

    /// Before intake, `receive` only knew file platforms, so a hook platform the user
    /// never enabled still queued live reports for speech.
    func testDisabledNonFilePlatformsNeverQueue() throws {
        let store = try store()
        try store.update { state in
            state.automatic = true
            state.sourcePreferences = SourcePreferences()
        }
        for source in ["zcode", "deepseek-harness"] {
            let id = AgentIdentity(source: source, accountScope: "fixture", stableAgentID: "s")
            try store.save(store.newProfile(id: id, name: source, availableVoices: []))
            XCTAssertTrue(try store.receive(Report(nativeID: "n", agent: id, text: "done", occurredAt: .now, sourceStatus: "fixture"), historical: false))
        }
        XCTAssertTrue(store.snapshot.queue.isEmpty)
    }

    func testDisabledPlatformIsAnOutcomeNotAnError() throws {
        let store = try store()
        XCTAssertEqual(try HookIngest.receive(hook("claude-code"), in: store, roots: roots), .disabled) // opt-in, never enabled
        let batch = CodexBatch(identity: .init(source: "grok-build", accountScope: "fixture", stableAgentID: "s"),
                               reports: [Report(nativeID: "n", agent: .init(source: "grok-build", accountScope: "fixture", stableAgentID: "s"), text: "t", occurredAt: .now, sourceStatus: "fixture")])
        XCTAssertEqual(try store.admit(batch, origin: .poll(baselined: true)), .disabled)
        XCTAssertTrue(store.snapshot.agents.isEmpty)
    }

    /// Grok Bot reports older than 30 s on a live poll are kept as history.
    func testPollKeepsStaleBotReportsAsHistory() throws {
        let store = try store()
        try store.update { $0.automatic = true }
        let now = Date().addingTimeInterval(60) // both reports are dated after this launch
        let id = AgentIdentity(source: "grok-bot-cache", accountScope: "fixture", stableAgentID: "bot")
        let reports = [Report(nativeID: "old", agent: id, text: "old", occurredAt: now.addingTimeInterval(-31), sourceStatus: "fixture"),
                       Report(nativeID: "new", agent: id, text: "new", occurredAt: now.addingTimeInterval(-5), sourceStatus: "fixture")]
        XCTAssertEqual(try store.admit(CodexBatch(identity: id, reports: reports), origin: .poll(baselined: true), now: now), .received(2))
        XCTAssertEqual(store.snapshot.queue.map(\.text), ["new"])
    }

    /// A retained connection must not resurrect a removed session for expired history only.
    func testPollDoesNotRecreateSessionForExpiredHistory() throws {
        let store = try store()
        let now = Date()
        let id = AgentIdentity(source: "codex", accountScope: "fixture", stableAgentID: "gone")
        let expired = Report(nativeID: "x", agent: id, text: "x", occurredAt: now.addingTimeInterval(-LiveRetention.maxAge - 60), sourceStatus: "fixture")
        XCTAssertEqual(try store.admit(CodexBatch(identity: id, reports: [expired]), origin: .poll(baselined: true), now: now), .duplicate)
        XCTAssertFalse(store.snapshot.agents.contains { $0.id == id })
    }

    /// Nothing is kept across launches, so a changed tail is read whole again: turns from before
    /// this launch are history, only the one that completed since is spoken.
    func testBaselinedPollSpeaksOnlyReportsDatedAfterLaunch() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriIntake-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let launch = Date(timeIntervalSince1970: 1_800_000_000)
        let store = try InboxStore(url: root.appendingPathComponent("state.json"), launchedAt: launch)
        let id = AgentIdentity(source: "codex", accountScope: "fixture", stableAgentID: "s")
        try store.save(AgentProfile(id: id, name: "s", voice: store.defaultVoice))
        let reports = [Report(nativeID: "before", agent: id, text: "before launch", occurredAt: launch.addingTimeInterval(-60), sourceStatus: "fixture"),
                       Report(nativeID: "after", agent: id, text: "after launch", occurredAt: launch.addingTimeInterval(60), sourceStatus: "fixture")]
        XCTAssertEqual(try store.admit(CodexBatch(identity: id, reports: reports), origin: .poll(baselined: true), now: launch.addingTimeInterval(90)), .received(2))
        XCTAssertEqual(store.snapshot.queue.map(\.text), ["after launch"])
    }
}
