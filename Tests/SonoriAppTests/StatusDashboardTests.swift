import XCTest
import SonoriCore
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
        XCTAssertEqual(dashboard.facts.first { $0.id == "wake" }?.state, .mismatch)
        dashboard.readConfiguration = true; dashboard.keepAwake = true; dashboard.manualTaskActive = true
        await dashboard.refresh()
        XCTAssertTrue(dashboard.facts.first { $0.id == "own-assertion" }?.evidence.contains("未创建真实断言") == true)
        XCTAssertTrue(dashboard.facts.first { $0.id == "magpie" }?.evidence.contains("隔离") == true)
        XCTAssertEqual(dashboard.facts.first { $0.id == "remote" }?.state, .unknown)
        dashboard.stop()
    }
}
