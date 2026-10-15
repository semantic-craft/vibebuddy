import Foundation
import CSQLite

/// Stop may continue the same turn. Only a persisted final anchor authorizes speech.
public enum ZCodeCompletion {
    public static func resolve(_ candidate: HookCompletion, database: URL) throws -> HookCompletion? {
        var db: OpaquePointer?
        guard sqlite3_open_v2(database.path, &db, SQLITE_OPEN_READONLY | SQLITE_OPEN_NOMUTEX, nil) == SQLITE_OK else {
            sqlite3_close(db); return nil
        }
        defer { sqlite3_close(db) }
        sqlite3_busy_timeout(db, 50)
        let sql = """
        SELECT p.data FROM message m JOIN session s ON s.id=m.session_id
        JOIN part p ON p.message_id=m.id AND p.session_id=m.session_id
        WHERE m.session_id=? AND s.task_type!='subagent_child'
        AND json_extract(m.data,'$.role')='assistant'
        AND json_extract(m.data,'$.time.completed') IS NOT NULL
        AND json_extract(m.data,'$.error') IS NULL
        AND json_extract(m.data,'$.anchor.turnId')=?
        AND json_extract(m.data,'$.anchor.boundaryMessageId')=m.id
        AND json_extract(p.data,'$.type')='text'
        ORDER BY p.sequence LIMIT 1025
        """
        var statement: OpaquePointer?
        guard sqlite3_prepare_v2(db, sql, -1, &statement, nil) == SQLITE_OK else { throw HookFailure.invalid }
        defer { sqlite3_finalize(statement) }
        let transient = unsafeBitCast(-1, to: sqlite3_destructor_type.self)
        sqlite3_bind_text(statement, 1, candidate.session, -1, transient)
        sqlite3_bind_text(statement, 2, String(candidate.nativeID.dropFirst("hook:".count)), -1, transient)
        var parts: [String] = [], bytes = 0, count = 0
        var step = sqlite3_step(statement)
        while step == SQLITE_ROW {
            count += 1
            guard count <= 1024, sqlite3_column_bytes(statement, 0) <= 512 * 1024,
                  let raw = sqlite3_column_text(statement, 0),
                  let object = try JSONSerialization.jsonObject(with: Data(String(cString: raw).utf8)) as? [String: Any] else { throw HookFailure.invalid }
            if object["ignored"] as? Bool != true, object["synthetic"] as? Bool != true,
               let text = object["text"] as? String {
                bytes += text.utf8.count + 1
                guard bytes <= 256 * 1024 else { throw HookFailure.invalid }
                parts.append(text)
            }
            step = sqlite3_step(statement)
        }
        guard step == SQLITE_DONE else { throw HookFailure.invalid }
        let text = parts.joined(separator: "\n")
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return nil }
        var completion = candidate; completion.text = text
        return completion
    }
}
