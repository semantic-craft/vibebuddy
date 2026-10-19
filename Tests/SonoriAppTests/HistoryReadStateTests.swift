import XCTest
import CSQLite
import SonoriCore
@testable import SonoriApp

@MainActor final class HistoryReadStateTests: XCTestCase {
    func testOnlyColdUnreadEnablesActionAndPersistsAfterRestart() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("HistoryRead-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let json = root.appendingPathComponent("inbox.json"), db = root.appendingPathComponent("inbox.sqlite")
        let store = try InboxStore(url: json, database: db)
        store.persistDelay = 0.01
        store.isPinned = { _ in false }
        let now = Date.now, identity = AgentIdentity(source: "fixture", accountScope: "test", stableAgentID: "cold")
        try store.update { state in
            state.reports = (0..<2001).map { n in
                var report = Report(nativeID: "\(n)", agent: identity, text: "fixture", occurredAt: now, receivedAt: now.addingTimeInterval(-Double(n)))
                report.isRead = n < 2000
                return report
            }
        }
        XCTAssertFalse(store.snapshot.reports.contains { !$0.isRead })
        let state = HistoryReadState()
        await state.refresh(store: store)
        XCTAssertEqual(state.counts?.unread, 1)
        XCTAssertTrue(state.canMarkAllRead)
        // The coalescing window may still be committing the 2001-row fixture and
        // hold the write lock; drain it so the trigger below is not SQLITE_BUSY.
        store.flush()
        XCTAssertNil(store.persistFailure)
        var connection: OpaquePointer?
        XCTAssertEqual(sqlite3_open(db.path, &connection), SQLITE_OK)
        defer { sqlite3_close(connection) }
        sqlite3_busy_timeout(connection, 2_000)
        XCTAssertEqual(sqlite3_exec(connection, "CREATE TRIGGER reject_cold BEFORE UPDATE ON reports WHEN OLD.hot=0 BEGIN SELECT RAISE(ABORT, 'fixture'); END", nil, nil, nil), SQLITE_OK)
        await state.markAllRead(store: store)
        XCTAssertNotNil(state.failure, "async submission must not hide the write failure")
        XCTAssertEqual(state.counts?.unread, 1)
        XCTAssertTrue(state.canMarkAllRead)
        XCTAssertEqual(sqlite3_exec(connection, "DROP TRIGGER reject_cold", nil, nil, nil), SQLITE_OK)
        await state.markAllRead(store: store)
        XCTAssertEqual(state.counts?.unread, 0)
        XCTAssertFalse(state.canMarkAllRead)
        XCTAssertNil(state.failure)
        let reopened = try InboxStore(url: json, database: db)
        let counts = try await reopened.historyCounts()
        XCTAssertEqual(counts.total, 2001)
        XCTAssertEqual(counts.unread, 0)
    }

    func testReadFailureIsNotZeroAndRetryRecovers() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("HistoryFailure-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let dbURL = root.appendingPathComponent("inbox.sqlite")
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"), database: dbURL)
        var db: OpaquePointer?
        XCTAssertEqual(sqlite3_open(dbURL.path, &db), SQLITE_OK)
        defer { sqlite3_close(db) }
        XCTAssertEqual(sqlite3_exec(db, "ALTER TABLE reports RENAME TO hidden_reports", nil, nil, nil), SQLITE_OK)
        let state = HistoryReadState()
        await state.refresh(store: store)
        XCTAssertNil(state.counts)
        XCTAssertNotNil(state.failure)
        XCTAssertFalse(state.canMarkAllRead)
        XCTAssertEqual(sqlite3_exec(db, "ALTER TABLE hidden_reports RENAME TO reports", nil, nil, nil), SQLITE_OK)
        await state.refresh(store: store)
        XCTAssertEqual(state.counts?.unread, 0)
        XCTAssertNil(state.failure)
    }
}
