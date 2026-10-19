import Foundation
import CSQLite

/// SQLite storage for the inbox (#137), on the system SQLite through the existing
/// `CSQLite` bridge. Reports (without bodies), bodies, profiles, connections, the
/// pending queue, settings and report aliases live in separate tables, so one
/// state change rewrites only its own rows. `meta` records the schema version and
/// where the data was migrated from.
///
/// Confined to the owning writer's serial queue, except load-time work that runs
/// before the writer exists. The write counters are read from the main thread
/// through `InboxStore`, so they sit behind `countersLock`.
final class InboxDatabase: @unchecked Sendable {
    static let schemaVersion = 1
    /// Small pages keep the fixed cost of one row change (leaf, index leaves, header
    /// page) inside the 16 KB write budget; see DECISIONS (#137).
    static let pageSize = 1024
    /// Checkpoint once the WAL holds this many frames (SQLite's default threshold;
    /// installing the WAL hook replaces the built-in auto-checkpoint).
    static let checkpointFrames = 1000

    struct Failure: Error, CustomStringConvertible {
        let code: Int32
        let message: String
        var description: String { "SQLite \(code)：\(message)" }
    }
    enum Corruption: Error, CustomStringConvertible {
        case missingSettings, missingBody(String), missingQueueText(String), verificationMismatch
        var description: String {
            switch self {
            case .missingSettings: "inbox.sqlite 缺少设置行"
            case .missingBody(let id): "回报 \(id) 缺少正文"
            case .missingQueueText(let id): "待播 \(id) 引用的回报正文不存在"
            case .verificationMismatch: "迁移校验不一致：读回的数据与 JSON 不同"
            }
        }
    }

    let url: URL
    private var db: OpaquePointer?
    private var statements: [String: OpaquePointer] = [:]
    private(set) var pageBytes = InboxDatabase.pageSize
    /// Sort keys of the committed generation; rows keep theirs until reordered.
    private var reportPositions: [String: Double] = [:]
    private var agentPositions: [String: Double] = [:]
    private var queuePositions: [String: Double] = [:]

    private let countersLock = NSLock()
    private var committedTransactions = 0
    private var walBytes = 0
    /// WAL frames after the previous commit, maintained by the WAL hook.
    private var walFrames = 0
    var commitCount: Int { countersLock.withLock { committedTransactions } }
    /// Bytes appended to the WAL by commits: frames × (page size + 24-byte frame
    /// header). A checkpoint later copies those same pages into the main file;
    /// it is not counted again.
    var writtenBytes: Int { countersLock.withLock { walBytes } }

