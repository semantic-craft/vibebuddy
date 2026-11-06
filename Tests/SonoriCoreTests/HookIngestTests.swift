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
    func testDSHFileEnvelopeKeepsCompletionIdentityAndPhase() throws {
        let fields: [String: Any] = ["kind": "completion", "hook_event_name": "Stop",
                                    "session_id": "file-session", "completion_id": "turn:7",
                                    "last_assistant_message": "File completion", "cwd": "/fixture/project"]
        let completed = try XCTUnwrap(HookPayload.decode(JSONSerialization.data(withJSONObject: fields), agent: "deepseek-harness"))
        XCTAssertEqual(completed.nativeID, "hook:turn:7")
        XCTAssertEqual(completed.text, "File completion")
        XCTAssertEqual(completed.phase, .finished)
        var start = fields; start["kind"] = "start"; start["hook_event_name"] = "UserPromptSubmit"
        start.removeValue(forKey: "last_assistant_message")
        let started = try XCTUnwrap(HookPayload.decode(JSONSerialization.data(withJSONObject: start), agent: "deepseek-harness"))
        XCTAssertEqual(started.nativeID, "start:turn:7")
        XCTAssertEqual(started.phase, .started)
    }
    func testSupportedAgentsRetryExactlyOnce() throws {
        try withStore { store, url in
            try store.update { var prefs = SourcePreferences(); prefs.setEnabled(platform: "deepseek-harness", true); $0.sourcePreferences = prefs }
            for agent in ["codex", "deepseek-harness"] {
                let completion = try fixture(agent)
                XCTAssertEqual(.received(1), try HookIngest.receive(completion, in: store, roots: roots, silent: true))
                XCTAssertEqual(.duplicate, try HookIngest.receive(completion, in: store, roots: roots, silent: true))
            }
            XCTAssertEqual(store.snapshot.reports.count, 2)
            XCTAssertTrue(store.snapshot.queue.isEmpty)
            XCTAssertTrue(store.snapshot.reports.allSatisfy { $0.requirementContext == "Synthetic requirement" })
        }
    }
    func testCrossSourceBothOrdersCollapseToOneReport() throws {
        for source in ["codex"] { for hookFirst in [true, false] {
            try withStore { store, url in
                let completion = try fixture(source)
                let id = AgentIdentity(source: source, accountScope: roots.scope(for: source), stableAgentID: completion.session)
                try store.save(AgentProfile(id: id, name: "Fixture", voice: store.defaultVoice))
                let file = Report(nativeID: completion.nativeID, agent: id, text: completion.text, occurredAt: completion.occurredAt, sourceStatus: "Fixture completion")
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
                XCTAssertFalse(try store.receive(file, historical: true))
                XCTAssertEqual(.duplicate, try HookIngest.receive(completion, in: store, roots: roots, silent: true))
                XCTAssertEqual(store.snapshot.reports.count, 1)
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
    func testConflictAndDisabledSourceDoNotOverwrite() throws {
        try withStore { store, _ in
            _ = try HookIngest.receive(fixture("codex"), in: store, roots: roots, silent: true)
            XCTAssertThrowsError(try HookIngest.receive(fixture("codex", text: "Conflicting result"), in: store, roots: roots))
            try store.update { $0.sourcePreferences = SourcePreferences(); $0.sourcePreferences?.hookDisabledSources = ["codex"] }
            XCTAssertEqual(.disabled, try HookIngest.receive(fixture("codex", id: "turn-two"), in: store, roots: roots))
            XCTAssertEqual(store.snapshot.reports.count, 1)
        }
    }
    /// Before the start line, a turn start was never queued and so could not linger; with it, a
    /// start still waiting when the same session's result arrives would be spoken after the
    /// result. The start must leave the queue, and the result must still be queued.
    func testResultSupersedesTheSessionsQueuedStartButNotOnePlaying() throws {
        try withStore { store, _ in
            try store.update { $0.automatic = true; $0.paused = false }
            var start = try fixture("codex", event: "UserPromptSubmit", id: "turn-one")
            XCTAssertEqual(start.phase, .started)
            XCTAssertEqual(.received(1), try HookIngest.receive(start, in: store, roots: roots))
            XCTAssertEqual(store.snapshot.queue.map(\.phase), [.started])
            XCTAssertEqual(try XCTUnwrap(store.snapshot.queue.first).preparedText, "收到，开始处理。", "spoken as is, no preparation")
            XCTAssertEqual(try XCTUnwrap(store.snapshot.queue.first).tier, .milestone, "a start has no keywords to match; it is spoken")
            XCTAssertEqual(.received(1), try HookIngest.receive(fixture("codex", id: "turn-one"), in: store, roots: roots))
            XCTAssertEqual(store.snapshot.queue.map(\.phase), [nil], "the waiting start left the queue")
            XCTAssertEqual(store.snapshot.reports.first { $0.phase == .started }?.playback, .skipped)

            start.nativeID = "start:turn-two"; start.session = "another-session"
            XCTAssertEqual(.received(1), try HookIngest.receive(start, in: store, roots: roots))
            let job = try XCTUnwrap(store.snapshot.queue.last)
            try store.started(job)
            var finished = try fixture("codex", id: "turn-two"); finished.session = "another-session"
            XCTAssertEqual(.received(1), try HookIngest.receive(finished, in: store, roots: roots))
            XCTAssertTrue(store.snapshot.queue.contains { $0.id == job.id }, "a start already playing is left alone")
        }
    }
    /// The start line is Sonori's own text, so its language has to follow the speaker: a Japanese
    /// reading gets the Japanese line (the plan refuses non-Japanese text for a Japanese voice), and
    /// a persona with 「开场」 lines lends its tone.
    func testStartLineFollowsReadingLanguageAndPersona() throws {
        let catalog = PersonaLibraryLoader.bundled()
        let identity = AgentIdentity(source: "codex", accountScope: "local:fixture:codex", stableAgentID: "s")
        var report = Report(nativeID: "start:t", agent: identity, text: "收到，开始处理。", occurredAt: .now); report.phase = .started
        var profile = AgentProfile(id: identity, name: "Codex", voice: VoiceProfile(voiceID: "Aoede", language: "ja-JP", provider: "gemini"))
        var reading = ReadingSettings(); reading.summary = true; reading.language = .ja; profile.reading = reading
        let japanese = SpeechJob(report: report, profile: profile, automatic: true, personas: catalog)
        XCTAssertEqual(japanese.preparedText, "了解しました。始めます。")
        XCTAssertEqual(japanese.reading?.summary, false)
        profile.reading = nil; profile.voice.style = "coquettish"
        let sweet = SpeechJob(report: report, profile: profile, automatic: true, personas: catalog)
        XCTAssertEqual(sweet.preparedText, "はーい、今から始めるね。", "no reading language: the voice's own, in the persona's words")
        profile.voice = VoiceProfile(voiceID: "x", language: "zh-CN", provider: "system"); profile.voice.style = "serious"
        let plain = SpeechJob(report: report, profile: profile, automatic: true, personas: catalog)
        XCTAssertTrue(try XCTUnwrap(catalog["serious"]?.openings[.chinese]).contains(try XCTUnwrap(plain.preparedText)))
        XCTAssertEqual(SpeechJob(report: report, profile: profile, automatic: true).preparedText, "收到，开始处理。", "unknown persona reads plainly")
    }
    func testLifecycleMissingTextAndMalformedPayload() throws {
        XCTAssertNil(try HookPayload.decode(Data(#"{"hook_event_name":"SessionStart","session_id":"fixture"}"#.utf8), agent: "codex"))
        XCTAssertNil(try HookPayload.decode(Data(#"{"hook_event_name":"Stop","session_id":"fixture"}"#.utf8), agent: "codex"))
        XCTAssertThrowsError(try HookPayload.decode(Data(#"{"hook_event_name":"Stop","session_id":"fixture","last_assistant_message":"no stable ID"}"#.utf8), agent: "codex"))
        XCTAssertThrowsError(try HookPayload.decode(Data(repeating: 32, count: HookPayload.maximumBytes + 1), agent: "codex"))
        XCTAssertThrowsError(try HookPayload.decode(Data("[]".utf8), agent: "codex"))
    }
    func testUnsupportedSourceCannotBeRelabeledByPayload() throws {
        let body = Data(#"{"hook_event_name":"afterAgentResponse","conversation_id":"fixture","generation_id":"g1","text":"Synthetic result"}"#.utf8)
        for agent in ["claude", "gemini", "", "unknown", "cursor", "opencode"] {
            XCTAssertThrowsError(try HookPayload.decode(body, agent: agent)) { error in
                guard case HookFailure.unsupported = error else { return XCTFail("Expected unsupported source") }
            }
        }
        // zcode is registered: its payloads decode, they cannot be used to relabel onto a
        // retired platform either.
        let zcode = Data(#"{"hook_event_name":"Stop","session_id":"fixture","turnId":"t","responseText":"done"}"#.utf8)
        XCTAssertNotNil(try HookPayload.decode(zcode, agent: "zcode"))
    }
    func testGeminiCLIIsRetired() throws {
        let body = Data(#"{"hook_event_name":"AfterAgent","session_id":"fixture","timestamp":"2026-10-14T00:00:00Z","prompt_response":"Synthetic response"}"#.utf8)
        XCTAssertThrowsError(try HookPayload.decode(body, agent: "gemini"))
        XCTAssertNil(Platform.named("gemini"))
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
