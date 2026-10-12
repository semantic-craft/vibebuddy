import XCTest
import SonoriCore
@testable import SonoriApp

@MainActor final class LineupS6Tests: XCTestCase {
    private func profile(_ source: String, _ scope: String, _ id: String) -> AgentProfile {
        AgentProfile(id: .init(source: source, accountScope: scope, stableAgentID: id), name: "Fixture", voice: .init(voiceID: "fixture", language: "zh-CN"))
    }
    func testFoldingKeepsAccountsAndUnknownProjectsSeparate() {
        let first = profile("cursor", "account-a:cursor:sonori", "fixture-1")
        let second = profile("cursor", "account-a:cursor:sonori", "fixture-2")
        let otherAccount = profile("cursor", "account-b:cursor:sonori", "fixture-3")
        let unknown = profile("codex", "account-a", "fixture-4")
        let another = profile("codex", "account-a", "fixture-5")
        let groups = LineupSessionGroup.groups([first, second, otherAccount, unknown, another])
        XCTAssertEqual(groups.count, 4)
        XCTAssertEqual(groups[0].title, "sonori")
        XCTAssertEqual(groups[0].members.map(\.id), [first.id, second.id])
        XCTAssertNil(groups[2].title)
        XCTAssertEqual(Set(groups.flatMap(\.members).map(\.id)).count, 5)
    }
    func testExplicitGroupsDoNotImportRosterOrChangeVoice() throws {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("s6-\(UUID())/inbox.json")
        defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let store = try InboxStore(url: url)
        var speaker = profile("grok-bot-cache", "fixture-account", "fixture-bot")
        speaker.department = "来源名册分组"
        try store.save(speaker)
        XCTAssertTrue(store.lineupGroups.isEmpty)
        try store.createDepartment("我的项目")
        try store.moveAgent(speaker.id, to: "我的项目")
        XCTAssertEqual(store.lineupGroups, ["我的项目"])
        XCTAssertEqual(store.snapshot.agents.first?.voice, speaker.voice)
        XCTAssertEqual(store.snapshot.agents.first?.overridesDefaults, speaker.overridesDefaults)
        let reopened = try InboxStore(url: url)
        XCTAssertEqual(reopened.lineupGroups, ["我的项目"])
    }
    func testPinsPersistByFullIdentityInInjectedDefaults() {
        let suite = "SonoriS6Tests-\(UUID())"
        let defaults = UserDefaults(suiteName: suite)!
        defer { defaults.removePersistentDomain(forName: suite) }
        let first = profile("codex", "fixture-a", "fixture-session").id
        let other = profile("codex", "fixture-b", "fixture-session").id
        let preferences = ShellPreferences(defaults: defaults)
        preferences.setPinned(true, for: first)
        XCTAssertTrue(ShellPreferences(defaults: defaults).isPinned(first))
        XCTAssertFalse(preferences.isPinned(other))
        preferences.setPinned(false, for: first)
        XCTAssertFalse(ShellPreferences(defaults: defaults).isPinned(first))
    }
}
