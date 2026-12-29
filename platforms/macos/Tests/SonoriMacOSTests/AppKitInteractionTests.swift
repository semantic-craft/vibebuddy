import AppKit
import XCTest
@testable import SonoriMacOS

@MainActor
final class AppKitInteractionTests: XCTestCase {
    private func waitUntil(_ ready: () -> Bool) async throws {
        for _ in 0..<256 {
            if ready() { return }
            await withCheckedContinuation { continuation in
                DispatchQueue.main.async { continuation.resume() }
            }
        }
        XCTAssertTrue(ready())
    }

    func testReorderingRetainsFocusAndSingleWidthConstraint() throws {
        let first = NSSwitch()
        let second = NSSwitch()
        let stack = column([first, second])
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 200, height: 100),
                              styleMask: [.titled], backing: .buffered, defer: false)
        window.contentView = stack
        XCTAssertTrue(window.makeFirstResponder(second))
        stack.setContent([second, first])
        XCTAssertEqual(stack.arrangedSubviews, [second, first])
        XCTAssertTrue(window.firstResponder === second)
        XCTAssertEqual(stack.constraints.filter {
            $0.firstItem === second && $0.firstAttribute == .width && $0.secondItem === stack
        }.count, 1)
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
        let search = try XCTUnwrap(findView("sonori.lineup.search", in: root) as? NSTextField)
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
        let tab = try XCTUnwrap(findView("sonori.settings.tab.announce", in: root) as? NSButton)
        tab.performClick(nil)
        XCTAssertEqual(bridge.snapshot.settings.activeTab, .announce)
        let id = "sonori.settings.announce.turnFinish"
        try await waitUntil { findView(id, in: root) is NSButton }
        let toggle = try XCTUnwrap(findView(id, in: root) as? NSButton)
        let initial = bridge.snapshot.settings.announce.announcesTurnFinish
        toggle.performClick(nil)
        XCTAssertEqual(bridge.snapshot.settings.announce.announcesTurnFinish, !initial)
        bridge.send(.setAnnouncesTurnFinish(initial))
        try await waitUntil { (findView(id, in: root) as? NSButton)?.state == (initial ? .on : .off) }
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
        try await waitUntil { findView("sonori.settings.voices.key.openai", in: root) != nil }
        root.layoutSubtreeIfNeeded()
        let control = try XCTUnwrap(findView("sonori.settings.voices.key.openai", in: root))
        let scroll = try XCTUnwrap(control.enclosingScrollView)
        scroll.contentView.scroll(to: NSPoint(x: 0, y: 60))
        bridge.send(.selectSettingsTab(.personas))
        try await waitUntil { findView("sonori.settings.persona.stylePrompt", in: root) != nil }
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
        let field = try XCTUnwrap(findView("sonori.drawer.persona.customCue", in: root) as? NSTextField)
        field.stringValue = "先说结论"
        NotificationCenter.default.post(name: NSControl.textDidChangeNotification, object: field)
        let slider = try XCTUnwrap(findView("volume", in: root) as? NSSlider)
        slider.doubleValue = 63
        XCTAssertTrue(slider.sendAction(slider.action, to: slider.target))
        XCTAssertEqual(bridge.snapshot.voiceDrawer.volumeMilli, 630)
        bridge.send(.selectLineupSpeaker(second))
        try await waitUntil { field.window == nil }
        XCTAssertNotEqual(bridge.snapshot.voiceDrawer.deliveryCue, "先说结论")
        bridge.send(.selectLineupSpeaker(first))
        XCTAssertEqual(bridge.snapshot.voiceDrawer.deliveryCue, "先说结论")
    }

    private let cueSpeaker = SpeakerIdentity(source: "codex", sessionId: "session-alpha")

    private func makePersonaBridge() throws -> SonoriBridge {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test","--lineup-preview"]}"#)
        try bridge.dispatch(.selectLineupSpeaker(cueSpeaker))
        try bridge.dispatch(.setSpeakerPersona(speaker: cueSpeaker, personaId: "butler"))
        try bridge.dispatch(.toggleDrawerComboField(.persona))
        return bridge
    }

    func testFollowPersonaDiscardsPendingCueEvenWhenBothCuesAreEmpty() async throws {
        let bridge = try makePersonaBridge()
        defer { bridge.shutdown() }
        let delegate = AppDelegate(bridge: bridge, activationPolicySink: RecordingActivationPolicySink(),
                                   installStatusItem: false, showWindowsOnScreen: false)
        let root = try XCTUnwrap(delegate.shellWindows[.lineup]?.contentView)
        let field = try XCTUnwrap(findView("sonori.drawer.persona.customCue", in: root) as? DebouncedTextField)
        let reset = try XCTUnwrap(findView("followPersona", in: root) as? NSButton)
        func overridden() -> Bool? {
            bridge.snapshot.voiceDrawer.comboRows.first { $0.field == .persona }?.isOverridden
        }
        XCTAssertEqual(overridden(), true)
        XCTAssertEqual(bridge.snapshot.voiceDrawer.deliveryCue, "")
        field.stringValue = "先说结论"
        NotificationCenter.default.post(name: NSControl.textDidChangeNotification, object: field)
        XCTAssertTrue(field.model.hasPendingEdit)
        let pending = try XCTUnwrap(field.model.debounceTask)
        reset.performClick(nil)
        XCTAssertFalse(field.model.hasPendingEdit)
        await pending.value
        XCTAssertEqual(overridden(), false)
        XCTAssertEqual(bridge.snapshot.voiceDrawer.deliveryCue, "")
        XCTAssertEqual(field.stringValue, "")
    }

    func testExternalPersonaChangeCancelsDraftButVolumeUpdatePreservesIt() async throws {
        let bridge = try makePersonaBridge()
        defer { bridge.shutdown() }
        let tab = VoiceDrawerVoiceTab(bridge: bridge)
        tab.render(bridge.voiceDrawerStore.value.viewModel)
        let field = try XCTUnwrap(findView("sonori.drawer.persona.customCue", in: tab) as? DebouncedTextField)
        field.stringValue = "先说结论"
        NotificationCenter.default.post(name: NSControl.textDidChangeNotification, object: field)
        let pending = try XCTUnwrap(field.model.debounceTask)
        try bridge.dispatch(.setSpeakerVolume(speaker: cueSpeaker, volumeMilli: 630))
        tab.render(bridge.voiceDrawerStore.value.viewModel)
        XCTAssertEqual(field.stringValue, "先说结论")
        XCTAssertTrue(field.model.hasPendingEdit)
        try bridge.dispatch(.setSpeakerPersona(speaker: cueSpeaker, personaId: "reviewer"))
        tab.render(bridge.voiceDrawerStore.value.viewModel)
        XCTAssertEqual(field.stringValue, "")
        XCTAssertFalse(field.model.hasPendingEdit)
        await pending.value
        XCTAssertEqual(bridge.snapshot.voiceDrawer.deliveryCue, "")
    }

    func testExternalResetImmediatelyBeforeClosingDoesNotFlushDiscardedCue() throws {
        let bridge = try makePersonaBridge()
        defer { bridge.shutdown() }
        let delegate = AppDelegate(bridge: bridge, activationPolicySink: RecordingActivationPolicySink(),
                                   installStatusItem: false, showWindowsOnScreen: false)
        let window = try XCTUnwrap(delegate.shellWindows[.lineup])
        let root = try XCTUnwrap(window.contentView)
        let field = try XCTUnwrap(findView("sonori.drawer.persona.customCue", in: root) as? DebouncedTextField)
        field.stringValue = "先说结论"
        NotificationCenter.default.post(name: NSControl.textDidChangeNotification, object: field)
        XCTAssertTrue(field.model.hasPendingEdit)
        try bridge.dispatch(.setSpeakerPersona(speaker: cueSpeaker, personaId: nil))
        XCTAssertFalse(delegate.windowShouldClose(window))
        XCTAssertEqual(bridge.snapshot.voiceDrawer.deliveryCue, "")
        XCTAssertEqual(bridge.snapshot.voiceDrawer.comboRows.first { $0.field == .persona }?.isOverridden, false)
    }

    func testReportRefreshKeepsFocusedLifecycleFilter() async throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }
        try bridge.dispatch(.setPlatformEnabled(platformId: "codex", enabled: true))
        try bridge.dispatch(.openWindow(.lineup))
        let root = LineupWallView(bridge: bridge)
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1180, height: 740),
                              styleMask: [.titled], backing: .buffered, defer: false)
        window.contentView = root
        let id = "sonori.lineup.lifecycle"
        let filter = try XCTUnwrap(findView(id, in: root) as? NSSegmentedControl)
        XCTAssertTrue(window.makeFirstResponder(filter))
        XCTAssertTrue(window.firstResponder === filter)
        let before = filter.label(forSegment: 0)
        let speaker = SpeakerIdentity(source: "codex", sessionId: "project:/Users/dev/focus")
        try bridge.dispatch(.ingestReport(reportId: "focus", speaker: speaker,
                                          isOpening: false, bodyText: "完成", occurredAtSecs: 4_102_444_800))
        let after = bridge.lineupStore.value.viewModel.activeCountTitle
        XCTAssertNotEqual(before, after)
        try await waitUntil { (findView(id, in: root) as? NSSegmentedControl)?.label(forSegment: 0) == after }
        XCTAssertTrue(findView(id, in: root) === filter)
        XCTAssertTrue(window.firstResponder === filter)
    }

    func testReportRefreshKeepsFocusedSidebarButtons() async throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }
        try bridge.dispatch(.setPlatformEnabled(platformId: "codex", enabled: true))
        try bridge.dispatch(.openWindow(.lineup))
        let root = LineupWallView(bridge: bridge)
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1180, height: 740),
                              styleMask: [.titled], backing: .buffered, defer: false)
        window.contentView = root
        let codex = "sonori.lineup.platform.codex"
        for id in ["sonori.lineup.platform.all", codex, "sonori.lineup.platform.info.codex"] {
            let button = try XCTUnwrap(findView(id, in: root) as? NSButton)
            XCTAssertTrue(window.makeFirstResponder(button), id)
            XCTAssertTrue(window.firstResponder === button, id)
            let before = bridge.lineupStore.value.viewModel.allSpeakersCount
            let speaker = SpeakerIdentity(source: "codex", sessionId: "project:/Users/dev/\(id)")
            try bridge.dispatch(.ingestReport(reportId: id, speaker: speaker, isOpening: false,
                                              bodyText: "完成", occurredAtSecs: 4_102_444_800))
            let vm = bridge.lineupStore.value.viewModel
            XCTAssertEqual(vm.allSpeakersCount, before + 1)
            let item = try XCTUnwrap(vm.platforms.first { $0.id == "codex" })
            let updatedLabel = "\(item.name)，\(item.linkLabel)，\(item.speakerCount)"
            try await waitUntil { findView(codex, in: root)?.accessibilityLabel() == updatedLabel }
            XCTAssertTrue(findView(id, in: root) === button, id)
            XCTAssertTrue(window.firstResponder === button, id)
        }
    }

    func testAnnounceRefreshKeepsFocusedControlsAndPrefixEditor() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }
        let pane = AnnounceSettingsPane(bridge: bridge)
        try bridge.dispatch(.openWindow(.settings))
        try bridge.dispatch(.selectSettingsTab(.announce))
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 650, height: 800),
                              styleMask: [.titled], backing: .buffered, defer: false)
        window.contentView = pane
        func refresh() throws {
            let enabled = bridge.snapshot.settings.announce.quietHoursEnabled
            try bridge.dispatch(.setQuietHours(enabled: !enabled, startHour: 21, endHour: 7))
            let settings = bridge.snapshot.settings
            pane.render(settings.announce, provider: settings.voices.summaryProvider)
        }
        try refresh()
        let controls = ["turnFinish", "broadcastMode", "summaryProvider", "bulletinSurface", "bulletinCapacity",
                        "openStyleSettings", "decisionTriage", "decisionKey", "prefixMode"]
        for id in controls.map({ "sonori.settings.announce.\($0)" }) + ["sonori.settings.quietHours"] {
            let control = try XCTUnwrap(findView(id, in: pane))
            XCTAssertTrue(window.makeFirstResponder(control), id)
            XCTAssertTrue(window.firstResponder === control, id)
            try refresh()
            XCTAssertTrue(findView(id, in: pane) === control, id)
            XCTAssertTrue(window.firstResponder === control, id)
        }
        let id = "sonori.settings.announce.customPrefix"
        let field = try XCTUnwrap(findView(id, in: pane) as? NSTextField)
        XCTAssertTrue(window.makeFirstResponder(field))
        let editor = try XCTUnwrap(field.currentEditor())
        try refresh()
        XCTAssertTrue(findView(id, in: pane) === field)
        XCTAssertTrue(field.currentEditor() === editor)
        XCTAssertTrue(window.firstResponder === editor)
    }

    func testMutePatchKeepsFocusedSpeakerSwitch() async throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test","--lineup-preview"]}"#)
        defer { bridge.shutdown() }
        let delegate = AppDelegate(bridge: bridge, activationPolicySink: RecordingActivationPolicySink(),
                                   installStatusItem: false, showWindowsOnScreen: false)
        let window = try XCTUnwrap(delegate.shellWindows[.lineup])
        let root = try XCTUnwrap(window.contentView)
        let speaker = try XCTUnwrap(bridge.snapshot.lineupWall.speakers.first)
        let id = "sonori.lineup.mute.\(speaker.identity.sessionId)"
        let mute = try XCTUnwrap(findView(id, in: root) as? NSSwitch)
        XCTAssertTrue(window.makeFirstResponder(mute))
        XCTAssertTrue(window.firstResponder === mute)
        mute.state = speaker.isMuted ? .off : .on
        XCTAssertTrue(mute.sendAction(mute.action, to: mute.target))
        XCTAssertEqual(bridge.snapshot.lineupWall.speakers.first { $0.identity == speaker.identity }?.isMuted, !speaker.isMuted)
        try await waitUntil {
            (findView(id, in: root)?.accessibilityValue() as? String) == (speaker.isMuted ? "未静音" : "已静音")
        }
        XCTAssertTrue(findView(id, in: root) === mute)
        XCTAssertTrue(window.firstResponder === mute)
    }

    func testTerminatingFlushesSearchWithoutRemountingAnyWindow() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }
        let delegate = AppDelegate(bridge: bridge, activationPolicySink: RecordingActivationPolicySink(),
                                   installStatusItem: false, showWindowsOnScreen: false)
        var builds: [ShellWindowId: Int] = [:]
        delegate.registerWindowContent(for: .lineup) {
            builds[.lineup, default: 0] += 1
            return LineupWallView(bridge: $0)
        }
        delegate.registerWindowContent(for: .settings) {
            builds[.settings, default: 0] += 1
            return ShellSettingsView(bridge: $0)
        }
        delegate.openAndFocusShellWindow(.lineup)
        delegate.openAndFocusShellWindow(.settings)
        let root = try XCTUnwrap(delegate.shellWindows[.lineup]?.contentView)
        let field = try XCTUnwrap(findView("sonori.lineup.search", in: root) as? DebouncedTextField)
        field.stringValue = "Marin"
        NotificationCenter.default.post(name: NSControl.textDidChangeNotification, object: field)
        XCTAssertTrue(field.model.hasPendingEdit)
        delegate.applicationWillTerminate(Notification(name: NSApplication.willTerminateNotification))
        XCTAssertEqual(bridge.snapshot.lineupWall.searchQuery, "Marin")
        XCTAssertEqual(builds, [.lineup: 1, .settings: 1])
        XCTAssertTrue(delegate.mountedShellWindows.isEmpty)
        XCTAssertFalse(delegate.shellWindows[.lineup]?.contentView is LineupWallView)
        XCTAssertFalse(delegate.shellWindows[.settings]?.contentView is ShellSettingsView)
    }

    func testClosingLineupFlushesSearchWithoutRemountingWindow() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }
        let delegate = AppDelegate(bridge: bridge, activationPolicySink: RecordingActivationPolicySink(),
                                   installStatusItem: false, showWindowsOnScreen: false)
        var builds = 0
        delegate.registerWindowContent(for: .lineup) {
            builds += 1
            return LineupWallView(bridge: $0)
        }
        delegate.openAndFocusShellWindow(.lineup)
        let window = try XCTUnwrap(delegate.shellWindows[.lineup])
        let root = try XCTUnwrap(window.contentView)
        let field = try XCTUnwrap(findView("sonori.lineup.search", in: root) as? DebouncedTextField)
        root.layoutSubtreeIfNeeded()
        XCTAssertEqual(root.bounds.size, NSSize(width: 1180, height: 740))
        field.stringValue = "Marin"
        NotificationCenter.default.post(name: NSControl.textDidChangeNotification, object: field)
        XCTAssertTrue(field.model.hasPendingEdit)
        XCTAssertFalse(delegate.windowShouldClose(window))
        XCTAssertEqual(builds, 1)
        XCTAssertFalse(delegate.mountedShellWindows.contains(.lineup))
        XCTAssertFalse(window.contentView is LineupWallView)
        XCTAssertEqual(bridge.snapshot.lineupWall.searchQuery, "Marin")
    }
}

@MainActor
func findView(_ id: String, in view: NSView) -> NSView? {
    if view.accessibilityIdentifier() == id { return view }
    for child in view.subviews {
        if let match = findView(id, in: child) { return match }
    }
    return nil
}
