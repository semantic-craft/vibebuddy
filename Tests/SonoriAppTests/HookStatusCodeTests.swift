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
            let request = HookHTTP.Request(agent: agent, body: try JSONSerialization.data(withJSONObject: fields), path: path)
            return await model.handleHook(request, directory: root, preview: false, summaryPreview: false)
        }
        func stop(_ turn: String, _ text: String) -> [String: Any] {
            ["hook_event_name": "Stop", "session_id": "fixture-session", "turn_id": turn, "last_assistant_message": text]
        }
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
        let request = HookHTTP.Request(agent: "codex", body: Data("not json".utf8), path: "/hook")
        let invalid = await model.handleHook(request, directory: root, preview: false, summaryPreview: false)
        XCTAssertEqual(invalid, 422)
        XCTAssertEqual(store.snapshot.reports.count, 1)
    }
}
