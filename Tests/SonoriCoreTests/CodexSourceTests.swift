import XCTest
@testable import SonoriCore

final class CodexSourceTests: XCTestCase {
    func line(_ type: String, _ payload: [String: Any]) throws -> Data {
        var data = try JSONSerialization.data(withJSONObject: ["type": type, "timestamp": "2026-10-12T00:00:00Z", "payload": payload])
        data.append(10); return data
    }
    func fixture() throws -> Data {
        try line("session_meta", ["id": "session-a"]) +
        line("event_msg", ["type": "task_started", "turn_id": "turn-a"]) +
        line("response_item", ["role": "user", "content": "private-input"]) +
        line("event_msg", ["type": "agent_message", "message": "progress-only"]) +
        line("event_msg", ["type": "task_complete", "turn_id": "turn-a", "last_agent_message": "final-report"])
    }
    func testBadRecordsBetweenCompletionsDoNotDiscardValidReports() throws {
        let data = try fixture() + Data("{broken\n".utf8) +
            line("event_msg", ["type": "task_complete", "turn_id": "missing-start"]) +
            line("event_msg", ["type": "task_started", "turn_id": "turn-b"]) +
            line("event_msg", ["type": "task_complete", "turn_id": "turn-b", "last_agent_message": "second"])
        XCTAssertEqual(try CodexSource.parse(data, scope: "local").reports.map(\.text), ["final-report", "second"])
        XCTAssertThrowsError(try CodexSource.parse(data + line("session_meta", ["id": "replacement"]), scope: "local"))
    }
    func testOnlyExplicitCompletedReportsAndStableNativeIDs() throws {
        let a = try CodexSource.parse(fixture(), scope: "account-a")
        let b = try CodexSource.parse(fixture(), scope: "account-a")
        XCTAssertEqual(a.reports.map(\.text), ["final-report"])
        XCTAssertEqual(a.reports[0].nativeID, "turn-a")
        XCTAssertEqual(a.reports[0].requirementContext, "private-input")
        XCTAssertEqual(a.reports[0].id, b.reports[0].id)
        XCTAssertEqual(a.identity.stableAgentID, "session-a")
    }
    func testOnlyFirstUserContextIsRetained() throws {
        let data = try line("session_meta", ["id":"session-a"]) +
            line("event_msg", ["type":"user_message", "message":String(repeating:"需", count:2100)]) +
            fixture().dropFirst(try line("session_meta", ["id":"session-a"]).count)
        let result = try CodexSource.parse(data, scope:"fixture")
        XCTAssertEqual(result.reports.first?.requirementContext, String(repeating:"需", count:2000))
    }
    func testPartialAppendIgnoredUntilNewline() throws {
        var data = try fixture(); data.removeLast()
        XCTAssertTrue(try CodexSource.parse(data, scope: "local").reports.isEmpty)
        data.append(10)
        XCTAssertEqual(try CodexSource.parse(data, scope: "local").reports.count, 1)
    }
    func testReplacedFileAndAnonymousAbortRejected() throws {
        XCTAssertThrowsError(try CodexSource.parse(fixture(), scope: "local", expectedSession: "other"))
        let data = try fixture() + line("event_msg", ["type": "turn_aborted"])
        XCTAssertTrue(try CodexSource.parse(data, scope: "local").reports.isEmpty)
    }
    func testUnknownCompletionIsNotAccepted() throws {
        let data = try line("session_meta", ["id": "session-a"]) + line("event_msg", ["type": "task_complete", "turn_id": "unknown", "last_agent_message": "untrusted"])
        XCTAssertTrue(try CodexSource.parse(data, scope: "local").reports.isEmpty)
    }
}
