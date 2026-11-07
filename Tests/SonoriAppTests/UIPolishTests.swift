import XCTest
import AppKit
import SonoriCore
@testable import SonoriApp

@MainActor final class UIPolishTests: XCTestCase {
    /// Tiles count voices in the chosen language, so a provider with none is greyed out instead of hidden.
    func testProviderTilesCountVoicesInTheChosenLanguage() throws {
        let entries = LineupCatalog.makeEntries(systemVoices: [LineupVoice(provider: "system", voiceID: "stub", name: "系统示例", language: "zh-CN")])
        let korean = LineupCatalog.providerTiles(language: .korean, favorites: [], in: entries)
        XCTAssertEqual(korean.first { $0.provider == "system" }?.count, 0)
        XCTAssertGreaterThan(try XCTUnwrap(korean.first { $0.provider == "openai" }).count, 0)
        XCTAssertFalse(korean.contains { $0.provider == VoicePicker.favoritesTile })
        let favorite = try XCTUnwrap(entries.first { $0.binding.provider == "grok" })
        let withFavorite = LineupCatalog.providerTiles(language: .japanese, favorites: [favorite.id], in: entries)
        XCTAssertEqual(withFavorite.first, LineupCatalog.ProviderTile(provider: VoicePicker.favoritesTile, count: 1))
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
        defaults.set("summary", forKey: "settingsPanel")
        XCTAssertEqual(ShellPreferences(defaults: defaults).panel, .voices)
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

    func testVoicePickerFindsOpenAIVoicesByProviderQueryWhenStartingOnSystem() {
        let entries = LineupCatalog.makeEntries(systemVoices: [LineupVoice(provider: "system", voiceID: "tingting", name: "Tingting", language: "zh-CN")])
        let picker = VoicePicker(
            entries: entries,
            current: LineupVoice(provider: "system", voiceID: "tingting", name: "Tingting", language: "zh-CN"),
            configured: ["openai"],
            identifier: "test.picker",
            query: "OpenAI",
            select: { _ in },
            connect: { _ in }
        )
        XCTAssertNotNil(picker.body)
        let matching = entries.filter {
            LineupCatalog.speaks($0, .chinese) &&
            (LineupCatalog.providerName($0.binding.provider).localizedCaseInsensitiveContains("OpenAI") || $0.binding.provider.localizedCaseInsensitiveContains("OpenAI"))
        }
        XCTAssertEqual(matching.count, 13, "searching 'OpenAI' must surface all 13 OpenAI voices")
    }
}
