import XCTest
import SonoriCore
@testable import SonoriApp

@MainActor final class SourceMonitorTests: XCTestCase {
    func testRepeatedErrorsAreRateLimitedAndDetachedStateIsPruned() async throws {
        var limiter = SourceLogLimiter(); let now = Date()
        XCTAssertTrue(limiter.shouldLog("failure", now: now))
        for _ in 0..<20_000 { XCTAssertFalse(limiter.shouldLog("failure", now: now)) }
        XCTAssertTrue(limiter.shouldLog("failure", now: now.addingTimeInterval(60)))
        for i in 0..<31 { XCTAssertTrue(limiter.shouldLog("category-\(i)", now: now.addingTimeInterval(60))) }
        XCTAssertFalse(limiter.shouldLog("overflow", now: now.addingTimeInterval(60)))
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriDetached-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"), launchedAt: .distantPast)
        let connection = SourceConnection(path: root.appendingPathComponent("source").path, scope: "fixture", sessionID: "s", source: "codex")
        try store.update { $0.connections = [connection] }
        let model = FileSourceMonitor(store: store, sourceRoots: SourceRoots(home: root),
            sourceRead: { c, _ in CodexBatch(identity: c.identity, reports: []) }, sourceFingerprint: { _ in "fixed" })
        await model.poll(); XCTAssertEqual(model.sourceStates.count, 1)
        try store.update { $0.connections = [] }
        model.pruneMonitorState(); XCTAssertTrue(model.sourceStates.isEmpty)
    }
    func record(_ type: String, _ payload: [String: Any]) throws -> Data {
        var data = try JSONSerialization.data(withJSONObject: ["type": type, "timestamp": "2026-10-12T00:00:00Z", "payload": payload]); data.append(10); return data
    }
    func turn(_ id: String) throws -> Data {
        try record("event_msg", ["type": "task_started", "turn_id": id]) + record("event_msg", ["type": "task_complete", "turn_id": id, "last_agent_message": "Synthetic monitor fixture \(id)"])
    }
    /// Codex moves finished rollouts into `~/.codex/archived_sessions/`. The stored path then
    /// vanished and the connection stayed `.failed` forever, turning the platform into "出错".
    func testCodexTranscriptMovedToArchiveIsFollowedAndMissingOneEnds() async throws {
        let home = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriArchive-\(UUID())")
        defer { try? FileManager.default.removeItem(at: home) }
        let name = "rollout-2026-10-12T01-37-28-fixture.jsonl"
        let live = home.appendingPathComponent(".codex/sessions/2026/10/12/\(name)")
        let archive = home.appendingPathComponent(".codex/archived_sessions")
        try FileManager.default.createDirectory(at: live.deletingLastPathComponent(), withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: archive, withIntermediateDirectories: true)
        try (try record("session_meta", ["id": "archived-session"]) + turn("first")).write(to: live)
        let other = home.appendingPathComponent(".codex/sessions/2026/10/12/rollout-gone.jsonl")
        try (try record("session_meta", ["id": "gone-session"]) + turn("first")).write(to: other)
        let store = try InboxStore(url: home.appendingPathComponent("inbox.json"), launchedAt: .distantPast)
        let model = FileSourceMonitor(store: store, sourceRoots: SourceRoots(home: home, localScope: "fixture"))
        await model.attach(live); await model.attach(other); await model.poll()
        XCTAssertEqual(store.snapshot.connections.map { model.connectionState($0) }, [.connected(1), .connected(1)])
        try FileManager.default.moveItem(at: live, to: archive.appendingPathComponent(name))
        try FileManager.default.removeItem(at: other)
        await model.poll(); await model.poll()
        let archived = try XCTUnwrap(store.snapshot.connections.first { $0.sessionID == "archived-session" })
        XCTAssertEqual(URL(fileURLWithPath: archived.path).resolvingSymlinksInPath(), archive.appendingPathComponent(name).resolvingSymlinksInPath())
        XCTAssertTrue(model.connectionState(archived).isConnected)
        let gone = try XCTUnwrap(store.snapshot.connections.first { $0.sessionID == "gone-session" })
        XCTAssertEqual(model.connectionState(gone), .ended)
        let health = PlatformHealth(store.snapshot.connections.map { model.connectionState($0) })
        XCTAssertFalse(health.isFailing); XCTAssertEqual(health.failed, 0)
        XCTAssertEqual(store.snapshot.reports.count, 2, "following the archive must not duplicate reports")
    }
    func testPlatformHealthToleratesSingleFailure() {
        XCTAssertFalse(PlatformHealth([.connected(1), .failed("x")]).isFailing)
        XCTAssertEqual(PlatformHealth([.connected(1), .failed("x")]).failed, 1)
        XCTAssertTrue(PlatformHealth([.failed("x"), .ended]).isFailing)
        XCTAssertFalse(PlatformHealth([.ended]).isFailing)
        XCTAssertTrue(FileSourceMonitor.failureMessage(CursorSource.Failure.malformed).contains("CursorSource.Failure.malformed"))
    }
    func testOptInPlatformIsNotPolledUntilEnabled() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriOptIn-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"), launchedAt: .distantPast)
        let connection = SourceConnection(path: root.appendingPathComponent("chat_history.jsonl").path, scope: "fixture:grok-build:ws", sessionID: "s", source: "grok-build")
        try store.update { $0.connections = [connection] }
        let reads = Counter()
        let model = FileSourceMonitor(store: store, sourceRoots: SourceRoots(home: root, localScope: "fixture"),
                             sourceRead: { connection, _ in reads.add(); return CodexBatch(identity: AgentIdentity(source: connection.kind, accountScope: connection.scope, stableAgentID: connection.sessionID), reports: []) },
                             sourceFingerprint: { _ in UUID().uuidString })
        await model.poll()
        XCTAssertEqual(reads.value, 0); XCTAssertEqual(model.connectionState(connection), .disabled)
        XCTAssertTrue(model.awaitsOptIn("grok-build"))
        model.setPlatformEnabled("grok-build", true); await model.poll()
        XCTAssertEqual(reads.value, 1); XCTAssertTrue(model.connectionState(connection).isConnected)
        model.setPlatformEnabled("grok-build", false); await model.poll()
        XCTAssertEqual(reads.value, 1); XCTAssertFalse(model.awaitsOptIn("grok-build"))
    }
    func testDisabledPlatformMembersAreHiddenAndNotCounted() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriHidden-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"), launchedAt: .distantPast)
        let codex = AgentIdentity(source: "codex", accountScope: "fixture", stableAgentID: "c")
        let build = AgentIdentity(source: "grok-build", accountScope: "fixture:grok-build:ws", stableAgentID: "g")
        try store.save(AgentProfile(id: codex, name: "C", voice: store.defaultVoice))
        try store.save(AgentProfile(id: build, name: "G", voice: store.defaultVoice))
        let model = AppModel(store: store, startMonitoring: false)
        let codexSpeaker = AgentIdentity.platformSpeaker("codex"), buildSpeaker = AgentIdentity.platformSpeaker("grok-build")
        XCTAssertEqual(model.lineupAgents().map(\.id), [codexSpeaker], "never-enabled Grok Build is hidden from 全部 and its count")
        model.setPlatformEnabled("grok-build", true)
        XCTAssertEqual(Set(model.lineupAgents().map(\.id)), [codexSpeaker, buildSpeaker])
        model.setPlatformEnabled("codex", false)
        XCTAssertEqual(model.lineupAgents().map(\.id), [buildSpeaker], "a paused legacy platform is hidden too")
        XCTAssertEqual(store.snapshot.agents.count, 4, "hiding never deletes speakers; sessions are kept under their speaker")
    }
    func testLiveAppendRetryAndOfflineRecovery() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriMonitor-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let source = root.appendingPathComponent("fixture.jsonl")
        let storeURL = root.appendingPathComponent("inbox.json")
        var contents = try record("session_meta", ["id": "fixture-session"]) + turn("baseline")
        try contents.write(to: source)
        let store = try InboxStore(url: storeURL, launchedAt: .distantPast); store.retention = .unlimited
        let model = AppModel(store: store, startMonitoring: false)
        await model.attach(source); await model.poll()
        let connectedProfile = try XCTUnwrap(store.snapshot.agents.first)
        XCTAssertEqual(model.connectionState(try XCTUnwrap(store.snapshot.connections.first)), .connected(1))
        XCTAssertTrue(model.isConnected(connectedProfile))
        var otherSource = connectedProfile
        otherSource.id = AgentIdentity(source: "cursor", accountScope: connectedProfile.id.accountScope, stableAgentID: connectedProfile.id.stableAgentID)
        XCTAssertFalse(model.isConnected(otherSource))
        XCTAssertEqual(store.snapshot.reports.count, 1); XCTAssertTrue(store.snapshot.queue.isEmpty)
        XCTAssertEqual(model.displayName(connectedProfile), "项目 · 会话")
        contents.append(try record("response_item", ["role": "user", "content": "<environment_context>fixture</environment_context>"]))
        contents.append(try record("event_msg", ["type": "user_message", "message": "修复显示名"]))
        contents.append(try turn("live")); try contents.write(to: source)
        await model.poll(); await model.poll()
        XCTAssertEqual(model.displayName(connectedProfile), "修复显示名")
        XCTAssertEqual(store.snapshot.agents.first?.name, connectedProfile.name)
        XCTAssertEqual(store.snapshot.reports.count, 2); XCTAssertEqual(store.snapshot.queue.count, 1)
        XCTAssertEqual(store.snapshot.queue[0].text, "Synthetic monitor fixture live")
        // While the app is offline another event arrives. A restarted model keeps no reports and
        // reads the whole tail again as its silent baseline: nothing from before is spoken twice.
        contents.append(try turn("offline")); try contents.write(to: source)
        let restored = try InboxStore(url: storeURL, launchedAt: .distantPast); restored.retention = .unlimited
        let restarted = AppModel(store: restored, startMonitoring: false)
        await restarted.poll()
        XCTAssertEqual(restarted.displayName(connectedProfile), "修复显示名")
        XCTAssertEqual(restored.snapshot.reports.count, 3); XCTAssertTrue(restored.snapshot.queue.isEmpty)
        XCTAssertTrue(restored.snapshot.reports.allSatisfy { $0.playback == .unplayed })
        // A disappeared connection also recovers as a quiet baseline.
        try FileManager.default.removeItem(at: source); await restarted.poll()
        XCTAssertFalse(restarted.isConnected(connectedProfile))
        contents.append(try turn("recovered")); try contents.write(to: source)
        await restarted.poll()
        XCTAssertEqual(restored.snapshot.reports.count, 4); XCTAssertTrue(restored.snapshot.queue.isEmpty)
        XCTAssertEqual(restored.snapshot.reports.last?.playback, .unplayed)
        contents.append(try turn("after-sleep")); try contents.write(to: source)
        await restarted.poll(now: Date().addingTimeInterval(60))
        XCTAssertEqual(restored.snapshot.reports.count, 5)
        XCTAssertTrue(restored.snapshot.queue.isEmpty)
        XCTAssertEqual(restored.snapshot.reports.last?.playback, .unplayed)
    }
}

final class Counter: @unchecked Sendable {
    private let lock = NSLock(); private var count = 0
    var value: Int { lock.withLock { count } }
    func add() { lock.withLock { count += 1 } }
}
