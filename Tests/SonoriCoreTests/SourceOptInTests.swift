import XCTest
@testable import SonoriCore

/// Rule (2026-10-13): new platforms are off by default; upgrades never turn one on.
final class SourceOptInTests: XCTestCase {
    func testNewPlatformsDefaultOffLegacyOn() {
        let prefs = SourcePreferences()
        XCTAssertFalse(prefs.isEnabled(.grokBuild))
        for kind in [SourceKind.codex, .cursor, .antigravity, .grok] { XCTAssertTrue(prefs.isEnabled(kind), "\(kind)") }
        // Only platforms that shipped before the rule skip opt-in; never add to this list.
        XCTAssertEqual(Set(Platform.all.filter { !$0.requiresOptIn }.map(\.id)), ["codex", "antigravity", "grok-bot-cache", "cursor", "opencode"])
    }
    /// Before 2026-10-20 a Yobiru connection in an old inbox kept polling into read failures
    /// and its speaker stayed in the lineup as 「其他平台」.
    @MainActor func testRetiredYobiruTraceIsDroppedOnLoad() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("Retired-\(UUID())")
        defer { try? FileManager.default.removeItem(at: folder) }
        let url = folder.appendingPathComponent("inbox.json")
        let yobiru = AgentIdentity(source: "yobiru", accountScope: "host", stableAgentID: "sender")
        let codex = AgentIdentity(source: "codex", accountScope: "local", stableAgentID: "a")
        do {
            let old = try InboxStore(url: url)
            for id in [yobiru, codex] { try old.save(AgentProfile(id: id, name: id.source, voice: old.defaultVoice)) }
            try old.update { state in
                state.reports = [Report(nativeID: "n", agent: yobiru, text: "t", occurredAt: .now, sourceStatus: "s")]
                state.connections = [SourceConnection(path: "/x/.tailmsg/inbox/r.json", scope: "host", sessionID: "sender", source: "yobiru"),
                                     SourceConnection(path: "/x/.codex/sessions/a.jsonl", scope: "local", sessionID: "a")]
                var prefs = SourcePreferences(); prefs.defaults = ["yobiru": PlatformDefaults()]; state.sourcePreferences = prefs
            }
        }
        let store = try InboxStore(url: url)
        XCTAssertEqual(store.snapshot.agents.map(\.id.source), ["codex"])
        XCTAssertEqual(store.snapshot.connections.map(\.kind), ["codex"])
        XCTAssertTrue(store.snapshot.reports.isEmpty)
        XCTAssertNil(store.snapshot.sourcePreferences?.defaults?["yobiru"])
        XCTAssertEqual(try InboxStore(url: url).snapshot.connections.count, 1, "the cleanup is persisted")
    }
    func testUpgradeFromOldInboxKeepsLegacyAndLeavesGrokBuildOff() throws {
        // Shape of the real pre-rule inbox: no `enabledSources`, 94 auto-attached grok-build connections.
        let json = #"{"version":2,"agents":[],"reports":[],"queue":[],"automatic":true,"paused":false,"quietHoursEnabled":false,"quietStart":22,"quietEnd":8,"connections":[{"path":"/x/.grok/sessions/w/s/chat_history.jsonl","scope":"local:u:grok-build:w","sessionID":"s","source":"grok-build"},{"path":"/x/.codex/sessions/a.jsonl","scope":"local:u:codex-rollout","sessionID":"a"}],"sourcePreferences":{"automaticDiscovery":false,"disabledSources":[],"grokScope":"selected-cache:x"}}"#
        let snapshot = try JSONDecoder().decode(InboxSnapshot.self, from: Data(json.utf8))
        let prefs = try XCTUnwrap(snapshot.sourcePreferences)
        XCTAssertNil(prefs.enabledSources)
        XCTAssertFalse(prefs.isEnabled(.grokBuild), "existing grok-build connections must not opt the platform in")
        XCTAssertTrue([SourceKind.codex, .cursor, .antigravity, .grok].allSatisfy(prefs.isEnabled))
        XCTAssertEqual(snapshot.connections.count, 2, "connections are kept, not deleted")
        // A user who paused a legacy platform stays paused.
        var paused = prefs; paused.disabledSources = [.cursor]
        XCTAssertFalse(paused.isEnabled(.cursor))
    }
    func testEnableDisableRoundTrip() throws {
        var prefs = SourcePreferences()
        prefs.setEnabled(.grokBuild, true); XCTAssertTrue(prefs.isEnabled(.grokBuild))
        let decoded = try JSONDecoder().decode(SourcePreferences.self, from: JSONEncoder().encode(prefs))
        XCTAssertTrue(decoded.isEnabled(.grokBuild))
        prefs.setEnabled(.grokBuild, false); XCTAssertFalse(prefs.isEnabled(.grokBuild))
        prefs.setEnabled(.codex, false); XCTAssertFalse(prefs.isEnabled(.codex))
        prefs.setEnabled(.codex, true); XCTAssertTrue(prefs.isEnabled(.codex))
    }
    func testDisabledPlatformIsNotScannedUntilEnabled() throws {
        let home = FileManager.default.temporaryDirectory.appendingPathComponent("OptIn-\(UUID())")
        defer { try? FileManager.default.removeItem(at: home) }
        let roots = SourceRoots(home: home, localScope: "fixture")
        let dir = roots.directory(.grokBuild).appendingPathComponent("ws/01a13461-53fc-7b31-97f9-d1a2d494762d")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        try Data(#"{"type":"assistant","content":"done"}"#.utf8 + [10]).write(to: dir.appendingPathComponent("chat_history.jsonl"))
        var prefs = SourcePreferences(); prefs.automaticDiscovery = true
        XCTAssertTrue(SourceDiscovery.scan(roots: roots, preferences: prefs).candidates.isEmpty)
        prefs.setEnabled(.grokBuild, true)
        XCTAssertEqual(SourceDiscovery.scan(roots: roots, preferences: prefs).candidates.map(\.identity.source), ["grok-build"])
    }
    @MainActor func testDisabledPlatformNeverQueuesSpeech() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("OptInStore-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let id = AgentIdentity(source: "grok-build", accountScope: "fixture:ws", stableAgentID: "s")
        try store.save(AgentProfile(id: id, name: "GB", voice: store.defaultVoice))
        try store.receive(Report(nativeID: "a", agent: id, text: "off", occurredAt: .now), historical: false)
        XCTAssertTrue(store.snapshot.queue.isEmpty)
        var prefs = SourcePreferences(); prefs.setEnabled(.grokBuild, true)
        try store.update { $0.sourcePreferences = prefs }
        try store.receive(Report(nativeID: "b", agent: id, text: "on", occurredAt: .now), historical: false)
        XCTAssertEqual(store.snapshot.queue.map(\.text), ["on"])
    }
}
