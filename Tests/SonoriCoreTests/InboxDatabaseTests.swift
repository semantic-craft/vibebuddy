import XCTest
import CSQLite
@testable import SonoriCore

/// SQLite inbox (#137): transactions, restart consistency and v4 migration.
/// Temporary folders and synthetic fixtures only; never the real inbox.
@MainActor final class InboxDatabaseTests: XCTestCase {
    let now = Date(timeIntervalSince1970: 1_800_000_000)

    private func folder() throws -> URL {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriSQLite-\(UUID())")
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        return url
    }
    private func open(_ root: URL) throws -> InboxStore {
        try InboxStore(url: root.appendingPathComponent("inbox-v1.json"), database: root.appendingPathComponent("inbox.sqlite"))
    }
    private func profile(_ name: String) -> AgentProfile {
        AgentProfile(id: .init(source: "codex", accountScope: "fixture", stableAgentID: name), name: name, voice: VoiceProfile(voiceID: "stub", language: "zh-CN"))
    }
    private func sql(_ root: URL, _ statements: String) {
        var db: OpaquePointer?
        XCTAssertEqual(sqlite3_open(root.appendingPathComponent("inbox.sqlite").path, &db), SQLITE_OK)
        defer { sqlite3_close(db) }
        XCTAssertEqual(sqlite3_exec(db, statements, nil, nil, nil), SQLITE_OK, String(cString: sqlite3_errmsg(db)))
    }
    private func names(_ root: URL) throws -> [String] {
        try FileManager.default.contentsOfDirectory(atPath: root.path).sorted()
    }
    /// Copies the synthetic v4 fixture in as `inbox-v1.json` plus the body file it names.
    @discardableResult private func installFixture(_ root: URL) throws -> (manifest: Data, bodies: Data, bodyName: String) {
        let manifestURL = try XCTUnwrap(Bundle.module.url(forResource: "inbox-v4-137", withExtension: "json", subdirectory: "Fixtures"))
        let bodiesURL = try XCTUnwrap(Bundle.module.url(forResource: "inbox-v4-137.bodies", withExtension: "json", subdirectory: "Fixtures"))
        let manifest = try Data(contentsOf: manifestURL), bodies = try Data(contentsOf: bodiesURL)
        struct Header: Decodable { var bodies: String }
        let bodyName = try JSONDecoder().decode(Header.self, from: manifest).bodies
        try manifest.write(to: root.appendingPathComponent("inbox-v1.json"))
        try bodies.write(to: root.appendingPathComponent(bodyName))
        return (manifest, bodies, bodyName)
    }
    /// The fixture as the existing JSON store reads it, in its own folder.
    private func fixtureThroughJSON() throws -> InboxSnapshot {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        try installFixture(root)
        return try InboxStore(url: root.appendingPathComponent("inbox-v1.json")).snapshot
    }

    /// Acceptance: a batch is one transaction. When it fails half-way (the report
    /// row is written, its body insert is refused), memory and the database both
    /// keep the previous generation, and the next batch commits normally.
    func testFailedTransactionKeepsThePreviousGenerationInMemoryAndOnDisk() throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let store = try open(root)
        let agent = profile("rollback")
        try store.save(agent)
        try store.receive(Report(nativeID: "first", agent: agent.id, text: "第一条", occurredAt: now), historical: true)
        let previous = store.snapshot

        sql(root, "CREATE TRIGGER refuse_body BEFORE INSERT ON report_bodies BEGIN SELECT RAISE(ABORT, 'injected failure'); END;")
        let second = Report(nativeID: "second", agent: agent.id, text: "第二条", occurredAt: now)
        XCTAssertThrowsError(try store.receive(second, historical: false))
        XCTAssertEqual(store.snapshot, previous, "memory keeps the previous generation")
        sql(root, "DROP TRIGGER refuse_body;")
        XCTAssertEqual(try open(root).snapshot, previous, "the report row written before the failure was rolled back")

