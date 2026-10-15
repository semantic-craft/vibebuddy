import XCTest
import CSQLite
@testable import SonoriCore

final class AntigravitySourceTests: XCTestCase {
    let session = "00000000-0000-0000-0000-000000000001"
    func execute(_ url: URL, _ sql: String) throws {
        var db: OpaquePointer?
        guard sqlite3_open(url.path, &db) == SQLITE_OK else { throw AntigravitySource.Failure.unreadable }
        defer { sqlite3_close(db) }
        guard sqlite3_exec(db, sql, nil, nil, nil) == SQLITE_OK else { throw AntigravitySource.Failure.unsupported }
    }
    func fixture() throws -> URL {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriAntigravity-\(UUID())")
        let db = root.appendingPathComponent("conversations/\(session).db")
        try FileManager.default.createDirectory(at: db.deletingLastPathComponent(), withIntermediateDirectories: true)
        try execute(db, "CREATE TABLE trajectory_meta(cascade_id TEXT); INSERT INTO trajectory_meta VALUES('\(session)'); CREATE TABLE steps(idx INTEGER, step_type INTEGER,status INTEGER); INSERT INTO steps VALUES(1,1,3); CREATE TABLE executor_metadata(idx INTEGER,data BLOB); INSERT INTO executor_metadata VALUES(0,X'08041801');")
        try execute(root.appendingPathComponent("conversation_summaries.db"), "CREATE TABLE conversation_summaries(conversation_id TEXT,workspace_uris TEXT,title TEXT,not_fully_idle INTEGER); INSERT INTO conversation_summaries VALUES('\(session)','[]','fixture',0);")
        let transcript = root.appendingPathComponent("brain/\(session)/.system_generated/logs/transcript_full.jsonl")
        try FileManager.default.createDirectory(at: transcript.deletingLastPathComponent(), withIntermediateDirectories: true)
        let row: [String: Any] = ["step_index":1,"type":"PLANNER_RESPONSE","status":"DONE","content":"User-visible final report", "thinking":"Never speak private thinking", "created_at":"2026-10-12T01:00:00Z"]
        let user: [String: Any] = ["type":"USER_INPUT", "content":"First requirement"]
        var data = try JSONSerialization.data(withJSONObject: user); data.append(10)
        data.append(try JSONSerialization.data(withJSONObject: ["type":"USER_INPUT", "content":"Do not send later message"]))
        data.append(10); data.append(try JSONSerialization.data(withJSONObject: row)); data.append(10); try data.write(to: transcript)
        return db
    }
    func testSettledFinalOnlyAndSourceRemainsUntouched() throws {
        let db = try fixture(); let root = db.deletingLastPathComponent().deletingLastPathComponent()
        defer { try? FileManager.default.removeItem(at: root) }
        let before = try Data(contentsOf: db)
        let result = try AntigravitySource.read(database: db, scope: "test")
        XCTAssertEqual(result.reports.map(\.text), ["User-visible final report"])
        XCTAssertEqual(result.reports[0].nativeID, "step:1")
        XCTAssertEqual(result.reports[0].requirementContext, "First requirement")
        XCTAssertEqual(result.identity.source, "antigravity")
        XCTAssertEqual(before, try Data(contentsOf: db))
        XCTAssertFalse(FileManager.default.fileExists(atPath: db.path + "-shm"))
        XCTAssertEqual(result.reports[0].id, try AntigravitySource.read(database: db, scope: "test").reports[0].id)
    }
    func testBusyFailedUnknownAndReplacedIdentity() throws {
        let db = try fixture(); let root = db.deletingLastPathComponent().deletingLastPathComponent()
        defer { try? FileManager.default.removeItem(at: root) }
        let summary = root.appendingPathComponent("conversation_summaries.db")
        try execute(summary, "UPDATE conversation_summaries SET not_fully_idle=1")
        XCTAssertTrue(try AntigravitySource.read(database: db, scope: "test").reports.isEmpty)
        try execute(summary, "UPDATE conversation_summaries SET not_fully_idle=0")
        try execute(db, "UPDATE executor_metadata SET data=X'08021801'")
        XCTAssertTrue(try AntigravitySource.read(database: db, scope: "test").reports.isEmpty)
        try execute(db, "UPDATE executor_metadata SET data=X'08631801'")
        XCTAssertThrowsError(try AntigravitySource.read(database: db, scope: "test"))
        XCTAssertThrowsError(try AntigravitySource.read(database: db, scope: "test", expectedSession: UUID().uuidString))
    }
    func testKnownNonCompletionReasonsAttachWithoutReports() throws {
        let db = try fixture(); let root = db.deletingLastPathComponent().deletingLastPathComponent()
        defer { try? FileManager.default.removeItem(at: root) }
        // A known non-completion must not require or read a final-answer transcript.
        try FileManager.default.removeItem(at: root.appendingPathComponent("brain"))
        for reason in [1, 2, 3, 6, 7, 8, 9, 10, 11] {
            let hex = String(format: "%02x", reason)
            try execute(db, "UPDATE executor_metadata SET data=X'08\(hex)1801'")
            do {
                let batch = try AntigravitySource.read(database: db, scope: "test", expectedSession: session)
                XCTAssertEqual(batch.identity.stableAgentID, session)
                XCTAssertTrue(batch.reports.isEmpty, "reason=\(reason)")
            } catch { XCTFail("Known reason \(reason) must attach without a report: \(error)") }
        }
    }
    func testTruncatedFullTranscriptNeverBecomesReport() throws {
        let db = try fixture(); let root = db.deletingLastPathComponent().deletingLastPathComponent()
        defer { try? FileManager.default.removeItem(at: root) }
        let file = root.appendingPathComponent("brain/\(session)/.system_generated/logs/transcript_full.jsonl")
        let last = try XCTUnwrap(Data(contentsOf: file).split(separator: 10).last)
        var row = try JSONSerialization.jsonObject(with: Data(last)) as! [String: Any]
        row["truncated_fields"] = ["content"]
        try JSONSerialization.data(withJSONObject: row).write(to: file)
        XCTAssertThrowsError(try AntigravitySource.read(database: db, scope: "test"))
    }
    func testOldConnectionsDecodeAsCodex() throws {
        let data = Data(#"{"path":"/tmp/fixture","scope":"account","sessionID":"session"}"#.utf8)
        XCTAssertEqual(try JSONDecoder().decode(SourceConnection.self, from: data).kind, "codex")
    }
    func testRealAntigravityDiscoveryHasNoUnsupportedSessions() throws {
        guard ProcessInfo.processInfo.environment["SONORI_ANTIGRAVITY_SCAN_ACCEPTANCE"] == "1" else { throw XCTSkip("Opt-in real CLI discovery") }
        let directory = SourceRoots(home: FileManager.default.homeDirectoryForCurrentUser).directory(.antigravity)
        let files = try FileManager.default.contentsOfDirectory(at: directory, includingPropertiesForKeys: nil)
            .filter { $0.pathExtension == "db" && UUID(uuidString: $0.deletingPathExtension().lastPathComponent) != nil }
            .sorted { $0.lastPathComponent < $1.lastPathComponent }
        XCTAssertFalse(files.isEmpty)
        var successful = 0
        var otherFailures: [String: Int] = [:]
        for (index, file) in files.enumerated() {
            do {
                let batch = try AntigravitySource.read(database: file, scope: "acceptance-isolated")
                successful += batch.reports.count
            } catch AntigravitySource.Failure.unsupported {
                XCTFail("unsupported candidate ordinal=\(index)")
            } catch {
                // Report types only; never print source paths, contents, or localized errors.
                let kind = (error as? AntigravitySource.Failure).map { String(describing: $0) } ?? "other"
                otherFailures[kind, default: 0] += 1
            }
        }
        print("ANTIGRAVITY_SCAN candidates=\(files.count) completed=\(successful) otherFailures=\(otherFailures)")
    }
    func testRealAntigravityReadOnly() throws {
        guard let path = ProcessInfo.processInfo.environment["SONORI_ANTIGRAVITY_ACCEPTANCE_PATH"] else { throw XCTSkip("Opt-in real CLI source") }
        let batch = try AntigravitySource.read(database: URL(fileURLWithPath: path), scope: "acceptance-isolated")
        XCTAssertEqual(batch.reports.count, 1)
        print("ANTIGRAVITY_OBSERVATION reports=\(batch.reports.count) source=CLI native_terminal_and_idle=true")
    }
}
