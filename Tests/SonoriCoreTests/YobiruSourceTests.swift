import XCTest
@testable import SonoriCore

@MainActor final class YobiruSourceTests: XCTestCase {
    func write(_ root: URL, id: String, node: String = "host.example", sender: String = "bot", wake: String = "now", claimed: String? = nil) throws -> URL {
        let url = root.appendingPathComponent(id + ".json")
        let record: [String: Any] = ["envelope": ["v":1, "id":id, "from":claimed ?? node, "from_agent":sender, "agent":"codex", "ts":"2026-10-12T00:00:00Z", "kind":"text", "text":"Synthetic receipt \(id)"],
            "received":["at":"2026-10-12T00:00:01Z", "peer":["node":node], "agent":"codex", "agent_status":"known", "wake":["effective":wake]]]
        try JSONSerialization.data(withJSONObject: record).write(to: url); return url
    }
    func testBindingPolicyRetryAndRestart() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriYobiru-\(UUID())/inbox")
        defer { try? FileManager.default.removeItem(at: root.deletingLastPathComponent()) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let seed = try write(root, id:"one")
        _ = try write(root, id:"batch", wake:"batch"); _ = try write(root, id:"none", wake:"none")
        _ = try write(root, id:"other-host", node:"another.example")
        _ = try write(root, id:"other-agent", sender:"another")
        let forged = try write(root, id:"forged", claimed:"forged.example")
        XCTAssertThrowsError(try YobiruSource.read(url: forged))
        let before = try Data(contentsOf: seed)
        let batch = try YobiruSource.read(url: seed)
        XCTAssertEqual(batch.reports.count, 3)
        let storeURL = root.deletingLastPathComponent().appendingPathComponent("sonori.json")
        let store = try InboxStore(url: storeURL)
        try store.save(AgentProfile(id: batch.identity, name:"Display", voice: VoiceProfile(voiceID:"dedicated", language:"en-US")))
        for report in batch.reports { try store.receive(report, historical:false) }
        XCTAssertEqual(store.snapshot.queue.count, 1)
        XCTAssertEqual(store.snapshot.queue.first?.voice.voiceID, "dedicated")
        let reopened = try InboxStore(url: storeURL)
        for report in try YobiruSource.read(url:seed, expectedIdentity:batch.identity).reports { XCTAssertFalse(try reopened.receive(report, historical:false)) }
        XCTAssertEqual(reopened.snapshot.reports.count, 3); XCTAssertEqual(reopened.snapshot.queue.count, 1)
        XCTAssertTrue(reopened.snapshot.paused)
        XCTAssertEqual(before, try Data(contentsOf: seed))
        // Retention of the selected record does not disconnect the approved sender.
        try FileManager.default.removeItem(at: seed)
        XCTAssertEqual(try YobiruSource.read(url:seed, expectedIdentity:batch.identity).reports.count, 2)
    }
    func testRealReceiptsReadOnly() throws {
        guard let path = ProcessInfo.processInfo.environment["SONORI_YOBIRU_ACCEPTANCE_PATH"] else { throw XCTSkip("Opt-in local receiver receipt, no network send") }
        let url = URL(fileURLWithPath:path), before = try Data(contentsOf: url)
        let batch = try YobiruSource.read(url:url)
        XCTAssertFalse(batch.reports.isEmpty)
        XCTAssertEqual(before, try Data(contentsOf:url))
        print("YOBIRU_RECEIPT_OBSERVATION reports=\(batch.reports.count) unchanged=true live_delivery=false")
    }
}
