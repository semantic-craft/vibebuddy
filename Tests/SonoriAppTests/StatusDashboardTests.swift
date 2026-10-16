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
    /// #137: when SQLite cannot take over, the store keeps running on JSON and the
    /// status panel names the reason instead of claiming SQLite.
    func testPanelShowsWhyTheInboxStillRunsOnJSON() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("StatusPanel-\(UUID())")
        let suite = "StatusPanel-\(UUID())", defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite); try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let json = root.appendingPathComponent("inbox-v1.json"), database = root.appendingPathComponent("inbox.sqlite")
        try InboxStore(url: json).update { $0.automatic = false }
        try FileManager.default.createDirectory(at: database, withIntermediateDirectories: false) // SQLite cannot open it
        let store = try InboxStore(url: json, database: database)
        let notice = try XCTUnwrap(store.storageNotice)

        let dashboard = StatusDashboard(directory: root, isolated: true, defaults: defaults, writerOwned: true,
                                        storage: (store.usesDatabase, store.storageNotice), activity: { (0,false,false) })
        await dashboard.refresh()
        let fact = try XCTUnwrap(dashboard.facts.first { $0.id == "inbox-storage" })
        XCTAssertEqual(fact.state, .mismatch)
        XCTAssertTrue(fact.actual.contains(notice), fact.actual)
        XCTAssertTrue(fact.actual.contains("JSON"), fact.actual)
        dashboard.stop()
    }
}
