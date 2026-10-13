import XCTest
@testable import SonoriCore

/// Fixture rows mirror the shape of real Grok Build `chat_history.jsonl` (2026-10, chat_format_version 1).
final class GrokBuildSourceTests: XCTestCase {
    let session = "01a13461-53fc-7b31-97f9-d1a2d494762d"
    var identity: AgentIdentity { AgentIdentity(source: "grok-build", accountScope: "fixture:ws", stableAgentID: session) }
    func line(_ object: [String: Any]) throws -> Data { try JSONSerialization.data(withJSONObject: object) + Data([10]) }
    func transcript(final: [String: Any]) throws -> Data {
        try line(["type": "system", "content": "fixture system"])
            + line(["type": "user", "content": [["type": "text", "text": "<system-reminder>skills</system-reminder>"]], "synthetic_reason": "system_reminder"])
            + line(["type": "user", "content": [["type": "text", "text": "修复对齐"]], "prompt_index": 0])
            + line(["type": "reasoning", "id": "rs_1", "summary": [], "encrypted_content": "opaque", "status": "completed"])
            + line(["type": "assistant", "content": "我先看代码。", "tool_calls": [["id": "call-1", "name": "read_file", "arguments": "{}"]]])
            + line(["type": "tool_result", "tool_call_id": "call-1", "content": "file"])
            + line(final)
    }
    func testFinalAssistantWithoutToolCallsCompletesTurn() throws {
        let data = try transcript(final: ["type": "assistant", "content": "改好了。", "model_id": "grok-build"])
        let batch = try GrokBuildSource.parse(data, identity: identity)
        XCTAssertEqual(batch.reports.map(\.text), ["改好了。"])
        XCTAssertEqual(batch.reports.first?.requirementContext, "修复对齐")
        XCTAssertEqual(batch.reports.first?.occurredAt.timeIntervalSince1970 ?? 0, 1_791_880_156.156, accuracy: 0.001)
        // Re-reading after unrelated trailing records keeps the same report ID.
        let more = data + (try line(["type": "reasoning", "summary": []])) + (try line(["type": "future_kind", "x": 1]))
        XCTAssertEqual(try GrokBuildSource.parse(more, identity: identity).reports.map(\.id), batch.reports.map(\.id))
    }
    func testToolCallsToolResultsAndPartialTailNeverComplete() throws {
        XCTAssertTrue(try GrokBuildSource.parse(transcript(final: ["type": "assistant", "content": "继续", "tool_calls": [["id": "c"]]]), identity: identity).reports.isEmpty)
        XCTAssertTrue(try GrokBuildSource.parse(transcript(final: ["type": "tool_result", "content": "x"]), identity: identity).reports.isEmpty)
        let partial = try transcript(final: ["type": "assistant", "content": "完成"]) + Data(#"{"type":"user","con"#.utf8)
        XCTAssertEqual(try GrokBuildSource.parse(partial, identity: identity).reports.map(\.text), ["完成"])
        XCTAssertThrowsError(try GrokBuildSource.parse(Data("garbage\n".utf8), identity: identity))
    }
    func testExactPathDiscoveryAndRead() throws {
        let home = FileManager.default.temporaryDirectory.appendingPathComponent("GrokBuild-\(UUID())")
        defer { try? FileManager.default.removeItem(at: home) }
        let roots = SourceRoots(home: home, localScope: "fixture")
        let dir = roots.directory(.grokBuild).appendingPathComponent("%2FUsers%2Ffixture%2Fsonori/\(session)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let file = dir.appendingPathComponent("chat_history.jsonl")
        try transcript(final: ["type": "assistant", "content": "done"]).write(to: file)
        try Data(#"{"info":{"cwd":"/Users/fixture/sonori"},"session_summary":""}"#.utf8).write(to: dir.appendingPathComponent("summary.json"))
        try Data("must not be read".utf8).write(to: roots.directory(.grokBuild).appendingPathComponent("session_search.sqlite"))
        try Data("{}".utf8).write(to: home.appendingPathComponent(".grok/auth.json"))
        var prefs = SourcePreferences(); prefs.automaticDiscovery = true; prefs.setEnabled(.grokBuild, true)
        let candidates = SourceDiscovery.scan(roots: roots, preferences: prefs).candidates
        XCTAssertEqual(candidates.map(\.identity.source), ["grok-build"])
        let candidate = try XCTUnwrap(candidates.first)
        XCTAssertEqual(candidate.identity.accountScope, "fixture:grok-build:%2FUsers%2Ffixture%2Fsonori")
        XCTAssertEqual(candidate.name, "Grok Build · sonori")
        let connection = SourceConnection(path: candidate.url.path, scope: candidate.identity.accountScope, sessionID: candidate.identity.stableAgentID, source: "grok-build")
        let batch = try SourceReader.read(connection)
        XCTAssertEqual(batch.reports.map(\.text), ["done"]); XCTAssertEqual(batch.displayName, "sonori")
        XCTAssertEqual(try SourceReader.readSelected(candidate.url, source: "grok-build", roots: roots).identity, candidate.identity)
        XCTAssertThrowsError(try GrokBuildSource.read(url: home.appendingPathComponent(".grok/auth.json"), scope: "fixture"))
    }
}
