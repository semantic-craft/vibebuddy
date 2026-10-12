import XCTest
@testable import SonoriCore

@MainActor final class SessionLifecycleTests: XCTestCase {
    func testSevenThirtyDayBoundariesExemptionsAndHistorySurviveReload() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("Lifecycle-\(UUID())")
        defer { try? FileManager.default.removeItem(at: folder) }
        let url = folder.appendingPathComponent("inbox.json")
        let store = try InboxStore(url: url)
        let start = Date(timeIntervalSince1970: 1_800_000_000), day: TimeInterval = 86_400
        func add(_ name: String, source: String = "codex", report: Bool = true) throws -> AgentProfile {
            var profile = store.newProfile(id: .init(source: source, accountScope: "fixture", stableAgentID: name), name: name, availableVoices: [])
            profile.joinedAt = start
            try store.save(profile)
            if report { try store.receive(Report(nativeID: "fixture", agent: profile.id, text: "fixture", occurredAt: start, receivedAt: start), historical: true) }
            return profile
        }
        let ordinary = try add("ordinary"), empty = try add("empty", source: "cursor", report: false)
        let pinned = try add("pinned", source: "antigravity"), override = try add("override")
        let renamed = try add("renamed"), grok = try add("bot", source: "grok-bot-cache"), yobiru = try add("sender", source: "yobiru")
        try store.setOverrides(true, for: override.id)
        try store.setOverrides(false, for: override.id) // Ever customized remains protected.
        try store.editAgent(renamed.id, name: "My session", avatar: "", department: "未分组")
        try store.cleanUpSessions(now: start.addingTimeInterval(7 * day - 1), pinned: [pinned.id])
        XCTAssertFalse(store.snapshot.agents.contains { $0.sessionEnded == true })
        try store.cleanUpSessions(now: start.addingTimeInterval(7 * day), pinned: [pinned.id])
        XCTAssertEqual(Set(store.snapshot.agents.filter { $0.sessionEnded == true }.map(\.id)), [ordinary.id, empty.id])
        try store.cleanUpSessions(now: start.addingTimeInterval(30 * day - 1), pinned: [pinned.id])
        XCTAssertEqual(store.snapshot.agents.count, 7)
        try store.cleanUpSessions(now: start.addingTimeInterval(30 * day), pinned: [pinned.id])
        XCTAssertEqual(Set(store.snapshot.agents.map(\.id)), [pinned.id, override.id, renamed.id, grok.id, yobiru.id])
        let restored = try InboxStore(url: url)
        XCTAssertEqual(restored.snapshot.reports.count, 6)
        XCTAssertEqual(restored.historicalName(for: ordinary.id), "ordinary")
        XCTAssertEqual(restored.snapshot.reports.first?.agent.source, "codex")
        try restored.enqueue(try XCTUnwrap(restored.snapshot.reports.first?.id))
        XCTAssertEqual(restored.snapshot.queue.first?.name, "ordinary")
        XCTAssertFalse(restored.snapshot.agents.contains { $0.id == ordinary.id })
    }

    func testNewReportReactivatesAndRestartsClockWithoutDuplicateExtendingLifetime() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("Lifecycle-\(UUID())")
        defer { try? FileManager.default.removeItem(at: folder) }
        let store = try InboxStore(url: folder.appendingPathComponent("inbox.json"))
        let start = Date(timeIntervalSince1970: 1_800_000_000), day: TimeInterval = 86_400
        let profile = store.newProfile(id: .init(source: "cursor", accountScope: "fixture", stableAgentID: "clock"), name: "Clock", availableVoices: [])
        try store.save(profile)
        try store.cleanUpSessions(now: start) // No-report legacy follower gets a persisted anchor.
        try store.cleanUpSessions(now: start.addingTimeInterval(7 * day))
        XCTAssertEqual(store.snapshot.agents.first?.sessionEnded, true)
        let report = Report(nativeID: "new", agent: profile.id, text: "new", occurredAt: start, receivedAt: start.addingTimeInterval(8 * day))
        try store.receive(report, historical: true)
        XCTAssertEqual(store.snapshot.agents.first?.sessionEnded, false)
        XCTAssertFalse(try store.receive(report, historical: true))
        try store.cleanUpSessions(now: start.addingTimeInterval(15 * day - 1))
        XCTAssertEqual(store.snapshot.agents.first?.sessionEnded, false)
        try store.cleanUpSessions(now: start.addingTimeInterval(15 * day))
        XCTAssertEqual(store.snapshot.agents.first?.sessionEnded, true)
        let legacy = try JSONDecoder().decode(SourcePreferences.self, from: Data(#"{"automaticDiscovery":false,"disabledSources":[]}"#.utf8))
        XCTAssertTrue([SourceKind.codex, .cursor, .antigravity].allSatisfy(legacy.automaticallyReceives))
        XCTAssertFalse(legacy.automaticallyReceives(.grok))
    }
}
