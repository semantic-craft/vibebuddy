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
        XCTAssertEqual(dashboard.facts.first { $0.id == "wake" }?.state, .mismatch)
        dashboard.readConfiguration = true; dashboard.keepAwake = true; dashboard.manualTaskActive = true
        await dashboard.refresh()
        XCTAssertTrue(dashboard.facts.first { $0.id == "own-assertion" }?.evidence.contains("未创建真实断言") == true)
        XCTAssertTrue(dashboard.facts.first { $0.id == "magpie" }?.evidence.contains("隔离") == true)
        XCTAssertEqual(dashboard.facts.first { $0.id == "remote" }?.state, .unknown)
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
        let overview = StatusOverview(facts: dashboard.facts, health: health)

        XCTAssertEqual(overview.section(for: .mismatch, from: .host), .bridge)
        XCTAssertEqual(overview.facts(in: .bridge, filter: .mismatch).map(\.id), ["wake"])
        XCTAssertEqual(overview.section(for: .breach, from: .host), .health)
        XCTAssertEqual(overview.metrics(filter: .breach).map(\.id), ["footprint"])
        // The current chain already has unknown rows, so the chip does not move away.
        XCTAssertEqual(overview.section(for: .unknown, from: .host), .host)
        XCTAssertTrue(overview.facts(in: .host, filter: .unknown).allSatisfy { $0.state == .unknown })
        XCTAssertEqual(overview.issues(in: .bridge), 1)
        XCTAssertEqual(overview.issues(in: .health), 1)
        XCTAssertEqual(overview.issues(in: .host), 0)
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

    /// #138: after a cold-zone trim the panel shows "已裁剪 N 条，最早保留到 某日";
    /// before any trim there is no such row.
    func testPanelShowsColdTrimOnlyAfterATrim() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("StatusPanel-\(UUID())")
        let suite = "StatusPanel-\(UUID())", defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite); try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let store = try InboxStore(url: root.appendingPathComponent("inbox-v1.json"), database: root.appendingPathComponent("inbox.sqlite"))
        store.isPinned = { _ in false }
        let agent = AgentProfile(id: .init(source: "codex", accountScope: "fixture", stableAgentID: "trim"), name: "trim",
                                 voice: VoiceProfile(voiceID: "stub", language: "zh-CN"))
        try store.save(agent)
        let received = Date()
        // 2000 reports from the last 2000 seconds plus one from a day ago, which the
        // full hot zone evicts into the cold zone.
        let reports = (0..<2000).map { Report(nativeID: "\($0)", agent: agent.id, text: "回报", occurredAt: received.addingTimeInterval(-Double($0)), receivedAt: received.addingTimeInterval(-Double($0))) }
            + [Report(nativeID: "day-old", agent: agent.id, text: "回报", occurredAt: received.addingTimeInterval(-86_400), receivedAt: received.addingTimeInterval(-86_400))]
        try store.update { $0.reports += reports }

        let dashboard = StatusDashboard(directory: root, isolated: true, defaults: defaults, writerOwned: true,
                                        storage: (store.usesDatabase, store.storageNotice), coldTrim: { store.coldTrim }, activity: { (0,false,false) })
        await dashboard.refresh()
        XCTAssertNil(dashboard.facts.first { $0.id == "inbox-trim" }, "no trim, no row")

        // Half a day short of 30 days later: only the day-old cold report is past 30 days.
        try store.cleanUpHistory(now: received.addingTimeInterval(29.5 * 86_400), pinned: [])
        await dashboard.refresh()
        let day = Calendar(identifier: .gregorian).dateComponents([.year, .month, .day], from: received.addingTimeInterval(-1999))
        XCTAssertEqual(dashboard.facts.first { $0.id == "inbox-trim" }?.actual,
                       "已裁剪 1 条，最早保留到 \(day.year!)年\(day.month!)月\(day.day!)日")
        dashboard.stop()
    }

    func testPanelShowsRemovedProfileCountInTrimRecord() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("StatusPanel-\(UUID())")
        let suite = "StatusPanel-\(UUID())", defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite); try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let store = try InboxStore(url: root.appendingPathComponent("inbox-v1.json"), database: root.appendingPathComponent("inbox.sqlite"))
        store.isPinned = { _ in false }
        let now = Date(timeIntervalSince1970: 1_800_000_000), day: TimeInterval = 86_400
        for id in ["stale-1", "stale-2"] {
            var profile = store.newProfile(id: .init(source: "codex", accountScope: "fixture", stableAgentID: id), name: id, availableVoices: [])
            profile.joinedAt = now.addingTimeInterval(-35 * day)
            try store.save(profile)
        }
        var fresh = store.newProfile(id: .init(source: "codex", accountScope: "fixture", stableAgentID: "fresh"), name: "fresh", availableVoices: [])
        fresh.joinedAt = now
        try store.save(fresh)

        let dashboard = StatusDashboard(directory: root, isolated: true, defaults: defaults, writerOwned: true,
                                        storage: (store.usesDatabase, store.storageNotice), coldTrim: { store.coldTrim }, activity: { (0,false,false) })
        try store.cleanUpSessions(now: now)
        await dashboard.refresh()
        XCTAssertNotNil(store.coldTrim)
        let fact = try XCTUnwrap(dashboard.facts.first { $0.id == "inbox-trim" })
        XCTAssertTrue(fact.actual.contains("清理 2 个档案"), fact.actual)
        dashboard.stop()
    }
}
