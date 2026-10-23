import XCTest
@testable import SonoriCore

/// Payloads follow antigravity.google/docs/hooks (camelCase, no event name, no text); transcript
/// lines follow the step records the App's own conversation-log notes describe (`step_index`,
/// `type`, `source`, `content`, `truncated_fields`). The fixture home is temporary: no real
/// `~/.gemini` is read.
@MainActor final class AntigravityHookTests: XCTestCase {
    private func temporary() -> URL {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriAntigravity-\(UUID())")
        addTeardownBlock { try? FileManager.default.removeItem(at: url) }
        return url
    }
    private let conversation = "6a5aaa4a-ee6d-4fab-bb92-b06f6e6a0f26"
    private func writeTranscript(_ home: URL, app: String = "antigravity-ide", name: String = "transcript.jsonl", _ records: [[String: Any]]) throws -> URL {
        let logs = home.appendingPathComponent(".gemini/\(app)/brain/\(conversation)/.system_generated/logs")
        try FileManager.default.createDirectory(at: logs, withIntermediateDirectories: true)
        // Each line is one step, numbered by its place in the trajectory.
        let lines = try records.enumerated().map { index, record in
            var record = record
            if record["step_index"] == nil { record["step_index"] = index }
            return String(decoding: try JSONSerialization.data(withJSONObject: record), as: UTF8.self)
        }
        let url = logs.appendingPathComponent(name)
        try Data((lines.joined(separator: "\n") + "\n").utf8).write(to: url)
        return url
    }
    private func user(_ text: String) -> [String: Any] { ["type": "USER_INPUT", "source": "USER_EXPLICIT", "content": "<USER_REQUEST>\n\(text)\n</USER_REQUEST>"] }
    private func planner(_ text: String) -> [String: Any] { ["type": "PLANNER_RESPONSE", "source": "MODEL", "content": text] }
    private func tool(_ text: String) -> [String: Any] { ["type": "GENERIC", "source": "MODEL", "content": text] }
    private func narration(_ text: String) -> [String: Any] { planner(text).merging(["tool_calls": [["name": "run_command"]]]) { $1 } }
    private func truncated(_ record: [String: Any]) -> [String: Any] { record.merging(["truncated_fields": ["content"]]) { $1 } }
    private func payload(_ transcript: URL, event: String, extra: [String: Any] = [:]) throws -> HookCompletion? {
        var object: [String: Any] = ["conversationId": conversation, "workspacePaths": ["/fixture/project"], "transcriptPath": transcript.path,
                                     "artifactDirectoryPath": "/fixture/artifacts", "modelName": "fixture-model"]
        for (key, value) in extra { object[key] = value }
        return try HookPayload.decode(JSONSerialization.data(withJSONObject: object), agent: "antigravity", event: event, home: home(of: transcript))
    }
    private func home(of transcript: URL) -> URL {
        var url = transcript
        while url.lastPathComponent != ".gemini" { url = url.deletingLastPathComponent() }
        return url.deletingLastPathComponent()
    }

