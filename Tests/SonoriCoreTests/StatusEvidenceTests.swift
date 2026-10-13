import XCTest
import CSQLite
@testable import SonoriCore

@MainActor final class StatusEvidenceTests: XCTestCase {
    let epoch = Date(timeIntervalSince1970: 1_800_000_000)
    func fact(_ actual: String = "未知", state: EvidenceState = .unknown) -> StatusFact {
        StatusFact("test", "fixture", "状态", state, actual, "有直接证据", "先验证", "synthetic")
    }
    func testOwnAssertionGraceReactivationDisableAndFailure() {
        var acquired = 0, released: [UInt32] = []
        let controller = ActivityAwakeController(acquire: { acquired += 1; return 77 }, release: { released.append($0); return true })
        controller.update(enabled: false, active: true, now: epoch); XCTAssertEqual(acquired, 0)
        controller.update(enabled: true, active: true, now: epoch); XCTAssertEqual(controller.ownedID, 77)
        controller.update(enabled: true, active: false, now: epoch)
        controller.update(enabled: true, active: false, now: epoch.addingTimeInterval(119)); XCTAssertTrue(released.isEmpty)
        controller.update(enabled: true, active: true, now: epoch.addingTimeInterval(119)); XCTAssertNil(controller.releaseAt)
        controller.update(enabled: true, active: false, now: epoch.addingTimeInterval(120))
        controller.update(enabled: true, active: false, now: epoch.addingTimeInterval(240)); XCTAssertEqual(released, [77])
        controller.update(enabled: true, active: true, now: epoch.addingTimeInterval(241))
        controller.update(enabled: false, active: true, now: epoch.addingTimeInterval(242)); XCTAssertEqual(released, [77,77])
        var attempts = 0
        let failed = ActivityAwakeController(acquire: { attempts += 1; return nil }, release: { _ in XCTFail("No owned assertion to release"); return false })
        failed.update(enabled: true, active: true, now: epoch); XCTAssertTrue(failed.failed)
        failed.update(enabled: true, active: true, now: epoch.addingTimeInterval(59)); XCTAssertEqual(attempts, 1)
        failed.update(enabled: true, active: true, now: epoch.addingTimeInterval(60)); XCTAssertEqual(attempts, 2)
        let releaseFailed = ActivityAwakeController(acquire: { 88 }, release: { id in XCTAssertEqual(id,88); return false })
        releaseFailed.update(enabled: true, active: true, now: epoch); releaseFailed.stop()
        XCTAssertTrue(releaseFailed.failed); XCTAssertEqual(releaseFailed.ownedID,88, "failed release cannot be presented as released")
    }
    func testDebounceInitialSilenceCooldownAndUnknownSeparation() {
        var gate = StatusChangeGate()
        let a = [fact()], b = [fact("不一致", state: .mismatch)]
        let first = gate.sample(a, now: epoch); XCTAssertTrue(first.commit); XCTAssertFalse(first.sound)
        XCTAssertFalse(gate.sample(b, now: epoch.addingTimeInterval(1)).commit)
        XCTAssertFalse(gate.sample(a, now: epoch.addingTimeInterval(2)).commit)
        XCTAssertFalse(gate.sample(b, now: epoch.addingTimeInterval(3)).commit)
        XCTAssertFalse(gate.sample(b, now: epoch.addingTimeInterval(7)).commit)
        let changed = gate.sample(b, now: epoch.addingTimeInterval(8)); XCTAssertTrue(changed.commit); XCTAssertTrue(changed.sound)
        _ = gate.sample(a, now: epoch.addingTimeInterval(9))
        let recovery = gate.sample(a, now: epoch.addingTimeInterval(14)); XCTAssertTrue(recovery.commit); XCTAssertFalse(recovery.sound)
    }
    func testJournalOnlyChangesWriteCountsAreRealAndFileBounded() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("StatusJournal-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let url = root.appendingPathComponent("status.json"), journal = StatusJournal(url: url)
        XCTAssertTrue(try journal.record([fact()], now: epoch))
        let original = try Data(contentsOf: url)
        for _ in 0..<1000 { XCTAssertFalse(try journal.record([fact()], now: epoch.addingTimeInterval(1))) }
        XCTAssertEqual(try Data(contentsOf: url), original)
        _ = try journal.record([fact("different")], now: epoch)
        _ = try journal.record([fact()], now: epoch)
        XCTAssertEqual(journal.snapshot.records.last?.seen, 2)
        XCTAssertTrue(journal.markdown.contains("Seen 2×"))
        for i in 0..<100 { _ = try journal.record([fact("change-\(i)")], now: epoch) }
        XCTAssertEqual(journal.snapshot.records.count, 64)
        let data = try Data(contentsOf: url); XCTAssertLessThan(data.count, 128 * 1024)
        let decoded = try JSONDecoder().decode(StatusSnapshot.self, from: data)
        XCTAssertEqual(decoded.items[0].state, .unknown)
        XCTAssertFalse(decoded.items[0].expected.isEmpty); XCTAssertFalse(decoded.items[0].fixHint.isEmpty)
    }
    func testBridgeCountReadsMetadataOnlyAndRefusesWAL() throws {
        let home = FileManager.default.temporaryDirectory.appendingPathComponent("BridgeStatus-\(UUID())")
        defer { try? FileManager.default.removeItem(at: home) }
        let folder = home.appendingPathComponent(".tailmsg/codex-bridge")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let url = folder.appendingPathComponent("bridge.sqlite3")
        var db: OpaquePointer?
        XCTAssertEqual(sqlite3_open(url.path, &db), SQLITE_OK)
        XCTAssertEqual(sqlite3_exec(db, "CREATE TABLE messages(state TEXT, secret TEXT); INSERT INTO messages VALUES('pending','DO_NOT_EXPORT'),('retry','DO_NOT_EXPORT'),('delivered','DO_NOT_EXPORT');", nil, nil, nil), SQLITE_OK)
        sqlite3_close(db)
        try JSONSerialization.data(withJSONObject: ["bridge_home":folder.path]).write(to: home.appendingPathComponent(".tailmsg/codex-bridge.json"))
        let before = try Data(contentsOf: url)
        let facts = StatusConfigReader.read(home: home)
        XCTAssertTrue(facts.first { $0.id == "bridge-queue" }?.actual.contains("共 2 条") == true)
        XCTAssertEqual(try Data(contentsOf: url), before)
        XCTAssertEqual(try FileManager.default.contentsOfDirectory(atPath: folder.path), ["bridge.sqlite3"])
        XCTAssertFalse(String(decoding: try JSONEncoder().encode(facts), as: UTF8.self).contains("DO_NOT_EXPORT"))
        try Data().write(to: URL(fileURLWithPath: url.path + "-wal"))
        XCTAssertEqual(StatusConfigReader.read(home: home).first { $0.id == "bridge-queue" }?.state, .unknown)
    }
    func testSafeProjectionSecretRedactionRevisionAndSymlinkRefusal() throws {
        let home = FileManager.default.temporaryDirectory.appendingPathComponent("StatusConfig-\(UUID())")
        defer { try? FileManager.default.removeItem(at: home) }
        func write(_ path: String, _ object: Any) throws {
            let url = home.appendingPathComponent(path)
            try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
            try JSONSerialization.data(withJSONObject: object).write(to: url)
        }
        let secret = "DO_NOT_EXPORT_CREDENTIAL_OR_PRIVATE_MESSAGE"
        try write(".tailmsg/config.json", ["wake_rate": 60,"agents": ["codex": ["secret":secret]], "message":secret])
        try write(".tailmsg/codex-bridge.json", ["dispatcher_thread_id":UUID().uuidString, "instructions":secret])
        let group: [String: Any] = ["groups": [["id":"subscription-fallback", "members":["gpt-6", "cursor-grok"], "secret": secret]], "apiKey":secret]
        try write(".config/magpie/providers.json", group)
        let first = StatusConfigReader.sample(home: home)
        let encoded = String(decoding: try JSONEncoder().encode(first.facts), as: UTF8.self)
        XCTAssertFalse(encoded.contains(secret)); XCTAssertFalse(encoded.contains(home.path))
        XCTAssertTrue(first.facts.contains { $0.id == "wake" && $0.actual.contains("60 次 now／小时") })
        XCTAssertTrue(first.facts.contains { $0.id == "magpie" && $0.actual.contains("GPT → Cursor Grok") })
        try write(".tailmsg/codex-bridge.json", ["dispatcher_thread_id":UUID().uuidString, "instructions":secret])
        XCTAssertNotEqual(StatusConfigReader.sample(home: home).revision, first.revision, "entry changes are detected without exporting the ID")
        let cfg = home.appendingPathComponent(".tailmsg/config.json")
        try FileManager.default.removeItem(at: cfg)
        try FileManager.default.createSymbolicLink(at: cfg, withDestinationURL: home.appendingPathComponent(".config/magpie/providers.json"))
        XCTAssertEqual(StatusConfigReader.read(home: home).first?.state, .unknown)
    }
}
