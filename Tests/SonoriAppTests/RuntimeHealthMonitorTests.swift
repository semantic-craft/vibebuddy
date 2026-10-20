import XCTest
import SonoriCore
@testable import SonoriApp

@MainActor final class RuntimeHealthMonitorTests: XCTestCase {
    /// #141: the status panel's Markdown export carries the health rows, with the in-memory counts.
    func testExportCarriesHealthRowsAndMemoryCounts() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("RuntimeHealth-\(UUID())")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let suite = "RuntimeHealth-\(UUID())", defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite); try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("state.json"))
        let agent = AgentProfile(id: .init(source: "codex", accountScope: "fixture", stableAgentID: "a"), name: "a", voice: store.defaultVoice)
        try store.save(agent)
        try store.receive(Report(nativeID: "r", agent: agent.id, text: "fixture", occurredAt: .now), historical: true)
        let clock = TestClock(now: Date(timeIntervalSince1970: 1_800_000_000))
        let health = RuntimeHealthMonitor(store: store, pollP95: { 0.2 }, subscribeMetricKit: false,
            probes: HealthProbes(footprint: { 1 }, cpuSeconds: { 1 }), clock: { clock.now })
        let dashboard = StatusDashboard(directory: root, isolated: true, defaults: defaults, writerOwned: true, health: health, activity: { (0, false, false) })

        await dashboard.refresh()
        XCTAssertNotNil(dashboard.health.first { $0.kind == .pollP95 }?.breach)
        XCTAssertTrue(dashboard.health.first { $0.kind == .counts }?.value.contains("回报 1 条、档案 1") == true)
        XCTAssertTrue(dashboard.exportText.contains("## 运行健康"))
        XCTAssertTrue(dashboard.exportText.contains("轮询每轮耗时 p95"))
        dashboard.stop()
    }
}

@MainActor private final class TestClock {
    var now: Date
    init(now: Date) { self.now = now }
}