    func testTurnStartAndFinishComeFromTheTranscriptAndRepeatedInvocationsCollapse() throws {
        let home = temporary()
        let store = try InboxStore(url: home.appendingPathComponent("inbox.json"))
        let roots = SourceRoots(home: home, localScope: "local:fixture")
        try store.update { var prefs = SourcePreferences(); prefs.setEnabled(platform: "antigravity", true); $0.sourcePreferences = prefs }
        var records: [[String: Any]] = [user("old request"), planner("Old reply."), user("Refactor the parser")]
        let transcript = try writeTranscript(home, records)

        // Every PreInvocation of the turn names the same start; the store keeps one.
        let start = try XCTUnwrap(try payload(transcript, event: "PreInvocation", extra: ["invocationNum": 0, "initialNumSteps": 3]))
        XCTAssertEqual(start.phase, .started)
        XCTAssertEqual(start.context, "Refactor the parser")
        XCTAssertEqual(start.workspace, "/fixture/project")
        XCTAssertEqual(.received(1), try HookIngest.receive(start, in: store, roots: roots, silent: true))
        records += [planner("Let me look."), tool("file contents")]
        _ = try writeTranscript(home, records)
        let again = try XCTUnwrap(try payload(transcript, event: "PreInvocation", extra: ["invocationNum": 1, "initialNumSteps": 5]))
        XCTAssertEqual(.duplicate, try HookIngest.receive(again, in: store, roots: roots, silent: true))

        // A run ended by an error has no final reply: the Stop is acknowledged, the narration is not invented into one.
        XCTAssertNil(try payload(transcript, event: "Stop", extra: ["executionNum": 1, "terminationReason": "error", "fullyIdle": true, "error": "boom"]))

        // The final reply is the trailing run of planner records; the earlier narration is not read out.
        records += [planner("Done. The parser now"), planner("handles nested lists.")]
        _ = try writeTranscript(home, records)
        let finish = try XCTUnwrap(try payload(transcript, event: "Stop", extra: ["executionNum": 1, "terminationReason": "NO_TOOL_CALL", "fullyIdle": false]))
        XCTAssertEqual(finish.phase, .finished)
        XCTAssertEqual(finish.text, "Done. The parser now\nhandles nested lists.")
        XCTAssertEqual(finish.context, "Refactor the parser")
        XCTAssertEqual(.received(1), try HookIngest.receive(finish, in: store, roots: roots, silent: true))
        let idle = try XCTUnwrap(try payload(transcript, event: "Stop", extra: ["executionNum": 1, "terminationReason": "NO_TOOL_CALL", "fullyIdle": true]))
        XCTAssertEqual(.duplicate, try HookIngest.receive(idle, in: store, roots: roots, silent: true), "the fullyIdle follow-up of the same turn is not spoken twice")
        XCTAssertEqual(store.snapshot.reports.filter { $0.phase != .started }.count, 1)
        XCTAssertEqual(store.snapshot.reports.first?.agent.stableAgentID, conversation)

        // Other lifecycle events and payloads without a transcript are not completions.
        XCTAssertNil(try payload(transcript, event: "PostInvocation"))
        XCTAssertThrowsError(try HookPayload.decode(JSONSerialization.data(withJSONObject: ["conversationId": conversation]), agent: "antigravity", event: "Stop", home: home))
    }

    func testOnlyTheTextTheModelEndedTheRunOnIsItsReply() throws {
        let home = temporary()
        // Narration that came with a tool call is not the reply, whatever ended the run.
        let transcript = try writeTranscript(home, [user("Fix the build"), narration("Let me look."), tool("build log")])
        XCTAssertNil(try payload(transcript, event: "Stop", extra: ["executionNum": 1, "terminationReason": "TERMINAL_STEP_TYPE", "fullyIdle": true]))
        // Nor is an answer the user stopped, a limit cut short or a failure ended.
        _ = try writeTranscript(home, [user("Fix the build"), narration("Let me look."), tool("build log"), planner("The build fails in")])
        for reason in ["USER_CANCELED", "HALTED_STEP", "ERROR", "MAX_INVOCATIONS", "MAX_TOKEN_BUDGET_EXCEEDED", "max_steps_exceeded"] {
            XCTAssertNil(try payload(transcript, event: "Stop", extra: ["executionNum": 1, "terminationReason": reason, "fullyIdle": true, "error": ""]), reason)
        }
        _ = try writeTranscript(home, [user("Fix the build"), narration("Let me look."), tool("build log"), planner("Fixed: the linker flag was missing.")])
        XCTAssertEqual(try payload(transcript, event: "Stop", extra: ["executionNum": 1, "terminationReason": "NO_TOOL_CALL", "fullyIdle": true])?.text,
                       "Fixed: the linker flag was missing.")
    }

