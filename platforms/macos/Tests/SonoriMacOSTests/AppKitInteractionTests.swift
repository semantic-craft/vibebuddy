import AppKit
import XCTest
@testable import SonoriMacOS

@MainActor
final class AppKitInteractionTests: XCTestCase {
    private func find(_ id: String, in view: NSView) -> NSView? {
        if view.accessibilityIdentifier() == id { return view }
        for child in view.subviews {
            if let match = find(id, in: child) { return match }
        }
        return nil
    }

    private func waitUntil(_ ready: () -> Bool) async throws {
        let timeout = ContinuousClock.now + .seconds(5)
        while !ready(), ContinuousClock.now < timeout {
            try await Task.sleep(for: .milliseconds(10))
        }
        XCTAssertTrue(ready())
    }

    func testSearchShortcutFocusesLineupEditorAndExposesEditingCommands() async throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }
        let delegate = AppDelegate(bridge: bridge, activationPolicySink: RecordingActivationPolicySink(),
                                   installStatusItem: false, showWindowsOnScreen: false)
        let menu = delegate.installMainMenu()
        XCTAssertTrue(delegate.invokeShortcutMenuItem(for: .lineupToggle))
        XCTAssertTrue(delegate.invokeShortcutMenuItem(for: .search))
        let window = try XCTUnwrap(delegate.shellWindows[.lineup])
        let root = try XCTUnwrap(window.contentView)
        let search = try XCTUnwrap(find("sonori.lineup.search", in: root) as? NSTextField)
        try await waitUntil { search.currentEditor() != nil && !bridge.snapshot.lineupWall.isSearchFocused }
        let items = menu.items.compactMap(\.submenu).flatMap(\.items)
        XCTAssertTrue(items.contains { $0.keyEquivalent == "v" && $0.action == #selector(NSText.paste(_:)) })
        XCTAssertTrue(items.contains { $0.keyEquivalent == "a" && $0.action == #selector(NSText.selectAll(_:)) })
    }

    func testSettingsNavigationAndToggleReachRustAndFollowExternalEdits() async throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test","--open-settings"]}"#)
        defer { bridge.shutdown() }
        let delegate = AppDelegate(bridge: bridge, activationPolicySink: RecordingActivationPolicySink(),
                                   installStatusItem: false, showWindowsOnScreen: false)
        let root = try XCTUnwrap(delegate.shellWindows[.settings]?.contentView)
        let tab = try XCTUnwrap(find("sonori.settings.tab.announce", in: root) as? NSButton)
        tab.performClick(nil)
        XCTAssertEqual(bridge.snapshot.settings.activeTab, .announce)
        let id = "sonori.settings.announce.turnFinish"
        try await waitUntil { find(id, in: root) is NSButton }
        let toggle = try XCTUnwrap(find(id, in: root) as? NSButton)
        let initial = bridge.snapshot.settings.announce.announcesTurnFinish
        toggle.performClick(nil)
        XCTAssertEqual(bridge.snapshot.settings.announce.announcesTurnFinish, !initial)
        bridge.send(.setAnnouncesTurnFinish(initial))
        try await waitUntil { (find(id, in: root) as? NSButton)?.state == (initial ? .on : .off) }
        root.layoutSubtreeIfNeeded()
        XCTAssertEqual(root.bounds.width, 820)
    }

    func testSwitchingLongSettingsPagesShowsTheNewHeading() async throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test","--open-settings"]}"#)
        defer { bridge.shutdown() }
        let delegate = AppDelegate(bridge: bridge, activationPolicySink: RecordingActivationPolicySink(),
                                   installStatusItem: false, showWindowsOnScreen: false)
        let root = try XCTUnwrap(delegate.shellWindows[.settings]?.contentView)
        bridge.send(.selectSettingsTab(.voices))
        try await waitUntil { self.find("sonori.settings.voices.key.openai", in: root) != nil }
        root.layoutSubtreeIfNeeded()
        let control = try XCTUnwrap(find("sonori.settings.voices.key.openai", in: root))
        let scroll = try XCTUnwrap(control.enclosingScrollView)
        scroll.contentView.scroll(to: NSPoint(x: 0, y: 60))
        bridge.send(.selectSettingsTab(.personas))
        try await waitUntil { self.find("sonori.settings.persona.stylePrompt", in: root) != nil }
        root.layoutSubtreeIfNeeded()
        XCTAssertEqual(scroll.documentVisibleRect.minY, 0, accuracy: 1)
    }

    func testPendingEditAndSliderStayBoundToOriginalSpeakerWhenDrawerChanges() async throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test","--lineup-preview"]}"#)
        defer { bridge.shutdown() }
        let first = SpeakerIdentity(source: "codex", sessionId: "session-alpha")
        let second = SpeakerIdentity(source: "codex", sessionId: "session-beta")
        bridge.send(.selectLineupSpeaker(first))
        bridge.send(.toggleDrawerComboField(.persona))
        let delegate = AppDelegate(bridge: bridge, activationPolicySink: RecordingActivationPolicySink(),
                                   installStatusItem: false, showWindowsOnScreen: false)
        let root = try XCTUnwrap(delegate.shellWindows[.lineup]?.contentView)
        let field = try XCTUnwrap(find("sonori.drawer.persona.customCue", in: root) as? NSTextField)
        field.stringValue = "先说结论"
        NotificationCenter.default.post(name: NSControl.textDidChangeNotification, object: field)
        let slider = try XCTUnwrap(find("volume", in: root) as? NSSlider)
        slider.doubleValue = 63
        XCTAssertTrue(slider.sendAction(slider.action, to: slider.target))
        XCTAssertEqual(bridge.snapshot.voiceDrawer.volumeMilli, 630)
        bridge.send(.selectLineupSpeaker(second))
        try await waitUntil { field.window == nil }
        XCTAssertNotEqual(bridge.snapshot.voiceDrawer.deliveryCue, "先说结论")
        bridge.send(.selectLineupSpeaker(first))
        XCTAssertEqual(bridge.snapshot.voiceDrawer.deliveryCue, "先说结论")
    }

    func testClosingLineupFlushesSearchWithoutRemountingWindow() throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test","--lineup-preview"]}"#)
        defer { bridge.shutdown() }
        let delegate = AppDelegate(bridge: bridge, activationPolicySink: RecordingActivationPolicySink(),
                                   installStatusItem: false, showWindowsOnScreen: false)
        let window = try XCTUnwrap(delegate.shellWindows[.lineup])
        let root = try XCTUnwrap(window.contentView)
        let field = try XCTUnwrap(find("sonori.lineup.search", in: root) as? NSTextField)
        root.layoutSubtreeIfNeeded()
        XCTAssertEqual(root.bounds.size, NSSize(width: 1180, height: 740))
        field.stringValue = "Marin"
        NotificationCenter.default.post(name: NSControl.textDidChangeNotification, object: field)
        XCTAssertFalse(delegate.windowShouldClose(window))
        XCTAssertFalse(delegate.mountedShellWindows.contains(.lineup))
        XCTAssertFalse(window.contentView is LineupWallView)
        XCTAssertEqual(bridge.snapshot.lineupWall.searchQuery, "Marin")
    }
}