    init(url: URL) throws {
        self.url = url
        var handle: OpaquePointer?
        let rc = sqlite3_open_v2(url.path, &handle, SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE | SQLITE_OPEN_NOMUTEX, nil)
        guard rc == SQLITE_OK, let handle else {
            let message = handle.map { String(cString: sqlite3_errmsg($0)) } ?? "无法打开数据库"
            sqlite3_close(handle)
            throw Failure(code: rc, message: message)
        }
        db = handle
        do {
            sqlite3_busy_timeout(handle, 2_000)
            // page_size only takes effect before the first table exists.
            try execute("PRAGMA page_size=\(Self.pageSize)")
            guard try scalarText("PRAGMA journal_mode=WAL")?.lowercased() == "wal" else {
                throw Failure(code: SQLITE_ERROR, message: "无法开启 WAL")
            }
            try execute("PRAGMA synchronous=NORMAL")
            try execute("""
                BEGIN IMMEDIATE;
                CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
                CREATE TABLE IF NOT EXISTS reports(seq INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, position REAL NOT NULL,
                    received_at REAL NOT NULL, source TEXT NOT NULL, identity TEXT NOT NULL, metadata BLOB NOT NULL);
                CREATE INDEX IF NOT EXISTS reports_received ON reports(received_at);
                CREATE INDEX IF NOT EXISTS reports_agent ON reports(source, identity);
                CREATE TABLE IF NOT EXISTS report_bodies(seq INTEGER PRIMARY KEY, text TEXT NOT NULL, requirement_context TEXT);
                CREATE TABLE IF NOT EXISTS agents(seq INTEGER PRIMARY KEY, identity TEXT NOT NULL UNIQUE, position REAL NOT NULL, profile BLOB NOT NULL);
                CREATE TABLE IF NOT EXISTS connections(position INTEGER PRIMARY KEY, connection BLOB NOT NULL);
                CREATE TABLE IF NOT EXISTS queue(seq INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, position REAL NOT NULL, job BLOB NOT NULL);
                CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value BLOB NOT NULL) WITHOUT ROWID;
                CREATE TABLE IF NOT EXISTS report_aliases(alias TEXT PRIMARY KEY, target TEXT NOT NULL) WITHOUT ROWID;
                COMMIT;
                """)
            pageBytes = Int(try scalarInt("PRAGMA page_size") ?? Int64(Self.pageSize))
            // #138: `hot` marks rows the memory hot zone holds; evicted rows stay as
            // cold history (hot = 0). Databases written by #137 hold only hot rows.
            if try !columnExists("reports", "hot") {
                try execute("ALTER TABLE reports ADD COLUMN hot INTEGER NOT NULL DEFAULT 1")
            }
        } catch {
            sqlite3_exec(handle, "ROLLBACK", nil, nil, nil)
            close()
            throw error
        }
        sqlite3_wal_hook(handle, inboxDatabaseWALHook, Unmanaged.passUnretained(self).toOpaque())
        for path in [url.path, url.path + "-wal", url.path + "-shm"] where FileManager.default.fileExists(atPath: path) {
            try? FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: path)
        }
    }

    deinit { close() }

    func close() {
        guard let db else { return }
        sqlite3_wal_hook(db, nil, nil)
        for statement in statements.values { sqlite3_finalize(statement) }
        statements = [:]
        sqlite3_close(db)
        self.db = nil
    }

    /// Called by SQLite after every commit, on the committing thread.
    fileprivate func walCommitted(frames: Int) {
        // After a completed checkpoint the next writer restarts the log at frame 0,
        // so a smaller count means every current frame is new.
        let added = frames >= walFrames ? frames - walFrames : frames
        walFrames = frames
        countersLock.withLock { walBytes += added * (pageBytes + 24) }
        if frames >= Self.checkpointFrames {
            var log: Int32 = 0, copied: Int32 = 0
            sqlite3_wal_checkpoint_v2(db, nil, SQLITE_CHECKPOINT_PASSIVE, &log, &copied)
        }
    }

    // MARK: Snapshot <-> rows

    /// True once a complete snapshot has been written (fresh store or finished migration).
    var isInitialized: Bool {
        get throws { try scalarText("SELECT value FROM meta WHERE key='schema_version'") != nil }
    }
    func meta(_ key: String) throws -> String? {
        try withStatement("SELECT value FROM meta WHERE key=?", [.text(key)]) { statement in
            sqlite3_step(statement) == SQLITE_ROW ? columnText(statement, 0) : nil
        }
    }

    func load() throws -> InboxSnapshot {
        guard let settingsData = try withStatement("SELECT value FROM settings WHERE key='snapshot'", [], { statement in
            sqlite3_step(statement) == SQLITE_ROW ? columnData(statement, 0) : nil
        }) else { throw Corruption.missingSettings }
        var snapshot = try Self.decoder.decode(InboxSnapshot.self, from: settingsData)
        var reportPositions: [String: Double] = [:], agentPositions: [String: Double] = [:], queuePositions: [String: Double] = [:]
        try each("""
            SELECT r.id, r.position, r.metadata, b.text, b.requirement_context
            FROM reports r LEFT JOIN report_bodies b ON b.seq = r.seq WHERE r.hot = 1 ORDER BY r.position
            """) { statement in
            let id = columnText(statement, 0) ?? ""
            guard sqlite3_column_type(statement, 3) != SQLITE_NULL else { throw Corruption.missingBody(id) }
            var report = try Self.decoder.decode(Report.self, from: columnData(statement, 2))
            report.text = columnText(statement, 3) ?? ""
            report.requirementContext = columnText(statement, 4)
            reportPositions[report.id] = sqlite3_column_double(statement, 1)
            snapshot.reports.append(report)
        }
        try each("SELECT identity, position, profile FROM agents ORDER BY position") { statement in
            agentPositions[columnText(statement, 0) ?? ""] = sqlite3_column_double(statement, 1)
            snapshot.agents.append(try Self.decoder.decode(AgentProfile.self, from: columnData(statement, 2)))
        }
        var texts: [String: String]?
        try each("SELECT id, position, job FROM queue ORDER BY position") { statement in
            queuePositions[columnText(statement, 0) ?? ""] = sqlite3_column_double(statement, 1)
            if texts == nil { texts = Dictionary(snapshot.reports.map { ($0.id, $0.text) }, uniquingKeysWith: { first, _ in first }) }
            let lookup = texts ?? [:]
            snapshot.queue.append(try Self.decodeJob(columnData(statement, 2)) { id in lookup[id] ?? (try? self.storedText(id)) ?? nil })
        }
        try each("SELECT connection FROM connections ORDER BY position") { statement in
            snapshot.connections.append(try Self.decoder.decode(SourceConnection.self, from: columnData(statement, 0)))
        }
        if snapshot.sourceReportAliases != nil {
            var aliases: [String: String] = [:]
            try each("SELECT alias, target FROM report_aliases") { statement in
                aliases[columnText(statement, 0) ?? ""] = columnText(statement, 1) ?? ""
            }
            snapshot.sourceReportAliases = aliases
        }
        self.reportPositions = reportPositions
        self.agentPositions = agentPositions
        self.queuePositions = queuePositions
        return snapshot
    }

    /// Replaces every row with `snapshot` in one transaction and records `meta`.
    /// With `verify`, the rows are read back inside the transaction and must equal
    /// `snapshot` field for field before the commit (migration).
    func replaceAll(with snapshot: InboxSnapshot, meta extra: [String: String], verify: Bool) throws {
        try transaction {
            for table in ["reports", "report_bodies", "agents", "connections", "queue", "settings", "report_aliases", "meta"] {
                try execute("DELETE FROM \(table)")
            }
            reportPositions = [:]; agentPositions = [:]; queuePositions = [:]
            try write(from: InboxSnapshot(), to: snapshot, writeEverything: true)
            for (key, value) in extra.merging(["schema_version": String(Self.schemaVersion)], uniquingKeysWith: { $1 }) {
                try run("INSERT INTO meta(key, value) VALUES(?, ?)", [.text(key), .text(value)])
            }
            if verify {
                let positions = (reportPositions, agentPositions, queuePositions)
                guard try load() == snapshot else { throw Corruption.verificationMismatch }
                (reportPositions, agentPositions, queuePositions) = positions
            }
        } rollback: { [self] in
            reportPositions = [:]; agentPositions = [:]; queuePositions = [:]
        }
    }

    /// Writes only the rows that differ between the committed generation `old`
    /// and `new`, in one transaction. On failure nothing is written and the
    /// in-memory sort keys stay at `old`.
    /// Reports in `evicted` (latest values, keyed by ID) that are not in `new` stay
    /// stored as cold rows (#138), inserted if they were never committed; every
    /// other removed report is deleted.
    func apply(from old: InboxSnapshot, to new: InboxSnapshot, evicted: [String: Report] = [:]) throws {
        let saved = (reportPositions, agentPositions, queuePositions)
        try transaction {
            try write(from: old, to: new, writeEverything: false, evicted: evicted)
        } rollback: { [self] in
            (reportPositions, agentPositions, queuePositions) = saved
        }
    }

    private func write(from old: InboxSnapshot, to new: InboxSnapshot, writeEverything: Bool, evicted: [String: Report] = [:]) throws {
        let change = InboxChangeSet.diff(old, new)
        guard writeEverything || !change.isEmpty || !evicted.isEmpty else { return }

        // Reports and bodies.
        let reportOrder = Self.positions(new.reports.map(\.id), previous: reportPositions)
        let oldReports = writeEverything ? [:] : Dictionary(old.reports.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        for id in change.removedReports {
            if let report = evicted[id] {
                try writeCold(report, committed: oldReports[id])
                continue
            }
            try run("DELETE FROM report_bodies WHERE seq=(SELECT seq FROM reports WHERE id=?)", [.text(id)])
            try run("DELETE FROM reports WHERE id=?", [.text(id)])
        }
        if !evicted.isEmpty {
            // Evicted before ever being committed (a burst larger than the hot zone).
            let newIDs = Set(new.reports.map(\.id))
            for (id, report) in evicted where oldReports[id] == nil && !newIDs.contains(id) {
                try writeCold(report, committed: nil)
            }
        }
        for report in new.reports {
            let position = reportOrder.keys[report.id] ?? 0
            // A cold row coming back into memory (replay of an older report, or a
            // source re-reading it) is updated in place instead of inserted twice.
            if change.addedReports.contains(report.id), !writeEverything, let seq = try storedSeq(report.id) {
                try run("UPDATE reports SET hot=1, position=?, received_at=?, metadata=? WHERE seq=?",
                        [.real(position), .real(report.receivedAt.timeIntervalSinceReferenceDate), .blob(try Self.metadata(report)), .int(seq)])
                try run("UPDATE report_bodies SET text=?, requirement_context=? WHERE seq=?",
                        [.text(report.text), report.requirementContext.map(Value.text) ?? .null, .int(seq)])
                continue
            }
            if change.addedReports.contains(report.id) || writeEverything {
                try insert(report, position: position, hot: true)
                continue
            }
            if change.changedReports.contains(report.id) {
                // Indexed columns are only set when they change, so a status change
                // touches the report's own leaf and nothing else.
                if oldReports[report.id]?.receivedAt != report.receivedAt {
                    try run("UPDATE reports SET metadata=?, received_at=? WHERE id=?",
                            [.blob(try Self.metadata(report)), .real(report.receivedAt.timeIntervalSinceReferenceDate), .text(report.id)])
                } else {
                    try run("UPDATE reports SET metadata=? WHERE id=?", [.blob(try Self.metadata(report)), .text(report.id)])
                }
                if change.changedBodies.contains(report.id) {
                    try run("UPDATE report_bodies SET text=?, requirement_context=? WHERE seq=(SELECT seq FROM reports WHERE id=?)",
                            [.text(report.text), report.requirementContext.map(Value.text) ?? .null, .text(report.id)])
                }
            }
            if reportOrder.renumbered {
                try run("UPDATE reports SET position=? WHERE id=?", [.real(position), .text(report.id)])
            }
        }
        reportPositions = reportOrder.keys

        // Profiles.
        let agentIDs = new.agents.map { Self.key($0.id) }
        let agentOrder = Self.positions(agentIDs, previous: agentPositions)
        for id in change.removedAgents { try run("DELETE FROM agents WHERE identity=?", [.text(Self.key(id))]) }
        for agent in new.agents {
            let key = Self.key(agent.id), position = agentOrder.keys[key] ?? 0
            if change.addedAgents.contains(agent.id) || writeEverything {
                try run("INSERT INTO agents(identity, position, profile) VALUES(?, ?, ?)", [.text(key), .real(position), .blob(try Self.encoder.encode(agent))])
                continue
            }
            if change.changedAgents.contains(agent.id) {
                try run("UPDATE agents SET profile=? WHERE identity=?", [.blob(try Self.encoder.encode(agent)), .text(key)])
            }
            if agentOrder.renumbered { try run("UPDATE agents SET position=? WHERE identity=?", [.real(position), .text(key)]) }
        }
        agentPositions = agentOrder.keys

        // Pending queue. A job whose text equals its report's body stores no copy of
        // it; such rows are rewritten when that body changes or the report goes away.
        let queueOrder = Self.positions(new.queue.map(\.id.uuidString), previous: queuePositions)
        let texts = new.queue.isEmpty ? [:] : Dictionary(new.reports.map { ($0.id, $0.text) }, uniquingKeysWith: { first, _ in first })
        for id in change.removedQueueJobs { try run("DELETE FROM queue WHERE id=?", [.text(id.uuidString)]) }
        for job in new.queue {
            let key = job.id.uuidString, position = queueOrder.keys[key] ?? 0
            if change.addedQueueJobs.contains(job.id) || writeEverything {
                try run("INSERT INTO queue(id, position, job) VALUES(?, ?, ?)", [.text(key), .real(position), .blob(try Self.encodeJob(job, reportText: texts[job.reportID]))])
                continue
            }
            if change.changedQueueJobs.contains(job.id) || change.changedBodies.contains(job.reportID) || change.removedReports.contains(job.reportID) {
                try run("UPDATE queue SET job=? WHERE id=?", [.blob(try Self.encodeJob(job, reportText: texts[job.reportID])), .text(key)])
            }
            if queueOrder.renumbered { try run("UPDATE queue SET position=? WHERE id=?", [.real(position), .text(key)]) }
        }
        queuePositions = queueOrder.keys

        if change.connectionsChanged || writeEverything {
            try execute("DELETE FROM connections")
            for (index, connection) in new.connections.enumerated() {
                try run("INSERT INTO connections(position, connection) VALUES(?, ?)", [.int(Int64(index)), .blob(try Self.encoder.encode(connection))])
            }
        }

        let settings = Self.settings(new)
        if writeEverything || Self.settings(old) != settings {
            try run("INSERT OR REPLACE INTO settings(key, value) VALUES('snapshot', ?)", [.blob(try Self.encoder.encode(settings))])
        }
        let oldAliases = writeEverything ? [:] : (old.sourceReportAliases ?? [:])
        let newAliases = new.sourceReportAliases ?? [:]
        if oldAliases != newAliases {
            for alias in oldAliases.keys where newAliases[alias] == nil { try run("DELETE FROM report_aliases WHERE alias=?", [.text(alias)]) }
            for (alias, target) in newAliases where oldAliases[alias] != target {
                try run("INSERT OR REPLACE INTO report_aliases(alias, target) VALUES(?, ?)", [.text(alias), .text(target)])
            }
        }
    }

    /// Everything outside the row tables. Aliases live in their own table; the
    /// settings row only remembers whether the dictionary exists.
    static func settings(_ snapshot: InboxSnapshot) -> InboxSnapshot {
        var value = snapshot
        value.agents = []; value.reports = []; value.queue = []; value.connections = []
        value.sourceReportAliases = snapshot.sourceReportAliases == nil ? nil : [:]
        return value
    }
    static func metadata(_ report: Report) throws -> Data {
        var value = report
        value.text = ""; value.requirementContext = nil
        return try encoder.encode(value)
    }
    /// Length-delimited, like `Report.id`, so no delimiter can collide.
    static func key(_ identity: AgentIdentity) -> String {
        [identity.source, identity.accountScope, identity.stableAgentID].map { "\($0.utf8.count):\($0)" }.joined()
    }
    static func encodeJob(_ job: SpeechJob, reportText: String?) throws -> Data {
        let data = try encoder.encode(job)
        guard let reportText, reportText == job.text,
              var object = try JSONSerialization.jsonObject(with: data) as? [String: Any] else { return data }
        object.removeValue(forKey: "text")
        object["textFromReport"] = true
        return try JSONSerialization.data(withJSONObject: object, options: [.sortedKeys])
    }
    static func decodeJob(_ data: Data, reportText: (String) -> String?) throws -> SpeechJob {
        guard var object = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              object["textFromReport"] != nil else { return try decoder.decode(SpeechJob.self, from: data) }
        let reportID = object["reportID"] as? String ?? ""
        guard let text = reportText(reportID) else { throw Corruption.missingQueueText(reportID) }
        object.removeValue(forKey: "textFromReport")
        object["text"] = text
        return try decoder.decode(SpeechJob.self, from: JSONSerialization.data(withJSONObject: object))
    }

    /// Sort keys that reproduce `ids` order. Rows already stored keep their key;
    /// new rows get a key between their stored neighbours. Only when the stored
    /// rows themselves were reordered (or a gap is exhausted) is everything
    /// renumbered, which rewrites every position.
    static func positions(_ ids: [String], previous: [String: Double]) -> (keys: [String: Double], renumbered: Bool) {
        let step = 1024.0
        func renumber() -> (keys: [String: Double], renumbered: Bool) {
            var keys: [String: Double] = [:]
            for (index, id) in ids.enumerated() { keys[id] = Double(index + 1) * step }
            return (keys, !previous.isEmpty)
        }
        var keys: [String: Double] = [:]
        var lastKept = -Double.infinity
        var pending: [String] = []
        func place(upTo upper: Double) -> Bool {
            guard !pending.isEmpty else { return true }
            let count = Double(pending.count)
            let low = lastKept.isFinite ? lastKept : (upper.isFinite ? upper - step * (count + 1) : 0)
            let high = upper.isFinite ? upper : low + step * (count + 1)
            let gap = (high - low) / (count + 1)
            var previousKey = low
            for (offset, id) in pending.enumerated() {
                let key = low + gap * Double(offset + 1)
                guard key > previousKey, key < high else { return false }
                keys[id] = key
                previousKey = key
            }
            pending = []
            return true
        }
        for id in ids {
            guard let key = previous[id] else { pending.append(id); continue }
            guard key > lastKept, place(upTo: key) else { return renumber() }
            keys[id] = key
            lastKept = key
        }
        guard place(upTo: .infinity) else { return renumber() }
        return (keys, false)
    }

    func historyCounts() throws -> InboxHistoryCounts {
        var result = InboxHistoryCounts(hot: 0, cold: 0, unread: 0)
        try rows("SELECT hot, count(*), sum(CASE WHEN json_extract(CAST(metadata AS TEXT), '$.isRead') = 1 THEN 0 ELSE 1 END) FROM reports GROUP BY hot", []) { statement in
            let count = Int(sqlite3_column_int64(statement, 1))
            if sqlite3_column_int(statement, 0) == 1 { result.hot += count } else { result.cold += count }
            result.unread += Int(sqlite3_column_int64(statement, 2))
            return true
        }
        return result
    }

    /// Only pending IDs that were not hot in the committed snapshot can overlap
    /// existing cold rows (e.g. replay). Query in bounded chunks, without bodies.
    func coldCounts(for ids: [String]) throws -> (rows: Int, unread: Int) {
        var count = 0, unread = 0
        for start in stride(from: 0, to: ids.count, by: 256) {
            let chunk = Array(ids[start..<min(start + 256, ids.count)])
            let placeholders = Array(repeating: "?", count: chunk.count).joined(separator: ",")
            try rows("SELECT count(*), coalesce(sum(CASE WHEN json_extract(CAST(metadata AS TEXT), '$.isRead') = 1 THEN 0 ELSE 1 END), 0) FROM reports WHERE hot=0 AND id IN (\(placeholders))", chunk.map(Value.text)) { row in
                count += Int(sqlite3_column_int64(row, 0))
                unread += Int(sqlite3_column_int64(row, 1))
                return true
            }
        }
        return (count, unread)
    }

    // MARK: Cold zone (#138)

    private func insert(_ report: Report, position: Double, hot: Bool) throws {
        try run("INSERT INTO reports(id, position, received_at, source, identity, metadata, hot) VALUES(?, ?, ?, ?, ?, ?, ?)",
                [.text(report.id), .real(position), .real(report.receivedAt.timeIntervalSinceReferenceDate),
                 .text(report.agent.source), .text(Self.key(report.agent)), .blob(try Self.metadata(report)), .int(hot ? 1 : 0)])
        try run("INSERT INTO report_bodies(seq, text, requirement_context) VALUES(?, ?, ?)",
                [.int(sqlite3_last_insert_rowid(db)), .text(report.text), report.requirementContext.map(Value.text) ?? .null])
    }

    /// Turns an evicted report into a cold row. An unchanged committed row only
    /// flips its flag; changes made since the last commit are written with it.
    private func writeCold(_ report: Report, committed: Report?) throws {
        if let committed, committed == report {
            try run("UPDATE reports SET hot=0 WHERE id=?", [.text(report.id)])
            return
        }
        guard let seq = try storedSeq(report.id) else {
            try insert(report, position: 0, hot: false)
            return
        }
        try run("UPDATE reports SET hot=0, received_at=?, metadata=? WHERE seq=?",
                [.real(report.receivedAt.timeIntervalSinceReferenceDate), .blob(try Self.metadata(report)), .int(seq)])
        if committed?.text != report.text || committed?.requirementContext != report.requirementContext {
            try run("UPDATE report_bodies SET text=?, requirement_context=? WHERE seq=?",
                    [.text(report.text), report.requirementContext.map(Value.text) ?? .null, .int(seq)])
        }
    }

    static let lastTrimKey = "last_cold_trim"

    private func storedSeq(_ id: String) throws -> Int64? {
        try withStatement("SELECT seq FROM reports WHERE id=?", [.text(id)]) { statement in
            sqlite3_step(statement) == SQLITE_ROW ? sqlite3_column_int64(statement, 0) : nil
        }
    }
    private func storedText(_ id: String) throws -> String? {
        try withStatement("SELECT b.text FROM reports r JOIN report_bodies b ON b.seq = r.seq WHERE r.id=?", [.text(id)]) { statement in
            sqlite3_step(statement) == SQLITE_ROW ? columnText(statement, 0) : nil
        }
    }
    private func columnExists(_ table: String, _ column: String) throws -> Bool {
        var found = false
        try each("PRAGMA table_info(\(table))") { statement in
            if columnText(statement, 1) == column { found = true }
        }
        return found
    }

    /// One read of stored rows for the history page: the reports, plus the IDs of
    /// rows skipped because their body is missing (one damaged row must not hide
    /// the rows after it), and the position of the last row read, skipped or not.
    struct HistoryRows: Sendable {
        var reports: [Report] = []
        var missingBodies: [String] = []
        var scanned = 0
        var last: InboxHistoryCursor?
    }

    /// Stored reports, hot and cold, after `cursor` in history order (newest
    /// `receivedAt` first, ties by ID ascending). A row without a body is skipped
    /// and listed in `missingBodies`; any other read failure throws.
    func historyRows(after cursor: InboxHistoryCursor?, limit: Int) throws -> HistoryRows {
        let columns = "SELECT r.id, r.metadata, b.text, b.requirement_context, r.received_at FROM reports r LEFT JOIN report_bodies b ON b.seq = r.seq"
        let order = "ORDER BY r.received_at DESC, r.id ASC LIMIT ?"
        let sql: String, values: [Value]
        if let cursor {
            sql = "\(columns) WHERE r.received_at < ?1 OR (r.received_at = ?1 AND r.id > ?2) ORDER BY r.received_at DESC, r.id ASC LIMIT ?3"
            values = [.real(cursor.receivedAt.timeIntervalSinceReferenceDate), .text(cursor.id), .int(Int64(limit))]
        } else {
            sql = "\(columns) \(order)"
            values = [.int(Int64(limit))]
        }
        var result = HistoryRows()
        try rows(sql, values) { statement in
            let id = columnText(statement, 0) ?? ""
            result.scanned += 1
            result.last = InboxHistoryCursor(receivedAt: Date(timeIntervalSinceReferenceDate: sqlite3_column_double(statement, 4)), id: id)
            guard sqlite3_column_type(statement, 2) != SQLITE_NULL else {
                result.missingBodies.append(id)
                return true
            }
            var report = try Self.decoder.decode(Report.self, from: columnData(statement, 1))
            report.text = columnText(statement, 2) ?? ""
            report.requirementContext = columnText(statement, 3)
            result.reports.append(report)
            return true
        }
        return result
    }

    /// Outcome of `updateColdReports`: rows that matched the filter, and how many
    /// of them actually changed.
    struct ColdUpdate: Sendable {
        var matched = 0
        var changed = 0
    }

    /// Applies `mutate` to cold rows (`hot = 0`): the one with `id`, or every cold
    /// row when `id` is nil. `unreadOnly` skips rows already marked read before
    /// decoding them. Batches of 500 rows commit separately (the change is
    /// idempotent); a batch without changes writes nothing. Returns how many rows
    /// matched and how many changed: a cold report that already has the requested
    /// state matches without changing, while an unknown ID matches nothing.
    @discardableResult
    func updateColdReports(_ id: String?, unreadOnly: Bool = false, _ mutate: (inout Report) -> Void) throws -> ColdUpdate {
        var changed = 0, matched = 0
        var after: Int64 = 0
        let filter = (id == nil ? "" : " AND id = ?2") + (unreadOnly ? " AND instr(metadata, CAST('\"isRead\":true' AS BLOB)) = 0" : "")
        while true {
            var batch: [(seq: Int64, report: Report)] = []
            let values: [Value] = id.map { [.int(after), .text($0)] } ?? [.int(after)]
            try rows("SELECT seq, metadata FROM reports WHERE hot = 0 AND seq > ?1\(filter) ORDER BY seq LIMIT 500", values) { statement in
                batch.append((sqlite3_column_int64(statement, 0), try Self.decoder.decode(Report.self, from: columnData(statement, 1))))
                return true
            }
            guard let last = batch.last else { break }
            after = last.seq
            matched += batch.count
            var updates: [(seq: Int64, metadata: Data)] = []
            for item in batch {
                var report = item.report
                mutate(&report)
                if report != item.report { updates.append((item.seq, try Self.metadata(report))) }
            }
            if !updates.isEmpty {
                try transaction {
                    for update in updates { try run("UPDATE reports SET metadata=? WHERE seq=?", [.blob(update.metadata), .int(update.seq)]) }
                } rollback: {}
                changed += updates.count
            }
            if batch.count < 500 { break }
        }
        return ColdUpdate(matched: matched, changed: changed)
    }

    /// Database bytes in use: pages minus the free list, so space freed by an
    /// earlier trim (the file does not shrink) is not counted again.
    func usedBytes() throws -> Int {
        let pages = try scalarInt("PRAGMA page_count") ?? 0
        let free = try scalarInt("PRAGMA freelist_count") ?? 0
        return Int(pages - free) * pageBytes
    }

    /// Latest `receivedAt` in the database for each requested identity, using the
    /// `(source, identity, received_at DESC)` index (`reports_agent`) without reading bodies.
    func latestReceivedAt(for identities: Set<AgentIdentity>) throws -> [AgentIdentity: Date] {
        var result: [AgentIdentity: Date] = [:]
        for identity in identities {
            try rows("SELECT max(received_at) FROM reports WHERE source = ?1 AND identity = ?2",
                     [.text(identity.source), .text(Self.key(identity))]) { statement in
                if sqlite3_column_type(statement, 0) != SQLITE_NULL {
                    result[identity] = Date(timeIntervalSinceReferenceDate: sqlite3_column_double(statement, 0))
                }
                return false
            }
        }
        return result
    }

    /// Deletes cold rows by `InboxRetention.coldRemovals` and records the trim in
    /// `meta`. Returns nil when nothing was removed (the previous record stays).
    func pruneCold(now: Date, pinned: Set<AgentIdentity>, rowLimit: Int = InboxRetention.coldRowLimit,
                   byteLimit: Int = InboxRetention.coldByteLimit) throws -> InboxColdTrim? {
        let cutoff = now.addingTimeInterval(-InboxRetention.coldAge)
        let totalRows = Int(try scalarInt("SELECT count(*) FROM reports") ?? 0)
        let totalBytes = try usedBytes()
        var sessions: [AgentIdentity] = []
        try rows("SELECT identity FROM reports GROUP BY identity ORDER BY max(received_at) DESC", []) { statement in
            if let identity = Self.identity(columnText(statement, 0) ?? "") { sessions.append(identity) }
            return true
        }
        let kept = InboxRetention.keptSessions(newestFirst: sessions, pinned: pinned)
        // Within both caps only rows past the age limit or outside the kept sessions
        // can go; otherwise the whole cold zone is a candidate, oldest first.
        let overCaps = totalRows > rowLimit || totalBytes > byteLimit
        let dropped = sessions.filter { !kept.contains($0) && !InboxRetention.isProtected($0, pinned: pinned) }
        var candidates: [InboxRetention.ColdRow] = []
        let sql = """
            SELECT r.id, r.identity, r.received_at,
                   length(r.metadata) + coalesce(length(CAST(b.text AS BLOB)), 0) + coalesce(length(CAST(b.requirement_context AS BLOB)), 0)
            FROM reports r LEFT JOIN report_bodies b ON b.seq = r.seq
            WHERE r.hot = 0\(overCaps || !dropped.isEmpty ? "" : " AND r.received_at < ?1") ORDER BY r.received_at ASC, r.id DESC
            """
        try rows(sql, overCaps || !dropped.isEmpty ? [] : [.real(cutoff.timeIntervalSinceReferenceDate)]) { statement in
            guard let identity = Self.identity(columnText(statement, 1) ?? "") else { return true }
            candidates.append(.init(id: columnText(statement, 0) ?? "", agent: identity,
                                    receivedAt: Date(timeIntervalSinceReferenceDate: sqlite3_column_double(statement, 2)),
                                    bytes: Int(sqlite3_column_int64(statement, 3))))
            return true
        }
        let removed = InboxRetention.coldRemovals(candidates, totalRows: totalRows, totalBytes: totalBytes, now: now,
                                                  pinned: pinned, keptSessions: kept, rowLimit: rowLimit, byteLimit: byteLimit)
        guard !removed.isEmpty else { return nil }
        let previous = try lastColdTrim()
        let inheritedProfiles = previous?.at == now ? previous?.removedProfiles ?? 0 : 0
        var trim = InboxColdTrim(removed: removed.count, removedProfiles: inheritedProfiles, earliest: nil, at: now)
        try transaction {
            for id in removed {
                try run("DELETE FROM report_bodies WHERE seq=(SELECT seq FROM reports WHERE id=?)", [.text(id)])
                try run("DELETE FROM reports WHERE id=?", [.text(id)])
            }
            try rows("SELECT identity, received_at FROM reports ORDER BY received_at ASC", []) { statement in
                guard let identity = Self.identity(columnText(statement, 0) ?? ""),
                      !InboxRetention.isProtected(identity, pinned: pinned) else { return true }
                trim.earliest = Date(timeIntervalSinceReferenceDate: sqlite3_column_double(statement, 1))
                return false
            }
            let record = String(decoding: try Self.encoder.encode(trim), as: UTF8.self)
            try run("INSERT OR REPLACE INTO meta(key, value) VALUES(?, ?)", [.text(Self.lastTrimKey), .text(record)])
        } rollback: {}
        return trim
    }

    func recordProfileTrim(removedProfiles: Int, now: Date, pinned: Set<AgentIdentity>) throws -> InboxColdTrim? {
        guard removedProfiles > 0 else { return nil }
        let previous = try lastColdTrim()
        let inheritedReports = previous?.at == now ? previous?.removed ?? 0 : 0
        let inheritedProfiles = previous?.at == now ? previous?.removedProfiles ?? 0 : 0
        var trim = InboxColdTrim(removed: inheritedReports, removedProfiles: inheritedProfiles + removedProfiles, earliest: nil, at: now)
        try transaction {
            try rows("SELECT identity, received_at FROM reports ORDER BY received_at ASC", []) { statement in
                guard let identity = Self.identity(columnText(statement, 0) ?? ""),
                      !InboxRetention.isProtected(identity, pinned: pinned) else { return true }
                trim.earliest = Date(timeIntervalSinceReferenceDate: sqlite3_column_double(statement, 1))
                return false
            }
            let record = String(decoding: try Self.encoder.encode(trim), as: UTF8.self)
            try run("INSERT OR REPLACE INTO meta(key, value) VALUES(?, ?)", [.text(Self.lastTrimKey), .text(record)])
        } rollback: {}
        return trim
    }

    func lastColdTrim() throws -> InboxColdTrim? {
        guard let record = try meta(Self.lastTrimKey) else { return nil }
        return try? Self.decoder.decode(InboxColdTrim.self, from: Data(record.utf8))
    }

    /// Inverse of `key(_:)`.
    static func identity(_ key: String) -> AgentIdentity? {
        let bytes = Array(key.utf8)
        var parts: [String] = []
        var index = 0
        while index < bytes.count {
            guard let colon = bytes[index...].firstIndex(of: UInt8(ascii: ":")),
                  let count = Int(String(decoding: bytes[index..<colon], as: UTF8.self)),
                  colon + 1 + count <= bytes.count else { return nil }
            parts.append(String(decoding: bytes[(colon + 1)..<(colon + 1 + count)], as: UTF8.self))
            index = colon + 1 + count
        }
        guard parts.count == 3 else { return nil }
        return AgentIdentity(source: parts[0], accountScope: parts[1], stableAgentID: parts[2])
    }

    // MARK: SQLite plumbing

    enum Value {
        case text(String), blob(Data), real(Double), int(Int64), null
    }
    static let encoder: JSONEncoder = {
        let encoder = JSONEncoder(); encoder.outputFormatting = [.sortedKeys]; return encoder
    }()
    static let decoder = JSONDecoder()

    private func failure(_ rc: Int32) -> Failure {
        Failure(code: rc, message: db.map { String(cString: sqlite3_errmsg($0)) } ?? "数据库未打开")
    }
    func execute(_ sql: String) throws {
        guard let db else { throw failure(SQLITE_MISUSE) }
        let rc = sqlite3_exec(db, sql, nil, nil, nil)
        guard rc == SQLITE_OK else { throw failure(rc) }
    }
    private func transaction(_ body: () throws -> Void, rollback: () -> Void) throws {
        try execute("BEGIN IMMEDIATE")
        do {
            try body()
            try execute("COMMIT")
        } catch {
            sqlite3_exec(db, "ROLLBACK", nil, nil, nil)
            rollback()
            throw error
        }
        countersLock.withLock { committedTransactions += 1 }
    }
    private func statement(_ sql: String) throws -> OpaquePointer {
        if let cached = statements[sql] { return cached }
        guard let db else { throw failure(SQLITE_MISUSE) }
        var statement: OpaquePointer?
        let rc = sqlite3_prepare_v2(db, sql, -1, &statement, nil)
        guard rc == SQLITE_OK, let statement else { sqlite3_finalize(statement); throw failure(rc) }
        statements[sql] = statement
        return statement
    }
    private func withStatement<T>(_ sql: String, _ values: [Value], _ body: (OpaquePointer) throws -> T) throws -> T {
        let statement = try statement(sql)
        defer { sqlite3_reset(statement); sqlite3_clear_bindings(statement) }
        for (index, value) in values.enumerated() {
            let position = Int32(index + 1)
            let rc: Int32
            switch value {
            case .text(let text):
                rc = text.withCString { sqlite3_bind_text(statement, position, $0, Int32(text.utf8.count), inboxDatabaseTransient) }
            case .blob(let data):
                rc = data.withUnsafeBytes { bytes in
                    bytes.count == 0 ? sqlite3_bind_zeroblob(statement, position, 0)
                        : sqlite3_bind_blob(statement, position, bytes.baseAddress, Int32(bytes.count), inboxDatabaseTransient)
                }
            case .real(let number): rc = sqlite3_bind_double(statement, position, number)
            case .int(let number): rc = sqlite3_bind_int64(statement, position, number)
            case .null: rc = sqlite3_bind_null(statement, position)
            }
            guard rc == SQLITE_OK else { throw failure(rc) }
        }
        return try body(statement)
    }
    private func run(_ sql: String, _ values: [Value]) throws {
        try withStatement(sql, values) { statement in
            let rc = sqlite3_step(statement)
            guard rc == SQLITE_DONE || rc == SQLITE_ROW else { throw failure(rc) }
        }
    }
    private func each(_ sql: String, _ row: (OpaquePointer) throws -> Void) throws {
        try withStatement(sql, []) { statement in
            while true {
                let rc = sqlite3_step(statement)
                if rc == SQLITE_DONE { return }
                guard rc == SQLITE_ROW else { throw failure(rc) }
                try row(statement)
            }
        }
    }
    /// Steps a parameterised query; `row` returns false to stop early.
    private func rows(_ sql: String, _ values: [Value], _ row: (OpaquePointer) throws -> Bool) throws {
        try withStatement(sql, values) { statement in
            while true {
                let rc = sqlite3_step(statement)
                if rc == SQLITE_DONE { return }
                guard rc == SQLITE_ROW else { throw failure(rc) }
                guard try row(statement) else { return }
            }
        }
    }
    private func scalarText(_ sql: String) throws -> String? {
        try withStatement(sql, []) { statement in
            let rc = sqlite3_step(statement)
            guard rc == SQLITE_ROW || rc == SQLITE_DONE else { throw failure(rc) }
            return rc == SQLITE_ROW ? columnText(statement, 0) : nil
        }
    }
    private func scalarInt(_ sql: String) throws -> Int64? {
        try withStatement(sql, []) { statement in
            let rc = sqlite3_step(statement)
            guard rc == SQLITE_ROW || rc == SQLITE_DONE else { throw failure(rc) }
            return rc == SQLITE_ROW ? sqlite3_column_int64(statement, 0) : nil
        }
    }
    private func columnText(_ statement: OpaquePointer, _ column: Int32) -> String? {
        guard sqlite3_column_type(statement, column) != SQLITE_NULL, let text = sqlite3_column_text(statement, column) else { return nil }
        let count = Int(sqlite3_column_bytes(statement, column))
        return String(decoding: UnsafeRawBufferPointer(start: UnsafeRawPointer(text), count: count), as: UTF8.self)
    }
    private func columnData(_ statement: OpaquePointer, _ column: Int32) -> Data {
        let count = Int(sqlite3_column_bytes(statement, column))
        guard count > 0, let bytes = sqlite3_column_blob(statement, column) else { return Data() }
        return Data(bytes: bytes, count: count)
    }
}

