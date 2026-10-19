import XCTest
@testable import SonoriCore

@MainActor final class HookIngestTests: XCTestCase {
    private let roots = SourceRoots(home: URL(fileURLWithPath: "/fixture"), localScope: "local:fixture")
    private func fixture(_ agent: String, event: String = "Stop", id: String = "turn-one", text: String = "Synthetic completion") throws -> HookCompletion {
        let fields: [String: Any] = ["hook_event_name": event, "session_id": "synthetic-session", "turn_id": id,
                                    "last_assistant_message": text, "requirement_context": "Synthetic requirement", "timestamp": "2026-10-14T00:00:00Z"]
        return try XCTUnwrap(HookPayload.decode(JSONSerialization.data(withJSONObject: fields), agent: agent))
    }
    private func withStore(_ test: (InboxStore, URL) throws -> Void) throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriHookTest-\(UUID())")
        defer { try? FileManager.default.removeItem(at: directory) }
        let url = directory.appendingPathComponent("inbox.json")
        try test(InboxStore(url: url), url)
    }
    func testSupportedAgentsRetryAndReopenExactlyOnce() throws {
        try withStore { store, url in
            for agent in ["codex", "cursor", "opencode"] {
                let completion = try fixture(agent)
                XCTAssertEqual(.received(1), try HookIngest.receive(completion, in: store, roots: roots, silent: true))
                XCTAssertEqual(.duplicate, try HookIngest.receive(completion, in: store, roots: roots, silent: true))
            }
            XCTAssertEqual(store.snapshot.reports.count, 3)
            XCTAssertTrue(store.snapshot.queue.isEmpty)
            let reopened = try InboxStore(url: url)
            for agent in ["codex", "cursor", "opencode"] {
                XCTAssertEqual(.duplicate, try HookIngest.receive(fixture(agent), in: reopened, roots: roots, silent: true))
            }
            XCTAssertEqual(reopened.snapshot.reports.count, 3)
            XCTAssertTrue(reopened.snapshot.reports.allSatisfy { $0.requirementContext == "Synthetic requirement" })
        }
    }
    func testCrossSourceBothOrdersAndAliasSurvivesRestart() throws {
        for source in ["codex"] { for hookFirst in [true, false] {
            try withStore { store, url in
                let completion = try fixture(source)
                let id = AgentIdentity(source: source, accountScope: roots.scope(source == "codex" ? .codex : .cursor) + (source == "cursor" ? ":fixture-workspace" : ""), stableAgentID: completion.session)
                try store.save(AgentProfile(id: id, name: "Fixture", voice: store.defaultVoice))
                let file = Report(nativeID: source == "codex" ? completion.nativeID : "byte:10:fixture", agent: id, text: completion.text, occurredAt: completion.occurredAt, sourceStatus: "File completion")
                if hookFirst {
                    XCTAssertEqual(.received(1), try HookIngest.receive(completion, in: store, roots: roots, silent: true))
                    XCTAssertFalse(try store.receive(file, historical: true))
                } else {
                    if !store.snapshot.agents.contains(where: { $0.id == file.agent }) {
                        try store.save(AgentProfile(id: file.agent, name: "Fixture", voice: store.defaultVoice))
                    }
                    XCTAssertTrue(try store.receive(file, historical: true))
                    XCTAssertEqual(.duplicate, try HookIngest.receive(completion, in: store, roots: roots, silent: true))
                }
                let reopened = try InboxStore(url: url)
                XCTAssertFalse(try reopened.receive(file, historical: true))
                XCTAssertEqual(.duplicate, try HookIngest.receive(completion, in: reopened, roots: roots, silent: true))
                XCTAssertEqual(reopened.snapshot.reports.count, 1)
            }
        }}
    }
    func testIdenticalTextDifferentTurnsAndDifferentSessionsAreNotCollapsed() throws {
        try withStore { store, _ in
            XCTAssertEqual(.received(1), try HookIngest.receive(fixture("codex", id: "first"), in: store, roots: roots, silent: true))
            XCTAssertEqual(.received(1), try HookIngest.receive(fixture("codex", id: "second"), in: store, roots: roots, silent: true))
            var another = try fixture("codex"); another.session = "different-session"
            XCTAssertEqual(.received(1), try HookIngest.receive(another, in: store, roots: roots, silent: true))
            XCTAssertEqual(store.snapshot.reports.count, 3)
        }
    }
    func testCursorTranscriptAnchorsHookWithoutTimestampInBothOrders() throws {
        for hookFirst in [true, false] {
            try withStore { store, url in
                let home = url.deletingLastPathComponent().appendingPathComponent("home")
                let privateHome = URL(fileURLWithPath: home.path.hasPrefix("/var/") ? "/private" + home.path : home.path)
                let roots = SourceRoots(home: privateHome, localScope: "local:fixture")
                let session = UUID().uuidString
                let folder = roots.directory(.cursor).appendingPathComponent("workspace/agent-transcripts/\(session)")
                try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
                let path = folder.appendingPathComponent(session + ".jsonl")
                try Data((#"{"role":"assistant","message":{"content":[{"type":"text","text":"Synthetic cursor final"}]}}"# + "\n").utf8).write(to: path)
                let body = try JSONSerialization.data(withJSONObject: ["hook_event_name":"afterAgentResponse", "conversation_id":session,
                    "generation_id":"generation-1", "text":"Synthetic cursor final", "transcript_path":path.path])
                let completion = try XCTUnwrap(HookPayload.decode(body, agent: "cursor"))
                let file = try XCTUnwrap(CursorSource.read(url: path, scope: roots.scope(.cursor), now: Date().addingTimeInterval(31)).reports.first)
                if hookFirst {
                    XCTAssertEqual(.received(1), try HookIngest.receive(completion, in: store, roots: roots, silent: true))
                    XCTAssertFalse(try store.receive(file, historical: true))
                } else {
                    if !store.snapshot.agents.contains(where: { $0.id == file.agent }) {
                        try store.save(AgentProfile(id: file.agent, name: "Fixture", voice: store.defaultVoice))
                    }
                    XCTAssertTrue(try store.receive(file, historical: true))
                    XCTAssertEqual(.duplicate, try HookIngest.receive(completion, in: store, roots: roots, silent: true))
                }
                let reopened = try InboxStore(url: url)
                XCTAssertEqual(.duplicate, try HookIngest.receive(completion, in: reopened, roots: roots, silent: true))
                XCTAssertEqual(reopened.snapshot.reports.count, 1)
                XCTAssertEqual(reopened.snapshot.reports.first?.sourceTimeUnknown, true)
                try reopened.cleanUpHistory(now: .now)
                XCTAssertEqual(reopened.snapshot.reports.count, 1)
            }
        }
    }
    func testConflictAndDisabledSourceDoNotOverwrite() throws {
        try withStore { store, _ in
            _ = try HookIngest.receive(fixture("codex"), in: store, roots: roots, silent: true)
            XCTAssertThrowsError(try HookIngest.receive(fixture("codex", text: "Conflicting result"), in: store, roots: roots))
            try store.update { $0.sourcePreferences = SourcePreferences(); $0.sourcePreferences?.hookDisabledSources = ["opencode"] }
            XCTAssertEqual(.disabled, try HookIngest.receive(fixture("opencode"), in: store, roots: roots))
            XCTAssertEqual(store.snapshot.reports.count, 1)
        }
    }
    func testLifecycleMissingTextAndMalformedPayload() throws {
        XCTAssertNil(try HookPayload.decode(Data(#"{"hook_event_name":"SessionStart","session_id":"fixture"}"#.utf8), agent: "codex"))
        XCTAssertNil(try HookPayload.decode(Data(#"{"hook_event_name":"Stop","session_id":"fixture"}"#.utf8), agent: "opencode"))
        XCTAssertThrowsError(try HookPayload.decode(Data(#"{"hook_event_name":"Stop","session_id":"fixture","last_assistant_message":"no stable ID"}"#.utf8), agent: "codex"))
        XCTAssertThrowsError(try HookPayload.decode(Data(repeating: 32, count: HookPayload.maximumBytes + 1), agent: "codex"))
        XCTAssertThrowsError(try HookPayload.decode(Data("[]".utf8), agent: "codex"))
    }
    func testUnsupportedSourceCannotBeRelabeledByPayload() throws {
        let body = Data(#"{"hook_event_name":"afterAgentResponse","conversation_id":"fixture","generation_id":"g1","text":"Synthetic result"}"#.utf8)
        for agent in ["claude", "gemini", "", "unknown"] {
            XCTAssertThrowsError(try HookPayload.decode(body, agent: agent)) { error in
                guard case HookFailure.unsupported = error else { return XCTFail("Expected unsupported source") }
            }
        }
    }
    func testGeminiCLIIsRetired() throws {
        let body = Data(#"{"hook_event_name":"AfterAgent","session_id":"fixture","timestamp":"2026-10-14T00:00:00Z","prompt_response":"Synthetic response"}"#.utf8)
        XCTAssertThrowsError(try HookPayload.decode(body, agent: "gemini"))
        XCTAssertFalse(SourcePreferences.hookSources.contains("gemini"))
    }
}

final class HookHTTPTests: XCTestCase {
    let token = String(repeating: "t", count: 64)
    func request(_ extra: String = "", token: String? = nil, body: String = "{}") -> Data {
        Data("POST /hook?agent=codex HTTP/1.1\r\nAuthorization: Bearer \(token ?? self.token)\r\nContent-Length: \(body.utf8.count)\r\n\(extra)\r\n\(body)".utf8)
    }
    func testAuthenticatedAndPartialRequest() {
        let data = request()
        if case .request(let value) = HookHTTP.parse(data, tokens: [token]) { XCTAssertEqual(value.agent, "codex") } else { XCTFail() }
        if case .incomplete = HookHTTP.parse(data.dropLast(), tokens: [token]) {} else { XCTFail() }
    }
    func testUnauthorizedOriginChunkingDuplicatesAndOversizeRejected() {
        let cases: [(Data, Int)] = [(request(token: "wrong"),401), (request("Origin: http://example.com\r\n"),403),
            (request("Transfer-Encoding: chunked\r\n"),403), (request("Content-Length: 2\r\n"),400),
            (Data(repeating: 65, count: 8193),431), (request()+Data("extra".utf8),400),
            (Data(repeating: 65, count: HookPayload.maximumBytes+8193),413)]
        for (data, expected) in cases {
            if case .rejected(let actual) = HookHTTP.parse(data, tokens: [token]) { XCTAssertEqual(actual, expected) } else { XCTFail() }
        }
    }
}
