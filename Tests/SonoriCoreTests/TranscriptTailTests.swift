import XCTest
@testable import SonoriCore

final class TranscriptTailTests: XCTestCase {
    func directory() throws -> URL {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriTail-\(UUID())")
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        return url
    }
    func row(_ value: [String: Any]) throws -> Data { try JSONSerialization.data(withJSONObject: value) + Data([10]) }
    func testUTF8CutAndOversizedRecordAreNeverDecoded() throws {
        let root = try directory(); defer { try? FileManager.default.removeItem(at: root) }
        let file = root.appendingPathComponent("fixture.jsonl")
        let suffix = try row(["type": "assistant", "content": "完整中文😀"])
        let data = try row(["type": "reasoning", "content": String(repeating: "中😀", count: 30_000)]) + suffix
        try data.write(to: file)
        let window = try TranscriptTail.read(file)
        XCTAssertLessThanOrEqual(window.data.count, 128 * 1024)
        XCTAssertEqual(window.data, suffix)
        XCTAssertEqual(window.offset, UInt64(data.count - suffix.count))
        XCTAssertTrue(window.truncated)
        try Data(repeating: 120, count: 200_000).write(to: file)
        XCTAssertTrue(try TranscriptTail.read(file).data.isEmpty)
    }
    func testSubsequentReadIncludesEntireBurstBeyondTailBudget() throws {
        let root = try directory(); defer { try? FileManager.default.removeItem(at: root) }
        let file = root.appendingPathComponent("burst.jsonl")
        var data = try row(["type": "reasoning", "content": String(repeating: "x", count: 150_000)])
        data += try row(["type": "assistant", "content": "baseline"])
        try data.write(to: file)
        XCTAssertLessThanOrEqual(try TranscriptTail.read(file).data.count, TranscriptTail.limit)
        let completion = try row(["type": "assistant", "content": "must survive"])
        data += completion
        data += try row(["type": "reasoning", "content": String(repeating: "x", count: 200_000)])
        try data.write(to: file)
        let next = try TranscriptTail.read(file)
        XCTAssertNotNil(next.data.range(of: completion))
        XCTAssertGreaterThan(next.data.count, TranscriptTail.limit)
    }

    func testCursorIDSurvivesMovingWindowMarkerAndRestart() throws {
        let root = try directory(); defer { try? FileManager.default.removeItem(at: root) }
        let session = UUID().uuidString
        let file = root.appendingPathComponent(".cursor/projects/ws/agent-transcripts/\(session)/\(session).jsonl")
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        var data = try row(["role": "user", "message": ["content": String(repeating: "中", count: 60_000)]])
        data += try row(["role": "assistant", "message": ["content": [["type": "text", "text": "完成"]]]])
        data += try row(["type": "turn_ended"])
        try data.write(to: file)
        let first = try CursorSource.read(url: file, scope: "fixture")
        XCTAssertEqual(first.reports.count, 1)
        XCTAssertNil(first.reports.first?.requirementContext)
        data += try row(["type": "turn_ended", "padding": String(repeating: "x", count: 4000)])
        try data.write(to: file)
        let second = try CursorSource.read(url: file, scope: "fixture")
        XCTAssertEqual(first.reports.map(\.id), second.reports.map(\.id))
        XCTAssertEqual(first.reports.map(\.occurredAt), second.reports.map(\.occurredAt))
        XCTAssertEqual(try XCTUnwrap(second.reports.first).sourceTimeUnknown, true)
        XCTAssertEqual(second.reports.first?.occurredAt, Date(timeIntervalSince1970: 0))
        data += Data(#"{"role":"user","message":"#.utf8)
        try data.write(to: file)
        XCTAssertTrue(try CursorSource.read(url: file, scope: "fixture").reports.isEmpty)
    }
    func testCodexTailCompletionWithoutStartAndChangedIdentity() throws {
        let root = try directory(); defer { try? FileManager.default.removeItem(at: root) }
        let file = root.appendingPathComponent("rollout.jsonl")
        var data = try row(["type": "session_meta", "payload": ["id": "fixture"]])
        data += try row(["type": "event_msg", "timestamp": "2026-10-14T00:00:00Z", "payload": ["type": "task_started", "turn_id": "one"]])
        data += try row(["type": "response_item", "payload": ["role": "assistant", "content": String(repeating: "工具输出😀", count: 30_000)]])
        data += try row(["type": "event_msg", "timestamp": "2026-10-14T00:00:10Z", "payload": ["type": "task_complete", "turn_id": "one", "last_agent_message": "完成"]])
        try data.write(to: file)
        XCTAssertEqual(try CodexSource.read(url: file, scope: "fixture", expectedSession: "fixture").reports.map(\.text), ["完成"])
        XCTAssertThrowsError(try CodexSource.read(url: file, scope: "fixture", expectedSession: "other"))
        data += try row(["type": "event_msg", "timestamp": "2026-10-14T00:00:11Z", "payload": ["type": "turn_aborted", "turn_id": "one"]])
        try data.write(to: file)
        XCTAssertTrue(try CodexSource.read(url: file, scope: "fixture").reports.isEmpty)
    }
    func testGrokBuildOffsetStableAndPartialAppendDoesNotReplayPreviousTurn() throws {
        let root = try directory(); defer { try? FileManager.default.removeItem(at: root) }
        let session = "019d8a00-1234-7000-8000-123456789abc"
        let file = root.appendingPathComponent(".grok/sessions/ws/\(session)/chat_history.jsonl")
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        var data = try row(["type": "reasoning", "content": String(repeating: "x", count: 150_000)])
        data += try row(["type": "assistant", "content": "完成"])
        try data.write(to: file)
        let first = try GrokBuildSource.read(url: file, scope: "fixture")
        XCTAssertEqual(first.reports.count, 1)
        data += try row(["type": "future", "padding": String(repeating: "x", count: 3000)])
        try data.write(to: file)
        XCTAssertEqual(try GrokBuildSource.read(url: file, scope: "fixture").reports.map(\.id), first.reports.map(\.id))
        data += Data(#"{"type":"user","content":"#.utf8)
        try data.write(to: file)
        XCTAssertTrue(try GrokBuildSource.read(url: file, scope: "fixture").reports.isEmpty)
    }
}