    func testTheSamePromptTypedAgainIsItsOwnTurn() throws {
        let home = temporary()
        let store = try InboxStore(url: home.appendingPathComponent("inbox.json"))
        let roots = SourceRoots(home: home, localScope: "local:fixture")
        try store.update { var prefs = SourcePreferences(); prefs.setEnabled(platform: "antigravity", true); $0.sourcePreferences = prefs }
        var records = [user("继续")]
        let transcript = try writeTranscript(home, records)
        for turn in 1...2 {
            if turn == 2 { records.append(user("继续")); _ = try writeTranscript(home, records) }
            let start = try XCTUnwrap(try payload(transcript, event: "PreInvocation", extra: ["invocationNum": 0, "initialNumSteps": records.count]))
            XCTAssertEqual(.received(1), try HookIngest.receive(start, in: store, roots: roots, silent: true), "opening of turn \(turn)")
            records.append(planner("好的。")); _ = try writeTranscript(home, records)
            let finish = try XCTUnwrap(try payload(transcript, event: "Stop", extra: ["executionNum": turn, "terminationReason": "NO_TOOL_CALL", "fullyIdle": true]))
            XCTAssertEqual(.received(1), try HookIngest.receive(finish, in: store, roots: roots, silent: true), "reply of turn \(turn)")
        }
    }

    /// App 2.25.0 names the full log in `transcriptPath`, though its hook docs show the compact one;
    /// the payload keys are the ones a real turn sent, the values fixtures.
    func testTheAppNamesTheFullLogAndALongTurnIsReadFromTheCompactOne() throws {
        let home = temporary()
        // Whole tool output in transcript_full.jsonl pushes the prompt out of its tail; the compact log beside it keeps the turn.
        var compact = [user("Migrate the store")], full = compact
        for _ in 0..<5 {
            compact.append(truncated(tool("xxxx…")))
            full.append(tool(String(repeating: "x", count: 300 * 1024)))
        }
        compact.append(planner("Migrated.")); full.append(planner("Migrated."))
        _ = try writeTranscript(home, app: "antigravity", compact)
        let named = try writeTranscript(home, app: "antigravity", name: "transcript_full.jsonl", full)
        XCTAssertEqual(try payload(named, event: "PreInvocation", extra: ["invocationNum": 0, "initialNumSteps": 1])?.context, "Migrate the store")
        let finish = try XCTUnwrap(try payload(named, event: "Stop", extra: ["executionNum": 1, "terminationReason": "NO_TOOL_CALL", "fullyIdle": true, "error": ""]))
        XCTAssertEqual(finish.text, "Migrated.")
        XCTAssertEqual(finish.context, "Migrate the store")
    }