        XCTAssertTrue(try store.receive(second, historical: false))
        let reopened = try open(root).snapshot
        XCTAssertEqual(reopened, store.snapshot)
        XCTAssertEqual(reopened.reports.map(\.nativeID), ["first", "second"])
    }

    /// Acceptance: after a restart, reports, the pending queue, read flags, voice
    /// choices, source switches, disconnected sessions and aliases are exactly as
    /// before, through a series of incremental row updates.
    func testRestartRestoresEveryPersistedField() throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let store = try open(root)
        let a = profile("alpha"), b = profile("beta")
        try store.save(a); try store.save(b)
        let reports = (0..<6).map { Report(nativeID: "turn-\($0)", agent: $0.isMultiple(of: 2) ? a.id : b.id, text: "合成回报 \($0)\n第二行", occurredAt: now.addingTimeInterval(Double($0))) }
        try store.receive(reports, historical: { _ in true })
        try store.markRead(reports[1].id, true)
        try store.enqueue(reports[2].id)
        try store.enqueue(reports[3].id)
        let job = try XCTUnwrap(store.snapshot.queue.first)
        try store.prepared(job, result: nil, text: "准备好的文本")
        var voiced = try XCTUnwrap(store.snapshot.agents.first { $0.id == b.id })
        voiced.voice = VoiceProfile(voiceID: "chosen-voice", language: "zh-CN", rate: 0.55, volume: 0.8, provider: "edge")
        voiced.overridesDefaults = true
        try store.save(voiced)
        try store.update { state in
            state.paused = true
            state.reports.removeAll { $0.id == reports[5].id }
            state.reports[0].requirementContext = "需求上下文"
            state.reports[0].text += "（补充）"
            var preferences = state.sourcePreferences ?? SourcePreferences()
            preferences.setEnabled(.antigravity, false)
            preferences.setEnabled(platform: "opencode", false)
            preferences.autoReceive = ["cursor": false]
            preferences.disconnectedSessions = [AgentIdentity(source: "cursor", accountScope: "fixture", stableAgentID: "gone")]
            state.sourcePreferences = preferences
            state.sourceReportAliases = ["alias-1": reports[0].id, "alias-2": reports[1].id]
            state.connections = [SourceConnection(path: "/fixture/a.jsonl", scope: "fixture", sessionID: "alpha")]
        }
        try store.update { $0.sourceReportAliases?["alias-2"] = nil }

        let reopened = try open(root)
        XCTAssertTrue(reopened.usesDatabase)
        XCTAssertEqual(reopened.snapshot, store.snapshot)
        XCTAssertEqual(reopened.snapshot.queue.first?.preparedText, "准备好的文本")
        XCTAssertEqual(reopened.snapshot.reports.first?.requirementContext, "需求上下文")
        XCTAssertEqual(reopened.snapshot.sourceReportAliases, ["alias-1": reports[0].id])
        XCTAssertFalse(FileManager.default.fileExists(atPath: root.appendingPathComponent("inbox-v1.json").path), "no JSON store is written alongside")
    }

    /// Acceptance: a synthetic v4 store migrates on first open with every field
    /// intact; the old files are renamed to `.migrated-<timestamp>`, not deleted.
    func testV4StoreMigratesWithEveryFieldAndKeepsRenamedBackups() throws {
        let expected = try fixtureThroughJSON()
        XCTAssertFalse(expected.queue.isEmpty)
        XCTAssertNotNil(expected.queue.first { $0.preparedText != nil })
        XCTAssertNotNil(expected.reports.first { $0.requirementContext != nil })
        XCTAssertFalse(expected.sourcePreferences?.disconnectedSessions?.isEmpty ?? true)
        XCTAssertFalse(expected.sourceReportAliases?.isEmpty ?? true)

        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let original = try installFixture(root)
        let store = try open(root)
        XCTAssertTrue(store.usesDatabase)
        XCTAssertNil(store.storageNotice)
        XCTAssertEqual(store.snapshot, expected)

        let files = try names(root)
        XCTAssertFalse(files.contains("inbox-v1.json"))
        XCTAssertFalse(files.contains(original.bodyName))
        let manifestBackup = try XCTUnwrap(files.first { $0.hasPrefix("inbox-v1.json.migrated-") })
        let bodiesBackup = try XCTUnwrap(files.first { $0.hasPrefix(original.bodyName + ".migrated-") })
        XCTAssertEqual(try Data(contentsOf: root.appendingPathComponent(manifestBackup)), original.manifest)
        XCTAssertEqual(try Data(contentsOf: root.appendingPathComponent(bodiesBackup)), original.bodies)

        let reopened = try open(root)
        XCTAssertTrue(reopened.usesDatabase)
        XCTAssertEqual(reopened.snapshot, expected)
    }

    /// Acceptance: a corrupt manifest or a missing body generation cannot be
    /// migrated. Nothing is renamed, deleted or replaced by an empty database; the
    /// JSON store reports its read failure exactly as before, and the next launch
    /// with the files repaired migrates.
    func testUnreadableV4StoreIsLeftUntouchedAndRetriedNextLaunch() throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let original = try installFixture(root)
        let manifestURL = root.appendingPathComponent("inbox-v1.json")
        let bodiesURL = root.appendingPathComponent(original.bodyName)

        try original.manifest.prefix(original.manifest.count / 2).write(to: manifestURL)
        XCTAssertThrowsError(try open(root))
        XCTAssertEqual(try names(root), ["inbox-v1.json", original.bodyName].sorted(), "corrupt manifest: no database, no rename")

        try original.manifest.write(to: manifestURL)
        try FileManager.default.removeItem(at: bodiesURL)
        XCTAssertThrowsError(try open(root))
        XCTAssertEqual(try names(root), ["inbox-v1.json"], "missing body generation: no database, no rename")
        XCTAssertEqual(try Data(contentsOf: manifestURL), original.manifest)

        try original.bodies.write(to: bodiesURL)
        let store = try open(root)
        XCTAssertTrue(store.usesDatabase, "the next launch retries and migrates")
        XCTAssertEqual(store.snapshot, try fixtureThroughJSON())
    }

    /// Acceptance: when SQLite cannot take over, the store keeps running on JSON
    /// with no data lost, `storageNotice` carries the reason for the status
    /// panel, and the next launch retries.
    func testMigrationFailureKeepsRunningOnJSONWithTheReasonAndRetries() throws {
        let expected = try fixtureThroughJSON()
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let original = try installFixture(root)
        let database = root.appendingPathComponent("inbox.sqlite")
        try FileManager.default.createDirectory(at: database, withIntermediateDirectories: false) // SQLite cannot open it

        let store = try open(root)
        XCTAssertFalse(store.usesDatabase)
        let notice = try XCTUnwrap(store.storageNotice)
        XCTAssertTrue(notice.contains("迁移失败"), notice)
        XCTAssertTrue(notice.contains("继续使用 JSON"), notice)
        XCTAssertEqual(store.snapshot, expected, "JSON keeps serving every report")
        XCTAssertEqual(try Data(contentsOf: root.appendingPathComponent(original.bodyName)), original.bodies)
        try store.markRead(expected.reports[1].id, true)
        XCTAssertEqual(try InboxStore(url: root.appendingPathComponent("inbox-v1.json")).snapshot.reports[1].isRead, true, "writes go to JSON meanwhile")
        XCTAssertFalse(try names(root).contains { $0.contains(".migrated-") }, "nothing renamed while SQLite failed")

        try FileManager.default.removeItem(at: database)
        let retried = try open(root)
        XCTAssertTrue(retried.usesDatabase)
        XCTAssertNil(retried.storageNotice)
        XCTAssertEqual(retried.snapshot, store.snapshot, "the retry migrates the JSON as last written")
    }
}
