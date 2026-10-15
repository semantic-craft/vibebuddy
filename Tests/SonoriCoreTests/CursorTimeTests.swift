import XCTest
@testable import SonoriCore

@MainActor final class CursorTimeTests: XCTestCase {
    let identity = AgentIdentity(source: "cursor", accountScope: "fixture:workspace", stableAgentID: "fixture-session")
    let now = Date(timeIntervalSince1970: 1_800_000_000)

    func report(at time: Date, timestamp: String? = nil) throws -> Report {
        var row: [String: Any] = ["role": "assistant", "message": ["content": [["type": "text", "text": "fixture answer"]]]]
        if let timestamp { row["timestamp"] = timestamp }
        let data = try JSONSerialization.data(withJSONObject: row) + Data("\n{\"type\":\"turn_ended\"}\n".utf8)
        return try XCTUnwrap(CursorSource.parse(data, identity: identity, modifiedAt: time, now: time, byteOffset: 0).reports.first)
    }

    func testUnknownTimeSurvivesHistoricalRestartRetentionAndReread() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("CursorUnknown-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let url = root.appendingPathComponent("inbox.json")
        let store = try InboxStore(url: url)
        try store.save(AgentProfile(id: identity, name: "fixture", voice: store.defaultVoice))
        let first = try report(at: now)
        XCTAssertEqual(first.sourceTimeUnknown, true)
        XCTAssertTrue(try store.receive(first, historical: true))
        let reopened = try InboxStore(url: url)
        XCTAssertEqual(reopened.snapshot.reports.first?.receivedAt, now)
        try reopened.cleanUpHistory(now: now.addingTimeInterval(60))
        XCTAssertEqual(reopened.snapshot.reports.count, 1)
        let reread = try report(at: now.addingTimeInterval(120))
        XCTAssertEqual(reread.id, first.id)
        XCTAssertFalse(try reopened.receive(reread, historical: true))
        XCTAssertEqual(reopened.snapshot.reports.first?.receivedAt, now)
        XCTAssertTrue(reopened.snapshot.queue.isEmpty)
        try reopened.cleanUpHistory(now: now.addingTimeInterval(31 * 86_400))
        XCTAssertTrue(reopened.snapshot.reports.isEmpty, "Unknown time does not bypass age retention")
    }

    func testLegacyCreationDateIsPreservedWhenUnknownTurnIsReread() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("CursorLegacyTime-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let url = root.appendingPathComponent("inbox.json")
        let store = try InboxStore(url: url)
        try store.save(AgentProfile(id: identity, name: "fixture", voice: store.defaultVoice))
        let incoming = try report(at: now)
        try store.update { $0.automatic = false }
        let creation = now.addingTimeInterval(-86_400)
        var legacy = Report(nativeID: incoming.nativeID, agent: identity, text: incoming.text,
                            occurredAt: creation, sourceStatus: incoming.sourceStatus, receivedAt: now)
        legacy.isRead = true
        legacy.playback = .played
        XCTAssertTrue(try store.receive(legacy, historical: false))
        let reopened = try InboxStore(url: url)
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys]
        let before = try encoder.encode(reopened.snapshot.reports)
        XCTAssertFalse(try reopened.receive(incoming, historical: true))
        XCTAssertEqual(try encoder.encode(reopened.snapshot.reports), before)
        let saved = try XCTUnwrap(reopened.snapshot.reports.first)
        XCTAssertEqual(saved.occurredAt, creation)
        XCTAssertNil(saved.sourceTimeUnknown)
        XCTAssertEqual(saved.receivedAt, now)
        XCTAssertTrue(saved.isRead)
        XCTAssertEqual(saved.playback, .played)
        XCTAssertEqual(reopened.snapshot.reports.count, 1)
        var changed = incoming
        changed.text = "different fixture answer"
        XCTAssertThrowsError(try reopened.receive(changed, historical: false))
        let changedTime = Report(nativeID: legacy.nativeID, agent: identity, text: legacy.text,
                                 occurredAt: now, sourceStatus: legacy.sourceStatus)
        XCTAssertThrowsError(try reopened.receive(changedTime, historical: false))
    }

    func testExplicitTimestampRemainsSourceTimeAndMalformedTimeIsUnknown() throws {
        let known = try report(at: now, timestamp: "2026-10-15T10:00:00.123Z")
        XCTAssertEqual(known.occurredAt.timeIntervalSince1970,
                       try XCTUnwrap(ISO8601DateFormatter().date(from: "2026-10-15T10:00:00Z")).timeIntervalSince1970 + 0.123,
                       accuracy: 0.000_001)
        XCTAssertNil(known.sourceTimeUnknown)
        XCTAssertEqual(known.orderingDate, known.occurredAt)
        let unknown = try report(at: now, timestamp: "not-a-date")
        XCTAssertEqual(unknown.sourceTimeUnknown, true)
        XCTAssertEqual(unknown.occurredAt, Date(timeIntervalSince1970: 0))
        XCTAssertEqual(unknown.orderingDate, now)
    }
}
