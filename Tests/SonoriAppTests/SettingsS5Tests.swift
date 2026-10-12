import XCTest
import SonoriCore
@testable import SonoriApp

@MainActor final class SettingsS5Tests: XCTestCase {
    func testOldSummaryPanelOpensCombinedServices() {
        let name = "Sonori-S5-\(UUID())"
        let defaults = UserDefaults(suiteName: name)!
        defer { defaults.removePersistentDomain(forName: name) }
        defaults.set("summary", forKey: "settingsPanel")
        let preferences = ShellPreferences(defaults: defaults, currentActivationPolicy: { .accessory }, setActivationPolicy: { _ in }, hasVisibleWindows: { false })
        XCTAssertEqual(preferences.panel, .voices)
    }

    func testYobiruSwitchPreservesConnectionsAndResumesSilently() async throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("Sonori-S5-\(UUID())")
        defer { try? FileManager.default.removeItem(at: folder) }
        let url = folder.appendingPathComponent("inbox.json")
        let store = try InboxStore(url: url)
        let identity = AgentIdentity(source: "yobiru", accountScope: "fixture-host", stableAgentID: "fixture-sender")
        let connection = SourceConnection(path: folder.appendingPathComponent("receipt.json").path, scope: identity.accountScope, sessionID: identity.stableAgentID, source: identity.source)
        try store.save(AgentProfile(id: identity, name: "Fixture", voice: store.defaultVoice))
        try store.update { $0.connections = [connection] }
        let model = AppModel(store: store, startMonitoring: false, voiceServices: VoiceServices(credentials: MemoryVoiceCredentials()),
            sourceRoots: SourceRoots(home: folder, localScope: "fixture"), sourceRead: { _, now in
                CodexBatch(identity: identity, reports: [Report(nativeID: "fixture-\(Int(now.timeIntervalSince1970))", agent: identity, text: "Synthetic receipt", occurredAt: now)])
            }, sourceFingerprint: { _ in UUID().uuidString })
        let now = Date()
        await model.poll(now: now)
        XCTAssertEqual(store.snapshot.reports.count, 1)
        model.setPlatformEnabled("yobiru", false)
        await model.poll(now: now.addingTimeInterval(3))
        XCTAssertEqual(store.snapshot.reports.count, 1)
        XCTAssertEqual(model.connectionState(connection), .disabled)
        XCTAssertEqual(store.snapshot.connections.count, 1)
        let persisted = try JSONDecoder().decode(InboxSnapshot.self, from: Data(contentsOf: url))
        XCTAssertEqual(persisted.sourcePreferences?.yobiruEnabled, false)
        model.setPlatformEnabled("yobiru", true)
        await model.poll(now: now.addingTimeInterval(6))
        XCTAssertEqual(store.snapshot.reports.count, 2)
        XCTAssertTrue(store.snapshot.queue.isEmpty)
        let old = try JSONDecoder().decode(SourcePreferences.self, from: Data(#"{"automaticDiscovery":false,"disabledSources":[]}"#.utf8))
        XCTAssertNil(old.yobiruEnabled)
    }
}
