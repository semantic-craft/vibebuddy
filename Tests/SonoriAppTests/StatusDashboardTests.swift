import XCTest
@testable import SonoriCore
@testable import SonoriApp

@MainActor final class StatusDashboardTests: XCTestCase {
    func testIsolatedPanelCannotAcquireHostAssertionOrReadHostConfiguration() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("StatusPanel-\(UUID())")
        let suite = "StatusPanel-\(UUID())", defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite); try? FileManager.default.removeItem(at: root) }
        let dashboard = StatusDashboard(directory: root, isolated: true, defaults: defaults, writerOwned: true, activity: { (0,false,false) })
        XCTAssertFalse(dashboard.keepAwake); XCTAssertFalse(dashboard.soundEnabled); XCTAssertFalse(dashboard.readConfiguration)
        await dashboard.refresh()
        XCTAssertEqual(dashboard.facts.first { $0.id == "lock" }?.state, .unknown)
        dashboard.readConfiguration = true; dashboard.keepAwake = true; dashboard.manualTaskActive = true
        await dashboard.refresh()
        XCTAssertTrue(dashboard.facts.first { $0.id == "own-assertion" }?.evidence.contains("未创建真实断言") == true)
        XCTAssertTrue(dashboard.facts.first { $0.id == "magpie" }?.evidence.contains("隔离") == true)
        dashboard.stop()
    }
    /// Status page chips: picking a problem kind lands on the chain that has it and
    /// shows only those rows; chain tabs count their own problems.
    func testFilterChipsJumpToTheChainWithMatchingRows() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("StatusPanel-\(UUID())")
        let suite = "StatusPanel-\(UUID())", defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite); try? FileManager.default.removeItem(at: root) }
        let dashboard = StatusDashboard(directory: root, isolated: true, defaults: defaults, writerOwned: true, activity: { (0,false,false) })
        await dashboard.refresh()
        dashboard.stop()
        let health = [HealthMetric(kind: .footprint, title: "内存占用", value: "68 MB", threshold: "≤ 50 MB", breach: "超出 18 MB"),
                      HealthMetric(kind: .stalls, title: "主线程卡顿", value: "0 次", threshold: "≤ 3 次", breach: nil)]
        let backlog = StatusFact("backlog", "接收与桥接", "队列积压", .mismatch, "模拟：待播 12 条", "低于 10 条", "检查暂停与声音服务。", "测试夹具")
        let overview = StatusOverview(facts: dashboard.facts + [backlog], health: health)

        XCTAssertEqual(overview.section(for: .mismatch, from: .host), .bridge)
        XCTAssertEqual(overview.facts(in: .bridge, filter: .mismatch).map(\.id), ["backlog"])
        XCTAssertEqual(overview.section(for: .breach, from: .host), .health)
        XCTAssertEqual(overview.metrics(filter: .breach).map(\.id), ["footprint"])
        // The current chain already has unknown rows, so the chip does not move away.
        XCTAssertEqual(overview.section(for: .unknown, from: .host), .host)
        XCTAssertTrue(overview.facts(in: .host, filter: .unknown).allSatisfy { $0.state == .unknown })
        XCTAssertEqual(overview.issues(in: .bridge), 1)
        XCTAssertEqual(overview.issues(in: .health), 1)
        XCTAssertEqual(overview.issues(in: .host), 0)
    }
    /// The one-time import of a 0.7 inbox is reported in the panel's storage row.
    func testPanelShowsTheLegacyImportNotice() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("StatusPanel-\(UUID())")
        let suite = "StatusPanel-\(UUID())", defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite); try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let dashboard = StatusDashboard(directory: root, isolated: true, defaults: defaults, writerOwned: true,
                                        storageNotice: "已从旧收件箱导入 3 个说话者与 1 个连接；历史回报未保留。", activity: { (0,false,false) })
        await dashboard.refresh()
        let fact = try XCTUnwrap(dashboard.facts.first { $0.id == "inbox-storage" })
        XCTAssertTrue(fact.actual.contains("导入 3 个说话者"), fact.actual)
        XCTAssertNil(dashboard.facts.first { $0.id == "inbox-trim" })
        dashboard.stop()
    }
}
