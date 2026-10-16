import XCTest
import SonoriCore
@testable import SonoriApp

@MainActor final class RuntimeHealthMonitorTests: XCTestCase {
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