private let inboxDatabaseTransient = unsafeBitCast(-1, to: sqlite3_destructor_type.self)

private func inboxDatabaseWALHook(_ context: UnsafeMutableRawPointer?, _ db: OpaquePointer?, _ name: UnsafePointer<CChar>?, _ frames: Int32) -> Int32 {
    if let context { Unmanaged<InboxDatabase>.fromOpaque(context).takeUnretainedValue().walCommitted(frames: Int(frames)) }
    return SQLITE_OK
}

/// Opens the SQLite inbox, migrating an existing v4 (or older) JSON store on
/// first launch (#137).
enum InboxDatabaseOpening {
    enum Outcome {
        case database(SQLiteInboxWriter, InboxSnapshot, loadedFileDate: Date?)
        /// SQLite could not take over; the store keeps running on JSON and the
        /// next launch retries. `reason` is shown in the status panel.
        case json(reason: String)
    }

    static let fallbackPrefix = "v4 迁移失败，继续使用 JSON，下次启动重试："

    static func open(database: URL, legacy: InboxPersistence, now: Date = .now) throws -> Outcome {
        let files = FileManager.default
        let legacyURL = legacy.url
        let hasLegacy = files.fileExists(atPath: legacyURL.path)
        let existed = files.fileExists(atPath: database.path)
        let opened: InboxDatabase
        do {
            try files.createDirectory(at: database.deletingLastPathComponent(), withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
            opened = try InboxDatabase(url: database)
        } catch {
            if !existed { removeDatabaseFiles(database) }
            // Without a JSON store to fall back to, a store we cannot open must not be
            // silently replaced by an empty one.
            guard hasLegacy, !existed || !isRegularFile(database) else { throw error }
            return .json(reason: fallbackPrefix + "无法打开 \(database.lastPathComponent)：\(error)")
        }
        do {
            if try opened.isInitialized {
                let snapshot = try opened.load()
                // A crash between the migration commit and the rename leaves the JSON
                // behind; the database is authoritative, so finish the backup now.
                if hasLegacy { backUp(legacy, now: now) }
                return .database(SQLiteInboxWriter(database: opened, committed: snapshot), snapshot, loadedFileDate: modificationDate(database))
            }
        } catch {
            opened.close()
            throw error
        }
        guard hasLegacy else {
            do {
                let snapshot = InboxSnapshot()
                try opened.replaceAll(with: snapshot, meta: ["created_at": stamp(now)], verify: false)
                return .database(SQLiteInboxWriter(database: opened, committed: snapshot), snapshot, loadedFileDate: nil)
            } catch {
                opened.close()
                if !existed { removeDatabaseFiles(database) }
                throw error
            }
        }
        let snapshot: InboxSnapshot
        let loadedDate = modificationDate(legacyURL)
        do {
            snapshot = try legacy.load().0
        } catch {
            // The JSON store itself is unreadable: leave every file as it is and let
            // the JSON path report it exactly as before (no empty database left behind).
            opened.close()
            if !existed { removeDatabaseFiles(database) }
            return .json(reason: "旧收件箱无法读取，未迁移：\(error)")
        }
        do {
            try opened.replaceAll(with: snapshot, meta: ["migrated_from": legacyURL.lastPathComponent, "migrated_at": stamp(now)], verify: true)
        } catch {
            opened.close()
            if !existed { removeDatabaseFiles(database) }
            return .json(reason: fallbackPrefix + "\(error)")
        }
        backUp(legacy, now: now)
        return .database(SQLiteInboxWriter(database: opened, committed: snapshot), snapshot, loadedFileDate: loadedDate)
    }

    /// Renames the manifest and its body generations to `.migrated-<timestamp>`;
    /// never deletes them. Best effort: a failure is retried on the next launch.
    static func backUp(_ legacy: InboxPersistence, now: Date) {
        let files = FileManager.default
        let directory = legacy.url.deletingLastPathComponent()
        let suffix = ".migrated-" + stamp(now)
        let prefix = legacy.url.lastPathComponent + ".bodies-"
        let names = (try? files.contentsOfDirectory(atPath: directory.path)) ?? []
        for name in names where name.hasPrefix(prefix) && name.hasSuffix(".json") {
            try? files.moveItem(at: directory.appendingPathComponent(name), to: directory.appendingPathComponent(name + suffix))
        }
        try? files.moveItem(at: legacy.url, to: directory.appendingPathComponent(legacy.url.lastPathComponent + suffix))
    }
    static func stamp(_ date: Date) -> String {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.timeZone = TimeZone(identifier: "UTC")
        formatter.dateFormat = "yyyyMMdd'T'HHmmss'Z'"
        return formatter.string(from: date)
    }
    static func removeDatabaseFiles(_ database: URL) {
        for path in [database.path, database.path + "-wal", database.path + "-shm"] where isRegularFile(URL(fileURLWithPath: path)) {
            try? FileManager.default.removeItem(atPath: path)
        }
    }
    static func isRegularFile(_ url: URL) -> Bool {
        var directory: ObjCBool = false
        return FileManager.default.fileExists(atPath: url.path, isDirectory: &directory) && !directory.boolValue
    }
    /// The later of the main file and its WAL: commits land in the WAL first.
    static func modificationDate(_ url: URL) -> Date? {
        [url.path, url.path + "-wal"].compactMap {
            (try? FileManager.default.attributesOfItem(atPath: $0))?[.modificationDate] as? Date
        }.max()
    }
}

/// Serial SQLite writer (#137): the same staging/coalescing contract as
/// `BackgroundInboxWriter`, but each commit writes only the rows that differ
/// from the committed generation, inside one transaction.
final class SQLiteInboxWriter: InboxWriting, @unchecked Sendable {
    private let queue = DispatchQueue(label: "sonori.inbox-sqlite-writer", qos: .utility)
    let database: InboxDatabase
    private let lock = NSLock()
    private var staged: InboxSnapshot?
    /// Reports evicted from the hot zone since the last commit; they stay stored
    /// as cold rows (#138). Accumulates across coalesced submissions.
    private var stagedEvictions: [String: Report] = [:]
    /// Writer-queue only after init: the generation the database holds.
    private var committed: InboxSnapshot
    private var lastCommitOnMain = false
    var lastCommitRanOnMain: Bool { lock.withLock { lastCommitOnMain } }
    var commitCount: Int { database.commitCount }
    var writtenBytes: Int { database.writtenBytes }

