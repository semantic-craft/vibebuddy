import XCTest
import SonoriCore
@testable import SonoriApp

@MainActor final class SourceMonitorTests: XCTestCase {
    func record(_ type: String, _ payload: [String: Any]) throws -> Data {
        var data = try JSONSerialization.data(withJSONObject: ["type": type, "timestamp": "2026-10-12T00:00:00Z", "payload": payload]); data.append(10); return data
    }
    func turn(_ id: String) throws -> Data {
        try record("event_msg", ["type": "task_started", "turn_id": id]) + record("event_msg", ["type": "task_complete", "turn_id": id, "last_agent_message": "Synthetic monitor fixture \(id)"])
    }
    func testLiveAppendRetryAndOfflineRecovery() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriMonitor-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let source = root.appendingPathComponent("fixture.jsonl")
        let storeURL = root.appendingPathComponent("inbox.json")
        var contents = try record("session_meta", ["id": "fixture-session"]) + turn("baseline")
        try contents.write(to: source)
        let store = try InboxStore(url: storeURL)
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
        // While the app is offline another event arrives. A restarted model must baseline it.
        contents.append(try turn("offline")); try contents.write(to: source)
        let restored = try InboxStore(url: storeURL)
        let restarted = AppModel(store: restored, startMonitoring: false)
        await restarted.poll()
        XCTAssertEqual(restarted.displayName(connectedProfile), "修复显示名")
        XCTAssertEqual(restored.snapshot.reports.count, 3); XCTAssertEqual(restored.snapshot.queue.count, 1)
        XCTAssertTrue(restored.snapshot.paused)
        XCTAssertEqual(restored.snapshot.reports.last?.playback, .unplayed)
        // A disappeared connection also recovers as a quiet baseline.
        try FileManager.default.removeItem(at: source); await restarted.poll()
        XCTAssertFalse(restarted.isConnected(connectedProfile))
        contents.append(try turn("recovered")); try contents.write(to: source)
        await restarted.poll()
        XCTAssertEqual(restored.snapshot.reports.count, 4); XCTAssertEqual(restored.snapshot.queue.count, 1)
        XCTAssertEqual(restored.snapshot.reports.last?.playback, .unplayed)
        contents.append(try turn("after-sleep")); try contents.write(to: source)
        await restarted.poll(now: Date().addingTimeInterval(60))
        XCTAssertEqual(restored.snapshot.reports.count, 5)
        XCTAssertEqual(restored.snapshot.queue.count, 1)
        XCTAssertEqual(restored.snapshot.reports.last?.playback, .unplayed)
    }
}
