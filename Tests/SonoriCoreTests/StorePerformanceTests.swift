import XCTest
@testable import SonoriCore

@MainActor
final class StorePerformanceTests: XCTestCase {
    func testImportedBacklogIsDatedBySourceTimeAndPrunedOnce() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("Backlog-\(UUID())")
        defer { try? FileManager.default.removeItem(at: folder) }
        let url = folder.appendingPathComponent("inbox.json")
        let now = Date(timeIntervalSince1970: 1_800_000_000), day: TimeInterval = 86_400
        let store = try InboxStore(url: url)
        let old = store.newProfile(id: .init(source: "codex", accountScope: "fixture", stableAgentID: "old"), name: "Old", availableVoices: [])
        try store.save(old)
        try store.receive(Report(nativeID: "a", agent: old.id, text: "done", occurredAt: now.addingTimeInterval(-40 * day), receivedAt: now), historical: true)
        // Simulate a store written before the fold.
        var raw = try JSONSerialization.jsonObject(with: Data(contentsOf: url)) as! [String: Any]
        raw.removeValue(forKey: "importedHistoryDated")
        try JSONSerialization.data(withJSONObject: raw).write(to: url)
        let migrated = try InboxStore(url: url)
        XCTAssertEqual(migrated.snapshot.reports.first?.receivedAt, now.addingTimeInterval(-40 * day))
        try migrated.cleanUpSessions(now: now)
        XCTAssertTrue(migrated.snapshot.agents.isEmpty)
        XCTAssertEqual(migrated.snapshot.reports.count, 1, "history is kept")
    }

    func testDebouncedPersistCoalescesAndFlushes() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("Debounce-\(UUID())")
        defer { try? FileManager.default.removeItem(at: folder) }
        let url = folder.appendingPathComponent("inbox.json")
        let store = try InboxStore(url: url)
        store.persistDelay = 60
        let profile = store.newProfile(id: .init(source: "codex", accountScope: "fixture", stableAgentID: "s"), name: "S", availableVoices: [])
        try store.save(profile)
        XCTAssertEqual(store.snapshot.agents.count, 1)
        XCTAssertEqual(try InboxStore(url: url).snapshot.agents.count, 0, "write is deferred")
        store.flush()
        XCTAssertEqual(try InboxStore(url: url).snapshot.agents.count, 1)
    }
}
