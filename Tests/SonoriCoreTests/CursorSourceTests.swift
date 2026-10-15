import XCTest
@testable import SonoriCore

final class CursorSourceTests: XCTestCase {
    let identity = AgentIdentity(source: "cursor", accountScope: "fixture:workspace", stableAgentID: "a")
    let modified = Date(timeIntervalSince1970: 1_700_000_000)
    func row(_ role: String, text: String = "fixture answer") throws -> Data {
        try JSONSerialization.data(withJSONObject: ["role": role, "message": ["content": [["type": "text", "text": text]]]])
    }
    func testExactlyThirtySecondsAndCompleteLastLineWithoutLF() throws {
        let data = try row("user") + Data([10]) + row("assistant")
        XCTAssertTrue(try CursorSource.parse(data, identity: identity, modifiedAt: modified, now: modified.addingTimeInterval(29.999)).reports.isEmpty)
        let complete = try CursorSource.parse(data, identity: identity, modifiedAt: modified, now: modified.addingTimeInterval(30))
        XCTAssertEqual(complete.reports.map(\.text), ["fixture answer"])
        let newline = try CursorSource.parse(data + Data([10]), identity: identity, modifiedAt: modified, now: modified.addingTimeInterval(50))
        XCTAssertEqual(complete.reports.map(\.id), newline.reports.map(\.id))
        XCTAssertEqual(complete.reports.map(\.occurredAt), newline.reports.map(\.occurredAt))
    }
    func testUserToolAndPartialTailNeverComplete() throws {
        for role in ["user", "tool", "system"] {
            let data = try row("assistant") + Data([10]) + row(role)
            XCTAssertTrue(try CursorSource.parse(data, identity: identity, modifiedAt: modified, now: modified.addingTimeInterval(31)).reports.isEmpty)
        }
        let partial = try row("assistant") + Data("\n{\"role\":\"assistant\"".utf8)
        XCTAssertTrue(try CursorSource.parse(partial, identity: identity, modifiedAt: modified, now: modified.addingTimeInterval(31)).reports.isEmpty)
        XCTAssertTrue(try CursorSource.parse(row("assistant"), identity: identity, modifiedAt: modified, now: modified.addingTimeInterval(-1)).reports.isEmpty)
    }
    func testExactPathReadOnlyAndStableWorkspaceIdentity() throws {
        let home = FileManager.default.temporaryDirectory.appendingPathComponent("CursorFixture-\(UUID())")
        defer { try? FileManager.default.removeItem(at: home) }
        let id = UUID().uuidString
        let file = home.appendingPathComponent(".cursor/projects/workspace/agent-transcripts/\(id)/\(id).jsonl")
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        let data = try row("assistant")
        try data.write(to: file)
        try FileManager.default.setAttributes([.modificationDate: modified], ofItemAtPath: file.path)
        let before = SourceReader.revision(file)
        let batch = try CursorSource.read(url: file, scope: "fixture", now: modified.addingTimeInterval(30))
        XCTAssertEqual(batch.identity.stableAgentID, id)
        XCTAssertEqual(batch.identity.accountScope, "fixture:workspace")
        XCTAssertEqual(try Data(contentsOf: file), data)
        XCTAssertEqual(SourceReader.revision(file), before)
        let connection = SourceConnection(path: file.path, scope: batch.identity.accountScope, sessionID: id, source: "cursor")
        XCTAssertEqual(try SourceReader.read(connection, now: modified.addingTimeInterval(30)).reports.first?.id, batch.reports.first?.id)
        XCTAssertThrowsError(try CursorSource.read(url: file, scope: "fixture", expectedIdentity: AgentIdentity(source: "cursor", accountScope: "other", stableAgentID: id)))
        let link = file.deletingLastPathComponent().appendingPathComponent("link.jsonl")
        try FileManager.default.createSymbolicLink(at: link, withDestinationURL: file)
        XCTAssertThrowsError(try CursorSource.read(url: link, scope: "fixture"))
        XCTAssertThrowsError(try CursorSource.read(url: home.appendingPathComponent(".cursor/chats/store.db"), scope: "fixture"))
        XCTAssertFalse(FileManager.default.fileExists(atPath: home.appendingPathComponent(".cursor/hooks.json").path))
    }
    /// Real Cursor transcripts (2026-10) end each turn with `{"type":"turn_ended","status":"success"}`,
    /// a row without `role`. It used to throw `.malformed` and mark the whole platform as failed.
    func testTurnEndedTailIsToleratedAndEndsTurn() throws {
        let marker = Data(#"{"type":"turn_ended","status":"success"}"#.utf8)
        let data = try row("user") + Data([10]) + row("assistant") + Data([10]) + marker + Data([10])
        let quiet = try CursorSource.parse(data, identity: identity, modifiedAt: modified, now: modified.addingTimeInterval(31))
        XCTAssertEqual(quiet.reports.map(\.text), ["fixture answer"])
        // The explicit marker ends the turn without waiting for the 30-second quiet period.
        let immediate = try CursorSource.parse(data, identity: identity, modifiedAt: modified, now: modified.addingTimeInterval(1))
        XCTAssertEqual(immediate.reports.map(\.id), quiet.reports.map(\.id))
        // Adding the marker later keeps the report ID stable (no duplicate narration).
        let before = try CursorSource.parse(try row("user") + Data([10]) + row("assistant") + Data([10]), identity: identity, modifiedAt: modified, now: modified.addingTimeInterval(31))
        XCTAssertEqual(before.reports.map(\.id), quiet.reports.map(\.id))
        // Unknown role-less records mid-transcript are skipped; a trailing message re-opens the turn.
        let reopened = try row("assistant") + Data([10]) + marker + Data([10]) + Data(#"{"type":"future_kind"}"#.utf8) + Data([10]) + row("user") + Data([10])
        XCTAssertTrue(try CursorSource.parse(reopened, identity: identity, modifiedAt: modified, now: modified.addingTimeInterval(1)).reports.isEmpty)
        // Unparseable complete lines are still rejected.
        XCTAssertThrowsError(try CursorSource.parse(Data("not json\n".utf8) + row("assistant"), identity: identity, modifiedAt: modified, now: modified.addingTimeInterval(31)))
    }
    func testReadAcceptsTranscriptEndingWithTurnEnded() throws {
        let home = FileManager.default.temporaryDirectory.appendingPathComponent("CursorTurnEnded-\(UUID())")
        defer { try? FileManager.default.removeItem(at: home) }
        let id = UUID().uuidString
        let file = home.appendingPathComponent(".cursor/projects/workspace/agent-transcripts/\(id)/\(id).jsonl")
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try (try row("user") + Data([10]) + row("assistant") + Data([10]) + Data(#"{"type":"turn_ended","status":"success"}"#.utf8) + Data([10])).write(to: file)
        try FileManager.default.setAttributes([.modificationDate: modified], ofItemAtPath: file.path)
        let connection = SourceConnection(path: file.path, scope: "fixture:workspace", sessionID: id, source: "cursor")
        XCTAssertEqual(try SourceReader.read(connection, now: modified.addingTimeInterval(60)).reports.map(\.text), ["fixture answer"])
    }

    func testResumedSessionWithoutTimestampDoesNotUseFileCreationTime() throws {
        let home = FileManager.default.temporaryDirectory.appendingPathComponent("CursorTime-\(UUID())")
        defer { try? FileManager.default.removeItem(at: home) }
        let id = UUID().uuidString
        let file = home.appendingPathComponent(".cursor/projects/workspace/agent-transcripts/\(id)/\(id).jsonl")
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        let marker = Data("\n{\"type\":\"turn_ended\"}\n".utf8)
        try (row("assistant", text: "old fixture answer") + marker).write(to: file)
        try FileManager.default.setAttributes([.creationDate: modified], ofItemAtPath: file.path)
        let initial = try CursorSource.read(url: file, scope: "fixture", now: modified.addingTimeInterval(60))
        let handle = try FileHandle(forWritingTo: file)
        try handle.seekToEnd()
        try handle.write(contentsOf: row("user", text: "new fixture request") + Data([10])
            + row("assistant", text: "new fixture answer") + marker)
        try handle.close()
        let observed = modified.addingTimeInterval(86_400)
        let resumed = try XCTUnwrap(CursorSource.read(url: file, scope: "fixture", now: observed).reports.first)
        XCTAssertNotEqual(initial.reports.first?.id, resumed.id)
        XCTAssertEqual(resumed.occurredAt, Date(timeIntervalSince1970: 0), "Absent source time must remain unknown")
        XCTAssertEqual(resumed.receivedAt, observed, "Receipt time is separate from source time")
    }
}
