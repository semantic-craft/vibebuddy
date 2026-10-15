import XCTest
@testable import SonoriCore

@MainActor final class ZCodeHarnessTests: XCTestCase {
    func testNativeZCodeTurnIDAndOptInSurviveReopen() throws {
        let data = Data(#"{"hook_event_name":"Stop","session_id":"z-session","turnId":"z-turn","last_assistant_message":"完成"}"#.utf8)
        let completion = try XCTUnwrap(HookPayload.decode(data, agent: "zcode"))
        XCTAssertEqual(completion.nativeID, "hook:z-turn")
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let roots = SourceRoots(home: root)
        XCTAssertThrowsError(try HookIngest.receive(completion, in: store, roots: roots))
        // Existing unrelated hooks must not implicitly enable either new platform.
        XCTAssertTrue(store.snapshot.reports.isEmpty)
        try store.update { state in
            var prefs = state.sourcePreferences ?? SourcePreferences()
            prefs.setHookEnabled("zcode", true); prefs.setHookEnabled("deepseek-harness", true)
            state.sourcePreferences = prefs
        }
        for source in ["zcode", "deepseek-harness"] {
            var c = completion; c.source = source
            XCTAssertTrue(try HookIngest.receive(c, in: store, roots: roots, silent: true))
            XCTAssertFalse(try HookIngest.receive(c, in: store, roots: roots, silent: true))
        }
        let reopened = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        XCTAssertFalse(try HookIngest.receive(completion, in: reopened, roots: roots, silent: true))
        XCTAssertEqual(reopened.snapshot.reports.count, 2)
        try reopened.update { $0.sourcePreferences?.setHookEnabled("zcode", false) }
        XCTAssertThrowsError(try HookIngest.receive(completion, in: reopened, roots: roots))
    }
    func testDeepSeekCompletionDecodesWithoutReadingTranscript() throws {
        let data = Data(#"{"hook_event_name":"Stop","session_id":"d-session","completion_id":"turn:2","last_assistant_message":"完成"}"#.utf8)
        let completion = try XCTUnwrap(HookPayload.decode(data, agent: "deepseek-harness"))
        XCTAssertEqual(completion.source, "deepseek-harness")
        let status = Data(#"{"hook_event_name":"afterAgentResponse","session_id":"d-session","completion_id":"turn:2","text":"中间输出"}"#.utf8)
        XCTAssertNil(try HookPayload.decode(status, agent: "deepseek-harness"))
    }
}