    init(database: InboxDatabase, committed: InboxSnapshot) {
        self.database = database
        self.committed = committed
    }

    func submit(_ snapshot: InboxSnapshot) {
        lock.withLock {
            staged = snapshot
            forgetReturnedEvictions(snapshot)
        }
    }

    func submit(_ snapshot: InboxSnapshot, evicting evicted: [Report]) {
        lock.withLock {
            staged = snapshot
            forgetReturnedEvictions(snapshot)
            for report in evicted { stagedEvictions[report.id] = report }
        }
    }

    /// Caller holds `lock`. A staged eviction whose report is back in memory
    /// (replayed within the same coalescing window) no longer applies: if it
    /// later leaves again, a new eviction stages its latest value, while expiry
    /// must delete it rather than write the stale value as a cold row.
    private func forgetReturnedEvictions(_ snapshot: InboxSnapshot) {
        guard !stagedEvictions.isEmpty else { return }
        for report in snapshot.reports where stagedEvictions[report.id] != nil {
            stagedEvictions.removeValue(forKey: report.id)
        }
    }

    /// Merge pending hot state/evictions over stored counts without committing.
    /// This read must never shorten the application's write-coalescing window.
    func historyCounts(_ completion: @escaping @Sendable (Result<InboxHistoryCounts, Error>) -> Void) {
        queue.async { [self] in
            completion(Result {
                var counts = try database.historyCounts()
                let pending = lock.withLock { (staged, stagedEvictions) }
                guard let snapshot = pending.0 else { return counts }
                let evicted = Array(pending.1.values)
                let oldIDs = Set(committed.reports.map(\.id))
                let incoming = snapshot.reports + evicted
                let overlap = try database.coldCounts(for: incoming.filter { !oldIDs.contains($0.id) }.map(\.id))
                counts.hot += snapshot.reports.count - committed.reports.count
                counts.cold += evicted.count - overlap.rows
                counts.unread += incoming.filter { !$0.isRead }.count
                    - committed.reports.filter { !$0.isRead }.count - overlap.unread
                return counts
            })
        }
    }

