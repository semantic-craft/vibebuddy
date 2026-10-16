import XCTest
import AppKit
@testable import SonoriApp
@testable import SonoriCore

/// #136: the pending coalescing window is flushed when the system goes to sleep,
/// mirroring the quit path in `applicationWillTerminate`.
@MainActor
final class SleepFlushTests: XCTestCase {
    func testWillSleepNotificationFlushesPendingStoreChanges() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("SleepFlush-\(UUID())")
        defer { try? FileManager.default.removeItem(at: folder) }
        let url = folder.appendingPathComponent("inbox.json")
        let store = try InboxStore(url: url)
        let previous = AppDelegate.storeToFlush
        AppDelegate.storeToFlush = store
        defer { AppDelegate.storeToFlush = previous }

        store.persistDelay = 60
        let profile = AgentProfile(id: .init(source: "codex", accountScope: "fixture", stableAgentID: "sleep"), name: "Sleep", voice: VoiceProfile(voiceID: "v", language: "zh-CN"))
        try store.save(profile)
        XCTAssertEqual(try InboxStore(url: url).snapshot.agents.count, 0, "write is deferred before sleep")

        let center = NotificationCenter()
        AppDelegate.installSleepFlush(center: center)
        center.post(name: NSWorkspace.willSleepNotification, object: nil)
        // Block-based observers have no ordering guarantee; spin the runloop until
        // the flush lands (the handler runs on the main queue).
        let deadline = Date().addingTimeInterval(10)
        var flushed = false
        while !flushed && Date() < deadline {
            RunLoop.main.run(until: Date().addingTimeInterval(0.05))
            flushed = (try? InboxStore(url: url).snapshot.agents.count) == 1
        }
        XCTAssertTrue(flushed, "sleep notification flushed the pending window")
    }
}
