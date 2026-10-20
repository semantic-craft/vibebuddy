import XCTest
import CSQLite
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
        XCTAssertEqual(.disabled, try HookIngest.receive(completion, in: store, roots: roots))
        // Existing unrelated hooks must not implicitly enable either new platform.
        XCTAssertTrue(store.snapshot.reports.isEmpty)
        try store.update { state in
            var prefs = state.sourcePreferences ?? SourcePreferences()
            prefs.setEnabled(platform: "zcode", true); prefs.setEnabled(platform: "deepseek-harness", true)
            state.sourcePreferences = prefs
        }
        for source in ["zcode", "deepseek-harness"] {
            var c = completion; c.source = source
            XCTAssertEqual(.received(1), try HookIngest.receive(c, in: store, roots: roots, silent: true))
            XCTAssertEqual(.duplicate, try HookIngest.receive(c, in: store, roots: roots, silent: true))
        }
        XCTAssertEqual(store.snapshot.reports.count, 2)
        // The opt-in is a setting and survives a relaunch; the dedup does not need to.
        let reopened = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        XCTAssertTrue(reopened.snapshot.reports.isEmpty)
        try reopened.update { $0.sourcePreferences?.setEnabled(platform: "zcode", false) }
        XCTAssertEqual(.disabled, try HookIngest.receive(completion, in: reopened, roots: roots))
        var harness = completion; harness.source = "deepseek-harness"
        XCTAssertEqual(.received(1), try HookIngest.receive(harness, in: reopened, roots: roots, silent: true))
    }
    func testStopWaitsForFinalAnchorAndExcludesChildren() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        var db: OpaquePointer?
        XCTAssertEqual(sqlite3_open(root.path, &db), SQLITE_OK)
        defer { sqlite3_close(db) }
        func sql(_ text: String) { XCTAssertEqual(sqlite3_exec(db, text, nil, nil, nil), SQLITE_OK) }
        sql("CREATE TABLE session(id TEXT, task_type TEXT); CREATE TABLE message(id TEXT, session_id TEXT, data TEXT); CREATE TABLE part(message_id TEXT, session_id TEXT, data TEXT, sequence INTEGER);")
        sql("INSERT INTO session VALUES ('s', 'interactive');")
        sql(#"INSERT INTO message VALUES ('m','s','{"role":"assistant","time":{"completed":1}}'); INSERT INTO part VALUES ('m','s','{"type":"text","text":"intermediate"}',1);"#)
        let candidate = HookCompletion(source: "zcode", session: "s", nativeID: "hook:t", text: "intermediate", occurredAt: .now)
        XCTAssertNil(try ZCodeCompletion.resolve(candidate, database: root))
        sql(#"UPDATE message SET data='{"role":"assistant","time":{"completed":1},"anchor":{"turnId":"other","boundaryMessageId":"m"}}';"#)
        XCTAssertNil(try ZCodeCompletion.resolve(candidate, database: root))
        sql(#"UPDATE message SET data='{"role":"assistant","time":{"completed":1},"anchor":{"turnId":"t","boundaryMessageId":"m"}}'; UPDATE part SET data='{"type":"text","text":"final"}';"#)
        XCTAssertEqual(try ZCodeCompletion.resolve(candidate, database: root)?.text, "final")
        sql("UPDATE session SET task_type='subagent_child';")
        XCTAssertNil(try ZCodeCompletion.resolve(candidate, database: root))
    }
    func testDeepSeekCompletionDecodesWithoutReadingTranscript() throws {
        let data = Data(#"{"hook_event_name":"Stop","session_id":"d-session","completion_id":"turn:2","last_assistant_message":"完成"}"#.utf8)
        let completion = try XCTUnwrap(HookPayload.decode(data, agent: "deepseek-harness"))
        XCTAssertEqual(completion.source, "deepseek-harness")
        let status = Data(#"{"hook_event_name":"afterAgentResponse","session_id":"d-session","completion_id":"turn:2","text":"中间输出"}"#.utf8)
        XCTAssertNil(try HookPayload.decode(status, agent: "deepseek-harness"))
    }
}