    /// Runs `body` on the writer queue without blocking the caller. With
    /// `draining`, the staged generation is committed first, so the database
    /// agrees with memory about which rows are hot.
    func perform<T: Sendable>(draining: Bool, _ body: @escaping @Sendable (InboxDatabase) throws -> T,
                              completion: @escaping @Sendable (Result<T, Error>) -> Void) {
        queue.async { [self] in completion(run(draining: draining, body)) }
    }

    /// Waiting variant of `perform`, for synchronous persist mode only.
    func performNow<T: Sendable>(draining: Bool, _ body: @escaping @Sendable (InboxDatabase) throws -> T) throws -> T {
        let box = ResultBox<T>()
        let item = DispatchWorkItem { [self] in box.result = run(draining: draining, body) }
        queue.async(execute: item)
        item.wait()
        guard let result = box.result else { throw InboxFailure.missingReport }
        return try result.get()
    }

    private func run<T>(draining: Bool, _ body: (InboxDatabase) throws -> T) -> Result<T, Error> {
        if draining, let failure = drain() { return .failure(failure) }
        return Result { try body(database) }
    }

    func commitNow() throws {
        // Same waiting scheme as BackgroundInboxWriter: never on the caller's thread,
        // and the waiter's QoS is donated to the block.
        let result = FailureBox()
        let item = DispatchWorkItem { [self] in result.error = drain() }
        queue.async(execute: item)
        item.wait()
        if let failure = result.error { throw failure }
    }

