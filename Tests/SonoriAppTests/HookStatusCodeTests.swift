import XCTest
@testable import SonoriApp
@testable import SonoriCore

/// Hook clients read only the status code: 2xx stops their retries, anything else retries or logs.
@MainActor final class HookStatusCodeTests: XCTestCase {
    func testEachIntakeOutcomeMapsToItsStatusCode() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriHookStatus-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let model = AppModel(store: store, housekeeping: false, voiceServices: VoiceServices(credentials: MemoryVoiceCredentials()),
                             sourceRoots: SourceRoots(home: root, localScope: "local:fixture"))
        func post(_ agent: String, _ fields: [String: Any], path: String = "/hook") async throws -> Int {
            let request = HookHTTP.Request(agent: agent, event: "", body: try JSONSerialization.data(withJSONObject: fields), path: path)
            return await model.handleHook(request, directory: root, preview: false, summaryPreview: false)
        }
        func stop(_ turn: String, _ text: String) -> [String: Any] {
            ["hook_event_name": "Stop", "session_id": "fixture-session", "turn_id": turn, "last_assistant_message": text]
        }
        model.setPlatformEnabled("deepseek-harness", true)
        let oldPlugin = try await post("deepseek-harness", stop("legacy", "must not play"))
        XCTAssertEqual(oldPlugin, 410, "a leftover plugin must not bypass the file baseline or double-play")
        XCTAssertFalse(store.snapshot.reports.contains { $0.agent.source == "deepseek-harness" })
        let status = try await post("codex", stop("turn-1", "first"))
        XCTAssertEqual(status, 201, "saved")
        let retry = try await post("codex", stop("turn-1", "first"))
        XCTAssertEqual(retry, 200, "a retry of a saved report")
        let conflict = try await post("codex", stop("turn-1", "different text"))
        XCTAssertEqual(conflict, 409, "same turn, different evidence")
        let lifecycle = try await post("codex", ["hook_event_name": "SessionStart", "session_id": "fixture-session"])
        XCTAssertEqual(lifecycle, 202)
        let otherPath = try await post("codex", stop("turn-2", "second"), path: "/health")
        XCTAssertEqual(otherPath, 202)
        model.setPlatformEnabled("codex", false)
        let disabled = try await post("codex", stop("turn-3", "third"))
        XCTAssertEqual(disabled, 403, "platform turned off")
        model.setPlatformEnabled("codex", true)
        let claudeOff = try await post("claude-code", stop("turn-4", "fourth"))
        XCTAssertEqual(claudeOff, 403, "opt-in platform never enabled")
        let retired = try await post("cursor", stop("turn-5", "fifth"))
        XCTAssertEqual(retired, 422, "a platform this build no longer knows")
        let request = HookHTTP.Request(agent: "codex", event: "", body: Data("not json".utf8), path: "/hook")
        let invalid = await model.handleHook(request, directory: root, preview: false, summaryPreview: false)
        XCTAssertEqual(invalid, 422)
        XCTAssertEqual(store.snapshot.reports.count, 1)
    }

    /// Before the start line, `UserPromptSubmit` was a lifecycle event (202, nothing stored): the
    /// 201 and the stored start report fail on that build.
    func testTurnStartIsSavedOnceAndSkippedWhenSwitchedOff() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriHookStart-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let model = AppModel(store: store, housekeeping: false, voiceServices: VoiceServices(credentials: MemoryVoiceCredentials()),
                             sourceRoots: SourceRoots(home: root, localScope: "local:fixture"))
        func post(_ agent: String, _ fields: [String: Any]) async throws -> Int {
            let request = HookHTTP.Request(agent: agent, event: "", body: try JSONSerialization.data(withJSONObject: fields), path: "/hook")
            return await model.handleHook(request, directory: root, preview: false, summaryPreview: false)
        }
        let start: [String: Any] = ["hook_event_name": "UserPromptSubmit", "session_id": "fixture-session", "turn_id": "turn-1", "prompt": "修一下登录页", "cwd": "/fixture/project"]
        XCTAssertStatus(try await post("codex", start), 201, "a turn start is a report of its own")
        XCTAssertStatus(try await post("codex", start), 200, "a retry of the same start")
        XCTAssertEqual(store.snapshot.reports.count, 1)
        let report = try XCTUnwrap(store.snapshot.reports.first)
        XCTAssertEqual(report.phase, .started)
        XCTAssertEqual(report.text, "收到，开始处理。")
        XCTAssertEqual(report.requirementContext, "修一下登录页")
        XCTAssertEqual(report.nativeID, "start:turn-1")
        // Claude Code sends no turn ID: the start is keyed by its prompt within the session.
        model.setPlatformEnabled("claude-code", true)
        let claude: [String: Any] = ["hook_event_name": "UserPromptSubmit", "session_id": "fixture-claude", "prompt": "继续", "cwd": "/fixture/project"]
        XCTAssertStatus(try await post("claude-code", claude), 201)
        XCTAssertStatus(try await post("claude-code", claude), 200)
        // A leftover DSH plugin cannot deliver starts after migration.
        model.setPlatformEnabled("deepseek-harness", true)
        XCTAssertStatus(try await post("deepseek-harness", ["hook_event_name": "UserPromptSubmit", "session_id": "fixture-dsh", "completion_id": "turn:1"]), 410)
        XCTAssertStatus(try await post("codex", ["hook_event_name": "UserPromptSubmit", "session_id": "fixture-session", "prompt": "no turn id"]), 422)

        try store.setAnnouncesTurnStart(false)
        let off: [String: Any] = ["hook_event_name": "UserPromptSubmit", "session_id": "fixture-session", "turn_id": "turn-2", "prompt": "再来一次"]
        XCTAssertStatus(try await post("codex", off), 202, "switched off: acknowledged, not stored")
        XCTAssertEqual(store.snapshot.reports.count, 2)
        let stop: [String: Any] = ["hook_event_name": "Stop", "session_id": "fixture-session", "turn_id": "turn-2", "last_assistant_message": "done"]
        XCTAssertStatus(try await post("codex", stop), 201, "the finished turn is spoken regardless")
        model.setPlatformEnabled("codex", false)
        XCTAssertStatus(try await post("codex", ["hook_event_name": "UserPromptSubmit", "session_id": "fixture-session", "turn_id": "turn-3"]), 403)
    }

    /// `XCTAssertEqual`'s autoclosure cannot await; the status is awaited first.
    private func XCTAssertStatus(_ status: Int, _ expected: Int, _ message: String = "", file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertEqual(status, expected, message, file: file, line: line)
    }
}
