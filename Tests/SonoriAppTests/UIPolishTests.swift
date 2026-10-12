import XCTest
import AppKit
import SonoriCore
@testable import SonoriApp

@MainActor final class UIPolishTests: XCTestCase {
    func testAvailableVoicesPrecedeCollapsedProvidersAndReconnectMovesRows() {
        let entries = LineupCatalog.makeEntries(systemVoices: [LineupVoice(provider: "system", voiceID: "stub", name: "系统示例", language: "zh-CN")])
        let disconnected = LineupCatalog.presentation(query: "", filter: .all, favorites: [], configured: [], entries: entries)
        XCTAssertTrue(disconnected.available.flatMap(\.1).allSatisfy(\.selectable))
        XCTAssertTrue(disconnected.available.flatMap(\.1).contains { $0.binding.provider == "system" })
        XCTAssertTrue(disconnected.available.flatMap(\.1).contains { $0.binding.provider == "edgeTTS" })
        XCTAssertTrue(disconnected.locked.flatMap(\.1).allSatisfy { !$0.selectable })
        let connected = LineupCatalog.presentation(query: "", filter: .all, favorites: [], configured: ["doubao"], entries: entries)
        XCTAssertTrue(connected.available.flatMap(\.1).contains { $0.binding.provider == "doubao" })
        XCTAssertFalse(connected.locked.contains { $0.0 == "doubao" })
        XCTAssertTrue(connected.available.contains { $0.0.contains("豆包") })
        XCTAssertFalse(connected.available.contains { $0.0.contains("system") || $0.0.contains("zh-CN") })
        XCTAssertEqual(disconnected.available.flatMap(\.1).count + disconnected.locked.flatMap(\.1).count, entries.count)
    }

    func testFilteringAppliesToLockedCountsAndFavorites() throws {
        let entries = LineupCatalog.makeEntries(systemVoices: [])
        let favorite = try XCTUnwrap(entries.first { $0.binding.provider == "grok" })
        let presentation = LineupCatalog.presentation(query: "", filter: .favorites, favorites: [favorite.id], configured: [], entries: entries)
        XCTAssertTrue(presentation.available.isEmpty)
        XCTAssertEqual(presentation.locked.flatMap(\.1).map(\.id), [favorite.id])
        XCTAssertTrue(LineupCatalog.presentation(query: "no-such-voice-xyz", filter: .all, favorites: [], configured: [], entries: entries).locked.isEmpty)
    }

    func testPinnedVoicePreservesSelectedLanguageOutsideFilter() throws {
        let entries = LineupCatalog.makeEntries(systemVoices: [])
        let original = try XCTUnwrap(entries.first { $0.binding.provider == "grok" })
        var profile = AgentProfile(id: AgentIdentity(source: "stub", accountScope: "test", stableAgentID: "a"), name: "示例", voice: VoiceProfile(voiceID: "stub", language: "ko-KR"))
        profile.catalogVoice = LineupVoice(provider: original.binding.provider, voiceID: original.binding.voiceID, name: original.binding.name, language: "ko-KR", model: original.binding.model)
        XCTAssertEqual(LineupCatalog.currentEntry(of: profile, entries: entries)?.binding.language, "ko-KR")
        XCTAssertNil(LineupCatalog.currentEntry(of: profile, entries: []))
    }

    func testSettingsPanelAndMenuBarPreferenceSurviveRecreation() {
        let name = "SonoriUIPolishTests-\(UUID())"
        let defaults = UserDefaults(suiteName: name)!
        defer { defaults.removePersistentDomain(forName: name) }
        let preferences = ShellPreferences(defaults: defaults)
        XCTAssertEqual(preferences.panel, .general)
        XCTAssertTrue(preferences.showMenuBar)
        preferences.panel = .voices
        preferences.showMenuBar = false
        let reopened = ShellPreferences(defaults: defaults)
        XCTAssertEqual(reopened.panel, .voices)
        XCTAssertFalse(reopened.showMenuBar)
        defaults.set("future-panel", forKey: "settingsPanel")
        XCTAssertEqual(ShellPreferences(defaults: defaults).panel, .general)
    }

    func testThereIsAlwaysAnEntryPoint() {
        XCTAssertEqual(ShellPreferences.activationPolicy(showMenuBar: false, hasWindows: false), .regular)
        XCTAssertEqual(ShellPreferences.activationPolicy(showMenuBar: false, hasWindows: true), .regular)
        XCTAssertEqual(ShellPreferences.activationPolicy(showMenuBar: true, hasWindows: false), .accessory)
        XCTAssertEqual(ShellPreferences.activationPolicy(showMenuBar: true, hasWindows: true), .regular)
    }

    func testReopenAlwaysRequestsLineupIncludingWhenSettingsVisible() async {
        let delegate = AppDelegate()
        var opens = 0
        let opened = expectation(description: "deferred reopen")
        opened.expectedFulfillmentCount = 2
        delegate.registerReopenAction { opens += 1; opened.fulfill() }
        XCTAssertFalse(delegate.applicationShouldHandleReopen(NSApplication.shared, hasVisibleWindows: false))
        XCTAssertFalse(delegate.applicationShouldHandleReopen(NSApplication.shared, hasVisibleWindows: true))
        XCTAssertEqual(opens, 0)
        await fulfillment(of: [opened], timeout: 2)
        XCTAssertEqual(opens, 2)
    }
}