    func commitInBackground(_ completion: @escaping @Sendable (String?) -> Void) {
        queue.async { [self] in completion(drain().map { "\($0)" }) }
    }

    private func drain() -> Error? {
        guard let pending = lock.withLock({ () -> (snapshot: InboxSnapshot, evicted: [String: Report])? in
            guard let value = staged else { return nil }
            let evicted = stagedEvictions
            staged = nil; stagedEvictions = [:]
            return (value, evicted)
        }) else { return nil }
        let (snapshot, evicted) = pending
        guard snapshot != committed || !evicted.isEmpty else { return nil }
        do {
            try database.apply(from: committed, to: snapshot, evicted: evicted)
            committed = snapshot
            lock.withLock { lastCommitOnMain = Thread.isMainThread }
            return nil
        } catch {
            lock.withLock {
                if staged == nil { staged = snapshot }
                stagedEvictions.merge(evicted) { newer, _ in newer }
                if let staged { forgetReturnedEvictions(staged) }
            }
            return error
        }
    }
}

final class ResultBox<T>: @unchecked Sendable {
    private let lock = NSLock()
    private var stored: Result<T, Error>?
    var result: Result<T, Error>? {
        get { lock.withLock { stored } }
        set { lock.withLock { stored = newValue } }
    }
}
