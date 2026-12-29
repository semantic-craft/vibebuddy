import AppKit
import XCTest
@testable import SonoriMacOS

@MainActor
final class MenuBarPanelTests: XCTestCase {
    func testPersonaStripKeepsScrollAcrossSelectionPlaybackAndDelivery() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }
        try bridge.dispatch(.setPlatformEnabled(platformId: "codex", enabled: true))
        let panel = MenuBarPanel(bridge: bridge)
        let root = try XCTUnwrap(panel.contentView)
        let item = try XCTUnwrap(bridge.snapshot.menuBar.personaChips?.first { $0.id == "butler" })
        root.layoutSubtreeIfNeeded()
        let button = try XCTUnwrap(findView(item.axId, in: root) as? NSButton)
        let scroll = try XCTUnwrap(button.enclosingScrollView)
        button.scrollToVisible(button.bounds)
        let offset = scroll.contentView.bounds.minX
        XCTAssertGreaterThan(offset, 0)
        func checkPatch() throws {
            panel.apply(snapshot: bridge.snapshot)
            root.layoutSubtreeIfNeeded()
            let current = try XCTUnwrap(findView(item.axId, in: root)?.enclosingScrollView)
            XCTAssertTrue(current === scroll)
            XCTAssertGreaterThan(current.contentView.bounds.minX, 0)
            XCTAssertEqual(current.contentView.bounds.minX, offset, accuracy: 2)
        }
        button.performClick(nil)
        XCTAssertTrue(bridge.snapshot.menuBar.personaChips?.contains { $0.id == "butler" && $0.isSelected } == true)
        try checkPatch()
        try bridge.dispatch(.setPaused(true))
        try checkPatch()
        try bridge.dispatch(.ingestReport(reportId: "strip", speaker: .platformSpeaker("codex"), isOpening: false,
                                          bodyText: "播放更新", occurredAtSecs: 1_700_000_123))
        XCTAssertFalse(bridge.snapshot.recentDeliveries.isEmpty)
        try checkPatch()
    }

    func testMenuBarPanelWidthIdentifiersAndActions() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        var didRequestQuit = false
        let panel = MenuBarPanel(bridge: bridge, onRequestQuit: { didRequestQuit = true })

        XCTAssertEqual(MenuBarPanel.panelWidth, 300)
        XCTAssertEqual(panel.contentRect(forFrameRect: panel.frame).width, 300)

        let vm0 = panel.currentViewModel
        XCTAssertEqual(vm0.width, 300)
        XCTAssertEqual(vm0.phaseIdentifier, "sonori.menu.phase")
        XCTAssertEqual(vm0.pendingIdentifier, "sonori.menu.pending")
        XCTAssertEqual(vm0.pauseIdentifier, "panelPause")
        XCTAssertEqual(vm0.skipIdentifier, "panelSkip")
        XCTAssertEqual(vm0.quietIdentifier, "panelQuiet")
        XCTAssertEqual(vm0.lineupButtonIdentifier, "sonori.menu.lineup")
        XCTAssertEqual(vm0.settingsButtonIdentifier, "sonori.menu.settings")
        XCTAssertEqual(vm0.quitButtonIdentifier, "panelQuit")
        XCTAssertTrue(vm0.showsEmptyState)

        panel.triggerPauseResume()
        XCTAssertTrue(bridge.snapshot.nowPlaying.isPaused)
        XCTAssertEqual(panel.currentViewModel.pauseButtonTitle, "继续")

        panel.triggerQuietToggle()
        XCTAssertTrue(panel.currentViewModel.isQuietActive)

        panel.triggerQuit()
        XCTAssertTrue(didRequestQuit)
    }

    func testMenuBarPanelFitsThreeDeliveriesHandlesShortcutsAndSyncsTransientDismissal() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }
        let sink = RecordingActivationPolicySink()
        let delegate = AppDelegate(
            bridge: bridge,
            activationPolicySink: sink,
            installStatusItem: false,
            showWindowsOnScreen: false
        )

        try bridge.dispatch(.setPlatformEnabled(platformId: "codex", enabled: true))
        for i in 1...3 {
            let spk = SpeakerIdentity(source: "codex", sessionId: "project:/Users/dev/p\(i)")
            try bridge.dispatch(
                .ingestReport(
                    reportId: "rep-m\(i)",
                    speaker: spk,
                    isOpening: false,
                    bodyText: "测试回报内容 \(i)，验证菜单栏高度适应与快捷键。",
                    occurredAtSecs: Int64(1_700_000_100 + i)
                )
            )
        }
        XCTAssertEqual(bridge.snapshot.recentDeliveries.count, 3)

        try bridge.dispatch(.toggleMenuPanel)
        XCTAssertEqual(delegate.menuBarPanel.contentView?.acceptsFirstMouse(for: nil), true)

        let requiredHeight = try XCTUnwrap(
            (delegate.menuBarPanel.contentView as? OverlayContent)?.measuredFittingSize().height
        )
        XCTAssertGreaterThan(requiredHeight, MenuBarPanel.minHeight)
        XCTAssertGreaterThanOrEqual(delegate.menuBarPanel.contentLayoutRect.height, floor(requiredHeight))

        func makeKeyEvent(flags: NSEvent.ModifierFlags, chars: String, charsIgnoring: String, keyCode: UInt16) -> NSEvent {
            try! XCTUnwrap(
                NSEvent.keyEvent(
                    with: .keyDown,
                    location: .zero,
                    modifierFlags: flags,
                    timestamp: 0,
                    windowNumber: delegate.menuBarPanel.windowNumber,
                    context: nil,
                    characters: chars,
                    charactersIgnoringModifiers: charsIgnoring,
                    isARepeat: false,
                    keyCode: keyCode
                )
            )
        }

        XCTAssertTrue(delegate.menuBarPanel.performKeyEquivalent(with: makeKeyEvent(flags: [.command, .shift], chars: "D", charsIgnoring: "d", keyCode: 2)))
        XCTAssertTrue(bridge.snapshot.menuBar.manualDnd)

        XCTAssertTrue(delegate.menuBarPanel.performKeyEquivalent(with: makeKeyEvent(flags: [.command], chars: ",", charsIgnoring: ",", keyCode: 43)))
        XCTAssertTrue(bridge.snapshot.visibleWindows.contains(.settings))
        XCTAssertFalse(bridge.snapshot.menuBar.isPanelOpen)

        try bridge.dispatch(.toggleMenuPanel)
        XCTAssertTrue(delegate.menuBarPanel.performKeyEquivalent(with: makeKeyEvent(flags: [.command], chars: "l", charsIgnoring: "l", keyCode: 37)))
        XCTAssertTrue(bridge.snapshot.visibleWindows.contains(.lineup))
        XCTAssertFalse(bridge.snapshot.menuBar.isPanelOpen)

        var quitCount = 0
        delegate.menuBarPanel.onRequestQuit = { quitCount += 1 }
        XCTAssertTrue(delegate.menuBarPanel.performKeyEquivalent(with: makeKeyEvent(flags: [.command], chars: "q", charsIgnoring: "q", keyCode: 12)))
        XCTAssertEqual(quitCount, 1)

        try bridge.dispatch(.closeWindow(.lineup))
        try bridge.dispatch(.closeWindow(.settings))
        try bridge.dispatch(.toggleMenuPanel)
        delegate.menuBarPanel.cancelOperation(nil)
        XCTAssertFalse(bridge.snapshot.menuBar.isPanelOpen)

        let screenDelegate = AppDelegate(
            bridge: bridge,
            activationPolicySink: sink,
            installStatusItem: false,
            showWindowsOnScreen: true
        )
        defer {
            screenDelegate.menuBarPanel.orderOut(nil)
            screenDelegate.capsulePanel.orderOut(nil)
            screenDelegate.bulletinPanel.orderOut(nil)
        }

        try bridge.dispatch(.toggleMenuPanel)
        XCTAssertTrue(screenDelegate.menuBarPanel.isVisible)

        screenDelegate.menuBarPanel.resignKey()
        XCTAssertFalse(screenDelegate.menuBarPanel.isVisible)
        XCTAssertFalse(bridge.snapshot.menuBar.isPanelOpen)

        let spk4 = SpeakerIdentity(source: "codex", sessionId: "project:/Users/dev/p4")
        try bridge.dispatch(
            .ingestReport(
                reportId: "rep-m4",
                speaker: spk4,
                isOpening: false,
                bodyText: "测试回报内容 4，验证不会意外复活。",
                occurredAtSecs: 1_700_000_104
            )
        )
        XCTAssertFalse(screenDelegate.menuBarPanel.isVisible)
        XCTAssertFalse(bridge.snapshot.menuBar.isPanelOpen)
    }

    func testStaleDeactivationTaskDoesNotDismissReopenedMenuBarPanel() async throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }
        let panel = MenuBarPanel(bridge: bridge)
        panel.makeKeyAndOrderFront(nil)
        panel.setTransientMonitoringActive(true)
        NotificationCenter.default.post(name: NSApplication.didResignActiveNotification, object: nil)
        panel.setTransientMonitoringActive(false)
        panel.setTransientMonitoringActive(true)
        await withCheckedContinuation { continuation in
            DispatchQueue.main.async { continuation.resume() }
        }
        XCTAssertTrue(panel.isVisible)
        panel.orderOut(nil)
    }

    func testMenuBarPanelShortcutsSyncWithMainMenuAndTolerateCapsLock() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }
        let delegate = AppDelegate(bridge: bridge, activationPolicySink: RecordingActivationPolicySink(), installStatusItem: false, showWindowsOnScreen: false)
        _ = delegate.installMainMenu()
        let panel = delegate.menuBarPanel
        func makeKey(flags: NSEvent.ModifierFlags, chars: String, charsIgnoring: String, keyCode: UInt16) -> NSEvent {
            NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: panel.windowNumber, context: nil, characters: chars, charactersIgnoringModifiers: charsIgnoring, isARepeat: false, keyCode: keyCode)!
        }
        XCTAssertTrue(panel.performKeyEquivalent(with: makeKey(flags: [.command, .capsLock], chars: "l", charsIgnoring: "l", keyCode: 37)))
        XCTAssertTrue(bridge.snapshot.visibleWindows.contains(.lineup))
        XCTAssertTrue(panel.performKeyEquivalent(with: makeKey(flags: [.command, .capsLock], chars: "l", charsIgnoring: "l", keyCode: 37)))
        XCTAssertFalse(bridge.snapshot.visibleWindows.contains(.lineup))
        XCTAssertTrue(panel.performKeyEquivalent(with: makeKey(flags: [.command, .shift, .capsLock], chars: " ", charsIgnoring: " ", keyCode: 49)))
        XCTAssertTrue(bridge.snapshot.nowPlaying.isPaused)
        XCTAssertTrue(delegate.invokeShortcutMenuItem(for: .playbackTogglePause))
        XCTAssertFalse(bridge.snapshot.nowPlaying.isPaused)
        XCTAssertTrue(panel.performKeyEquivalent(with: makeKey(flags: [.command, .shift, .capsLock], chars: "D", charsIgnoring: "d", keyCode: 2)))
        XCTAssertEqual(bridge.snapshot.menuBar.bellState, .doNotDisturb)
        XCTAssertTrue(delegate.invokeShortcutMenuItem(for: .playbackQuiet))
        XCTAssertNotEqual(bridge.snapshot.menuBar.bellState, .doNotDisturb)
    }

    func testStandaloneMenuBarPanelUpdatesRootViewAndHeightOnBridgeMutations() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }
        let panel = MenuBarPanel(bridge: bridge)
        let initialDeliveries = panel.currentViewModel.visibleDeliveries.count
        XCTAssertEqual(initialDeliveries, 0)
        try bridge.dispatch(.setPlatformEnabled(platformId: "codex", enabled: true))
        for i in 1...3 {
            let spk = SpeakerIdentity(source: "codex", sessionId: "project:/Users/dev/p\(i)")
            try bridge.dispatch(.ingestReport(reportId: "rep-mut-\(i)", speaker: spk, isOpening: false, bodyText: "内容 \(i)", occurredAtSecs: Int64(1_700_000_300 + i)))
        }
        XCTAssertEqual(panel.currentViewModel.visibleDeliveries.count, 3)
        XCTAssertGreaterThan(panel.frame.height, MenuBarPanel.minHeight)
    }
}
