import Foundation
import CSQLite

/// One-time import of the 0.7 inbox (`inbox.sqlite`, or the `inbox-v1.json` it replaced) into
/// the state file: speakers, connections and settings only. Reports and queued jobs are not
/// carried over; Sonori keeps no history. The old files are renamed `.migrated-<time>` so the
/// import never runs twice; a failed import leaves them in place for the next launch.
public enum LegacyInboxImport {
    public enum Failure: Error { case unreadable(String) }

    /// Returns a notice for the status log when something was imported, nil when there was nothing to do.
    @discardableResult
    public static func run(directory: URL, state: URL, now: Date = .now) throws -> String? {
        guard !FileManager.default.fileExists(atPath: state.path) else { return nil }
        let database = directory.appendingPathComponent("inbox.sqlite")
        let json = directory.appendingPathComponent("inbox-v1.json")
        let sources: [URL]
        var snapshot: InboxSnapshot
        if FileManager.default.fileExists(atPath: database.path) {
            snapshot = try readDatabase(database)
            sources = [database, URL(fileURLWithPath: database.path + "-wal"), URL(fileURLWithPath: database.path + "-shm")]
        } else if FileManager.default.fileExists(atPath: json.path) {
            snapshot = try readJSON(json)
            sources = [json] + ((try? FileManager.default.contentsOfDirectory(at: directory, includingPropertiesForKeys: nil)) ?? [])
                .filter { $0.lastPathComponent.hasPrefix(json.lastPathComponent + ".bodies-") }
        } else { return nil }
        let persistence = InboxPersistence(url: state)
        try persistence.save(snapshot)
        let stamp = ISO8601DateFormatter().string(from: now).replacingOccurrences(of: ":", with: "")
        for source in sources where FileManager.default.fileExists(atPath: source.path) {
            try? FileManager.default.moveItem(at: source, to: URL(fileURLWithPath: source.path + ".migrated-" + stamp))
        }
        return "已从旧收件箱导入 \(snapshot.agents.count) 个说话者与 \(snapshot.connections.count) 个连接；历史回报未保留。"
    }

    static func readJSON(_ url: URL) throws -> InboxSnapshot {
        let data = try Data(contentsOf: url)
        struct Header: Decodable { var version: Int }
        struct Manifest: Decodable { var snapshot: InboxSnapshot }
        let version = try JSONDecoder().decode(Header.self, from: data).version
        var snapshot: InboxSnapshot
        switch version {
        case 1, 2, 3: snapshot = try JSONDecoder().decode(InboxSnapshot.self, from: data)
        case 4: snapshot = try JSONDecoder().decode(Manifest.self, from: data).snapshot
        default: throw InboxFailure.unsupportedVersion
        }
        snapshot.reports = []; snapshot.queue = []
        return snapshot
    }

    static func readDatabase(_ url: URL) throws -> InboxSnapshot {
        var handle: OpaquePointer?
        guard sqlite3_open_v2(url.path, &handle, SQLITE_OPEN_READWRITE | SQLITE_OPEN_NOMUTEX, nil) == SQLITE_OK, let db = handle else {
            let message = handle.map { String(cString: sqlite3_errmsg($0)) } ?? "无法打开数据库"
            sqlite3_close(handle)
            throw Failure.unreadable(message)
        }
        defer { sqlite3_close(db) }
        sqlite3_busy_timeout(db, 2_000)
        let decoder = JSONDecoder()
        func rows(_ sql: String, _ body: (OpaquePointer) throws -> Void) throws {
            var statement: OpaquePointer?
            guard sqlite3_prepare_v2(db, sql, -1, &statement, nil) == SQLITE_OK, let statement else { throw Failure.unreadable(String(cString: sqlite3_errmsg(db))) }
            defer { sqlite3_finalize(statement) }
            while true {
                let rc = sqlite3_step(statement)
                if rc == SQLITE_DONE { return }
                guard rc == SQLITE_ROW else { throw Failure.unreadable(String(cString: sqlite3_errmsg(db))) }
                try body(statement)
            }
        }
        func blob(_ statement: OpaquePointer, _ column: Int32) -> Data {
            guard let bytes = sqlite3_column_blob(statement, column) else { return Data() }
            return Data(bytes: bytes, count: Int(sqlite3_column_bytes(statement, column)))
        }
        var snapshot: InboxSnapshot?
        try rows("SELECT value FROM settings WHERE key='snapshot'") { snapshot = try decoder.decode(InboxSnapshot.self, from: blob($0, 0)) }
        guard var result = snapshot else { throw Failure.unreadable("inbox.sqlite 缺少设置行") }
        result.agents = []; result.connections = []; result.reports = []; result.queue = []; result.sourceReportAliases = nil
        try rows("SELECT profile FROM agents ORDER BY position") { result.agents.append(try decoder.decode(AgentProfile.self, from: blob($0, 0))) }
        try rows("SELECT connection FROM connections ORDER BY position") { result.connections.append(try decoder.decode(SourceConnection.self, from: blob($0, 0))) }
        return result
    }
}
