import XCTest
import CSQLite
import SonoriCore
@testable import SonoriApp

@MainActor final class RuntimeHealthMonitorTests: XCTestCase {
    func testColdRowsTriggerStorageWarningAndAppearInExport() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("HealthCold-\(UUID())")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"), database: root.appendingPathComponent("inbox.sqlite"))
        store.isPinned = { _ in false }
        let identity = AgentIdentity(source: "fixture", accountScope: "test", stableAgentID: "cold")
        let now = Date.now
        try store.update { state in
            state.reports = (0..<2001).map { Report(nativeID: "\($0)", agent: identity, text: "fixture", occurredAt: now, receivedAt: now.addingTimeInterval(-Double($0))) }
        }
        XCTAssertEqual(store.snapshot.reports.count, 2000)
        var thresholds = HealthThresholds()
        thresholds.storageLimitReports = 2223 // 90% ceiling = 2001
        let clock = TestClock(now: now)
        let monitor = RuntimeHealthMonitor(store: store, pollP95: { nil }, subscribeMetricKit: false, clock: { clock.now }, thresholds: thresholds)
        let dashboard = StatusDashboard(directory: root, isolated: true, defaults: UserDefaults(suiteName: "HealthCold-\(UUID())")!, writerOwned: true, health: monitor, activity: { (0, false, false) })
        await dashboard.refresh()
        XCTAssertNotNil(dashboard.health.first { $0.kind == .storage }?.breach)
        XCTAssertTrue(dashboard.exportText.contains("回报 2001 条"))
        XCTAssertTrue(dashboard.exportText.contains("冷区 1"))
        var connection: OpaquePointer?
        XCTAssertEqual(sqlite3_open(root.appendingPathComponent("inbox.sqlite").path, &connection), SQLITE_OK)
        defer { sqlite3_close(connection) }
        XCTAssertEqual(sqlite3_exec(connection, "ALTER TABLE reports RENAME TO hidden_reports", nil, nil, nil), SQLITE_OK)
        clock.now = now.addingTimeInterval(60)
        await dashboard.refresh()
        XCTAssertTrue(dashboard.exportText.contains("回报条数不可用"))
        XCTAssertNotNil(dashboard.health.first { $0.kind == .storage }?.breach)
        XCTAssertFalse(dashboard.exportText.contains("全部在阈值内"))
        dashboard.stop()
    }

    /// #141: "每小时写盘" comes from the #136 writer counter (`InboxStore.writtenBytes`),
    /// and the status panel's Markdown export carries the same health rows.
    func testWritesComeFromTheInboxWriterCounterAndExportCarriesHealth() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("RuntimeHealth-\(UUID())")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let suite = "RuntimeHealth-\(UUID())", defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite); try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox-v1.json"))
        let clock = TestClock(now: Date(timeIntervalSince1970: 1_800_000_000))
        var thresholds = HealthThresholds()
        thresholds.writtenBytesPerHour = 1 // any committed write must show as a breach
        let health = RuntimeHealthMonitor(store: store, pollP95: { nil }, subscribeMetricKit: false,
            probes: HealthProbes(footprint: { 1 }, cpuSeconds: { 1 }), clock: { clock.now }, thresholds: thresholds)
        let dashboard = StatusDashboard(directory: root, isolated: true, defaults: defaults, writerOwned: true, health: health, activity: { (0, false, false) })

        await dashboard.refresh()
        XCTAssertNil(dashboard.health.first { $0.kind == .writes }?.breach, "no write yet")
        try store.update { $0.paused = false } // synchronous commit through the writer
        XCTAssertGreaterThan(store.writtenBytes, 0)
        clock.now = clock.now.addingTimeInterval(60)
        await dashboard.refresh()

        XCTAssertNotNil(dashboard.health.first { $0.kind == .writes }?.breach)
        XCTAssertTrue(dashboard.health.first { $0.kind == .storage }?.value.contains("回报 0 条") == true)
        XCTAssertTrue(dashboard.exportText.contains("## 运行健康"))
        XCTAssertTrue(dashboard.exportText.contains("收件箱写盘（近 1 分钟）"))
        dashboard.stop()
    }
}

@MainActor private final class TestClock {
    var now: Date
    init(now: Date) { self.now = now }
}