    func testTakesATruncatedStepWholeFromTheFullTranscriptAndRejectsPathsOutsideTheConversation() throws {
        let home = temporary()
        let transcript = try writeTranscript(home, [user("Say hi"), truncated(planner("Hi (truncated…"))])
        _ = try writeTranscript(home, name: "transcript_full.jsonl", [user("Say hi"), planner("Hi there, the full reply.")])
        XCTAssertEqual(try payload(transcript, event: "Stop")?.text, "Hi there, the full reply.")

        // A path the hook could not legitimately name: another conversation, another tree, a symlink out of it.
        let other = try writeTranscript(home, app: "antigravity-ide", [user("x"), planner("y")]).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .deletingLastPathComponent().appendingPathComponent("other-conversation/.system_generated/logs/transcript.jsonl")
        try FileManager.default.createDirectory(at: other.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("{}\n".utf8).write(to: other)
        XCTAssertThrowsError(try payload(other, event: "Stop")) { XCTAssertEqual($0 as? AntigravityHook.Rejection, .transcriptOtherConversation) }
        let outside = home.appendingPathComponent("elsewhere/transcript.jsonl")
        try FileManager.default.createDirectory(at: outside.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("{}\n".utf8).write(to: outside)
        let object: [String: Any] = ["conversationId": conversation, "transcriptPath": outside.path]
        XCTAssertThrowsError(try HookPayload.decode(JSONSerialization.data(withJSONObject: object), agent: "antigravity", event: "Stop", home: home)) { XCTAssertEqual($0 as? AntigravityHook.Rejection, .transcriptOutsideGemini) }
        // A symlinked transcript_full.jsonl is not followed: the cut reply stays as the compact log has it.
        let plain = try writeTranscript(home, app: "antigravity", [user("Say hi"), truncated(planner("Short (truncated…"))])
        let leaked = home.appendingPathComponent("elsewhere/full.jsonl")
        try Data(#"{"step_index":1,"type":"PLANNER_RESPONSE","source":"MODEL","content":"leaked"}"#.utf8).write(to: leaked)
        try FileManager.default.createSymbolicLink(at: plain.deletingLastPathComponent().appendingPathComponent("transcript_full.jsonl"), withDestinationURL: leaked)
        XCTAssertEqual(try payload(plain, event: "Stop")?.text, "Short (truncated…")
    }

    /// Real payloads exist only on the user's Mac, so a refused one says which field did not fit:
    /// the shapes a payload could plausibly arrive in besides the documented one.
    func testARefusalNamesTheFieldThatDidNotFit() throws {
        let home = temporary()
        let transcript = try writeTranscript(home, app: "antigravity", [user("Say hi"), planner("Hi.")])
        func decode(_ object: [String: Any]) throws -> HookCompletion? {
            try HookPayload.decode(JSONSerialization.data(withJSONObject: object), agent: "antigravity", event: "Stop", home: home)
        }
        func refusal(_ object: [String: Any]) -> AntigravityHook.Rejection? {
            do { _ = try decode(object); return nil } catch { return error as? AntigravityHook.Rejection }
        }
        let fields: [String: Any] = ["conversationId": conversation, "transcriptPath": transcript.path]
        XCTAssertEqual(try decode(fields)?.text, "Hi.")
        // The fields one level down, as the raw `HookArgs` message nests them.
        XCTAssertEqual(refusal(["common": fields, "stopHookArgs": ["terminationReason": "NO_TOOL_CALL"]]), .conversationMissing)
        // A home-relative path, as Antigravity displays paths.
        let relative = "~/" + transcript.path.dropFirst(home.path.count + 1)
        XCTAssertEqual(refusal(["conversationId": conversation, "transcriptPath": relative]), .transcriptNotAbsolute)
        // A log straight under the product directory, as the hook docs' example has it.
        let flat = home.appendingPathComponent(".gemini/antigravity/transcript.jsonl").path
        XCTAssertEqual(refusal(["conversationId": conversation, "transcriptPath": flat]), .transcriptNotLog)
    }

    func testTranscriptParserTakesTheLastExplicitTurnOnly() throws {
        let lines = [user("first"), planner("one"), tool("t"), user("second"), planner("two"), planner("three"), tool("after")]
        let data = Data(try lines.map { String(decoding: try JSONSerialization.data(withJSONObject: $0), as: UTF8.self) }.joined(separator: "\n").utf8)
        XCTAssertEqual(AntigravityHook.Transcript.parse(data, partialFirstLine: false), .init(prompt: "second", reply: "two\nthree"))
        XCTAssertEqual(AntigravityHook.Transcript.parse(Data("garbage\n".utf8) + data, partialFirstLine: true), .init(prompt: "second", reply: "two\nthree"))
        XCTAssertNil(AntigravityHook.Transcript.parse(Data("not json\n{\"no\":\"type\"}\n".utf8), partialFirstLine: false))
        XCTAssertEqual(AntigravityHook.Transcript.parse(Data(try JSONSerialization.data(withJSONObject: user("only"))), partialFirstLine: false), .init(prompt: "only", reply: nil))
    }

    func testInstallerOwnsOneNamedGroupAndKeepsOtherHooks() throws {
        let home = temporary()
        let installer = try HookInstaller(home: home, platform: AntigravityHook.source)
        XCTAssertEqual(installer.settings.path, home.appendingPathComponent(".gemini/config/hooks.json").path)
        try FileManager.default.createDirectory(at: installer.settings.deletingLastPathComponent(), withIntermediateDirectories: true)
        let original: [String: Any] = [
            "my-linter-hook": ["PostToolUse": [["matcher": "run_command", "hooks": [["type": "command", "command": "./scripts/lint.sh", "timeout": 10]]]]],
            "reminder": ["enabled": false, "PreInvocation": [["type": "command", "command": "./scripts/reminder.sh"]], "Stop": [["type": "command", "command": "./scripts/done.sh"]]]
        ]
        try JSONSerialization.data(withJSONObject: original).write(to: installer.settings)
        XCTAssertFalse(installer.isInstalled())

        try installer.install(forwarder: Data("#!/bin/bash\n".utf8))
        try installer.install(forwarder: Data("#!/bin/bash\n".utf8))
        XCTAssertTrue(installer.isInstalled())
        let installed = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: installer.settings)) as? [String: Any])
        XCTAssertNil(installed["hooks"], "Antigravity's file has no top-level hooks key")
        for key in ["my-linter-hook", "reminder"] { XCTAssertEqual(installed[key] as? NSObject, original[key] as? NSObject, key) }
        let group = try XCTUnwrap(installed["sonori"] as? [String: Any])
        XCTAssertEqual(Set(group.keys), ["PreInvocation", "Stop"])
        let stop = try XCTUnwrap((group["Stop"] as? [[String: Any]])?.first)
        XCTAssertEqual(stop["command"] as? String, installer.command + " Stop")
        XCTAssertEqual(stop["timeout"] as? Int, 10)
        XCTAssertEqual((group["PreInvocation"] as? [[String: Any]])?.first?["command"] as? String, installer.command + " PreInvocation")
        let backups = try FileManager.default.contentsOfDirectory(atPath: installer.settings.deletingLastPathComponent().path).filter { $0.contains(".bak.sonori-") }
        XCTAssertEqual(backups.count, 1)

        // Only Stop present reads as an upgrade; a full install completes it.
        var partial = installed; var ours = group; ours.removeValue(forKey: "PreInvocation"); partial["sonori"] = ours
        try JSONSerialization.data(withJSONObject: partial).write(to: installer.settings)
        XCTAssertTrue(installer.needsUpgrade())
        try installer.install(forwarder: Data("#!/bin/bash\n".utf8))
        XCTAssertTrue(installer.isInstalled())

        try installer.uninstall()
        XCTAssertFalse(installer.isInstalled())
        XCTAssertEqual(try JSONSerialization.jsonObject(with: Data(contentsOf: installer.settings)) as? NSObject, original as NSObject)
    }

    func testRequestCarriesTheEvent() throws {
        let body = "{}"
        let raw = "POST /hook?agent=antigravity&event=Stop HTTP/1.1\r\nAuthorization: Bearer \(String(repeating: "a", count: 32))\r\nContent-Length: \(body.utf8.count)\r\n\r\n\(body)"
        guard case .request(let request) = HookHTTP.parse(Data(raw.utf8), tokens: [String(repeating: "a", count: 32)]) else { return XCTFail("parsed") }
        XCTAssertEqual(request.agent, "antigravity")
        XCTAssertEqual(request.event, "Stop")
        let twice = raw.replacingOccurrences(of: "&event=Stop", with: "&event=Stop&event=PreInvocation")
        guard case .rejected(400) = HookHTTP.parse(Data(twice.utf8), tokens: [String(repeating: "a", count: 32)]) else { return XCTFail("two events rejected") }
    }
}
