import AppKit
import SwiftUI
import XCTest
@testable import SonoriMacOS

@MainActor
final class ExoskeletonLifecycleTests: XCTestCase {
    func testAppDelegateDockPolicyTransitionsAndSingletonShellWindows() throws {
        let hostProcessPolicy = NSApplication.shared.activationPolicy()
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        let sink = RecordingActivationPolicySink()
        let delegate = AppDelegate(
            bridge: bridge,
            activationPolicySink: sink,
            installStatusItem: false,
            showWindowsOnScreen: false
        )

        XCTAssertEqual(sink.currentPolicy, .accessory)
        XCTAssertEqual(delegate.lastAppliedPolicy, .accessory)
        XCTAssertEqual(NSApplication.shared.activationPolicy(), hostProcessPolicy)

        try bridge.dispatch(.openWindow(.lineup))
        XCTAssertEqual(sink.currentPolicy, .regular)
        XCTAssertEqual(NSApplication.shared.activationPolicy(), hostProcessPolicy)
        let lineupWin1 = try XCTUnwrap(delegate.shellWindows[.lineup])
        let lineupWin2 = delegate.ensureShellWindow(for: .lineup)
        XCTAssertTrue(lineupWin1 === lineupWin2)
        XCTAssertEqual(lineupWin1.contentRect(forFrameRect: lineupWin1.frame).size, NSSize(width: 1180, height: 740))
        XCTAssertEqual(lineupWin1.accessibilityIdentifier(), "lineup")

        let shouldClose = delegate.windowShouldClose(lineupWin1)
        XCTAssertFalse(shouldClose)
        XCTAssertTrue(bridge.snapshot.visibleWindows.isEmpty)
        XCTAssertEqual(sink.currentPolicy, .accessory)

        try bridge.dispatch(.setShowMenuBar(false))
        XCTAssertEqual(sink.currentPolicy, .regular)
        try bridge.dispatch(.setShowMenuBar(true))
        XCTAssertEqual(sink.currentPolicy, .accessory)

        let settingsWin = delegate.ensureShellWindow(for: .settings)
        XCTAssertEqual(settingsWin.contentRect(forFrameRect: settingsWin.frame).size, NSSize(width: 820, height: 620))
        XCTAssertEqual(settingsWin.accessibilityIdentifier(), "settingsWindow")

        let onboardingWin = delegate.ensureShellWindow(for: .onboarding)
        XCTAssertEqual(onboardingWin.contentRect(forFrameRect: onboardingWin.frame).size, NSSize(width: 720, height: 620))
        XCTAssertEqual(onboardingWin.accessibilityIdentifier(), "onboarding")
    }

    func testMainMenuRegistersSixShortcutsAndDispatchesThroughBridge() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        let sink = RecordingActivationPolicySink()
        let delegate = AppDelegate(
            bridge: bridge,
            activationPolicySink: sink,
            installStatusItem: false,
            showWindowsOnScreen: false
        )
        let menu = delegate.installMainMenu()
        let allItems = menu.items.compactMap(\.submenu).flatMap(\.items)

        func findItem(key: String, modifiers: NSEvent.ModifierFlags) -> NSMenuItem? {
            allItems.first { $0.keyEquivalent == key && $0.keyEquivalentModifierMask == modifiers }
        }

        let rightArrow = String(UnicodeScalar(NSRightArrowFunctionKey)!)
        XCTAssertNotNil(findItem(key: "l", modifiers: [.command]))
        XCTAssertNotNil(findItem(key: ",", modifiers: [.command]))
        XCTAssertNotNil(findItem(key: "f", modifiers: [.command]))
        XCTAssertNotNil(findItem(key: " ", modifiers: [.command, .shift]))
        XCTAssertNotNil(findItem(key: rightArrow, modifiers: [.command, .shift]))
        XCTAssertNotNil(findItem(key: "d", modifiers: [.command, .shift]))

        XCTAssertTrue(delegate.invokeShortcutMenuItem(for: .lineupToggle))
        XCTAssertTrue(bridge.snapshot.visibleWindows.contains(.lineup))
        XCTAssertEqual(bridge.snapshot.keyWindow, .lineup)

        XCTAssertTrue(delegate.invokeShortcutMenuItem(for: .search))
        XCTAssertTrue(bridge.snapshot.lineupWall.isSearchFocused)

        XCTAssertTrue(delegate.invokeShortcutMenuItem(for: .settingsOpen))
        XCTAssertTrue(bridge.snapshot.visibleWindows.contains(.settings))

        XCTAssertTrue(delegate.invokeShortcutMenuItem(for: .playbackTogglePause))
        XCTAssertTrue(bridge.snapshot.nowPlaying.isPaused)

        XCTAssertTrue(delegate.invokeShortcutMenuItem(for: .playbackSkip))

        XCTAssertTrue(delegate.invokeShortcutMenuItem(for: .playbackQuiet))
        XCTAssertTrue(bridge.snapshot.menuBar.manualDnd)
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

        panel.triggerSelectGlobalPersona("sajiao")
        XCTAssertEqual(bridge.snapshot.menuBar.globalPersonaId, "sajiao")

        panel.triggerManagePersonas()
        XCTAssertTrue(bridge.snapshot.visibleWindows.contains(.settings))
        XCTAssertEqual(bridge.snapshot.settings.activeTab, .personas)

        let speaker = SpeakerIdentity(source: "codex", sessionId: "project:/Users/dev/sonori")
        panel.triggerInspectSpeakerInLineup(speaker)
        XCTAssertTrue(bridge.snapshot.visibleWindows.contains(.lineup))
        XCTAssertEqual(bridge.snapshot.lineupWall.selectedSpeaker, speaker)

        panel.triggerInspectPlatformDefault("antigravity")
        XCTAssertEqual(
            bridge.snapshot.lineupWall.selectedSpeaker,
            SpeakerIdentity.platformSpeaker("antigravity")
        )

        panel.triggerQuit()
        XCTAssertTrue(didRequestQuit)
    }

    func testCapsulePanelNonActivatingGeometryAndDismissal() throws {
        var dismissCount = 0
        let capsule = CapsulePanel(onDismissRequested: { dismissCount += 1 })

        XCTAssertTrue(capsule.styleMask.contains(.borderless))
        XCTAssertTrue(capsule.styleMask.contains(.nonactivatingPanel))
        XCTAssertFalse(capsule.canBecomeKey)
        XCTAssertFalse(capsule.canBecomeMain)
        XCTAssertEqual(capsule.level, .floating)

        let screenRect = NSRect(x: 0, y: 0, width: 1440, height: 900)
        let target = CapsulePanel.targetFrame(in: screenRect)
        XCTAssertEqual(target.width, 520)
        XCTAssertEqual(target.height, 48)
        XCTAssertEqual(target.origin.x, (1440 - 520) * 0.5)
        XCTAssertEqual(target.origin.y, 900 - 80)

        let visibleState = CapsulePanelState(
            isVisible: true,
            speakerTitle: "项目 · sonori",
            text: "已完成原生外骨骼构建。",
            sourcePlatform: "codex",
            dismissalGeneration: 7,
            shownAtSecs: 1_700_000_000
        )
        capsule.apply(state: visibleState, visibleFrame: screenRect, showOnScreen: false)
        XCTAssertTrue(capsule.currentState.isVisible)
        XCTAssertEqual(capsule.frame, target)

        capsule.dismissImmediately()
        XCTAssertFalse(capsule.currentState.isVisible)
        XCTAssertEqual(dismissCount, 1)
    }

    func testBulletinPanelNotchAndCornerGeometryDragSnapAndNonDismissingJump() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        let panel = BulletinPanel(bridge: bridge)
        XCTAssertTrue(panel.styleMask.contains(.borderless))
        XCTAssertTrue(panel.styleMask.contains(.nonactivatingPanel))
        XCTAssertFalse(panel.canBecomeKey)
        XCTAssertFalse(panel.canBecomeMain)

        let hosting = FirstMouseHostingView(rootView: EmptyView())
        XCTAssertTrue(hosting.acceptsFirstMouse(for: nil))
        XCTAssertFalse(hosting.mouseDownCanMoveWindow)

        try bridge.dispatch(.setBroadcastMode(.silentBulletin))
        try bridge.dispatch(.setPlatformEnabled(platformId: "codex", enabled: true))
        XCTAssertEqual(bridge.snapshot.menuBar.bellState, .silentBulletin)
        XCTAssertEqual(bridge.snapshot.menuBar.broadcastMode, .silentBulletin)

        for i in 1...4 {
            let spk = SpeakerIdentity(source: "codex", sessionId: "sess-swift-\(i)")
            try bridge.dispatch(
                .ingestReport(
                    reportId: "swift-rep-\(i)",
                    speaker: spk,
                    isOpening: false,
                    bodyText: "已完成模块 \(i) 的验证。",
                    occurredAtSecs: Int64(1_700_002_000 + i)
                )
            )
        }

        let notchedMetrics = ScreenDisplayMetrics(
            fullFrame: NSRect(x: 0, y: 0, width: 1512, height: 982),
            visibleFrame: NSRect(x: 0, y: 0, width: 1512, height: 944),
            safeTopInset: 38,
            auxLeftMaxX: 660,
            auxRightMinX: 852
        )
        panel.apply(snapshot: bridge.snapshot.bulletin, metrics: notchedMetrics, showOnScreen: false)
        let firstHosting = try XCTUnwrap(panel.contentView)
        XCTAssertEqual(panel.frame.maxY, 982, accuracy: 0.5)
        XCTAssertEqual(panel.frame.midX, 756, accuracy: 0.5)
        XCTAssertEqual(panel.frame.width, BulletinPanel.collapsedBadgeWidth, accuracy: 0.5)

        panel.handleDragEnded(translation: CGSize(width: 12, height: 12))
        XCTAssertEqual(bridge.snapshot.bulletin.surface, .notchBadge)
        XCTAssertEqual(bridge.snapshot.bulletin.anchor, .preset(corner: .topRight))

        panel.apply(snapshot: bridge.snapshot.bulletin, metrics: notchedMetrics, showOnScreen: false)
        XCTAssertTrue(panel.contentView === firstHosting)

        try bridge.dispatch(.setBulletinSurface(.cornerStack))
        try bridge.dispatch(.setBulletinAnchor(.preset(corner: .bottomRight)))
        let externalMetrics = ScreenDisplayMetrics(
            fullFrame: NSRect(x: 0, y: 0, width: 1920, height: 1080),
            visibleFrame: NSRect(x: 0, y: 40, width: 1920, height: 1015),
            safeTopInset: 0
        )
        panel.apply(snapshot: bridge.snapshot.bulletin, metrics: externalMetrics, showOnScreen: false)
        XCTAssertEqual(panel.frame.maxX, 1920 - BulletinPanel.cornerInset, accuracy: 0.5)
        XCTAssertEqual(panel.frame.minY, 40 + BulletinPanel.cornerInset, accuracy: 0.5)

        let midDragAnchor = BulletinPanel.resolveDraggedAnchor(
            frame: NSRect(x: 500, y: 700, width: 344, height: 260),
            visibleFrame: externalMetrics.visibleFrame
        )
        if case .customNormalized(_, _, let growDownward) = midDragAnchor {
            XCTAssertTrue(growDownward)
        } else {
            XCTFail("Expected customNormalized anchor in middle of screen")
        }

        let topKey = bridge.snapshot.bulletin.visibleSlips[0].conversationKey
        try bridge.dispatch(.activateBulletinSlip(topKey))
        XCTAssertEqual(bridge.snapshot.bulletin.visibleSlips.count, 3)
        XCTAssertEqual(bridge.snapshot.bulletin.visibleSlips[0].readState, .visited)
        XCTAssertEqual(bridge.snapshot.bulletin.unreadCount, 3)

        try bridge.dispatch(.dismissBulletinSlip(topKey))
        XCTAssertEqual(bridge.snapshot.bulletin.visibleSlips.count, 3)
        XCTAssertEqual(bridge.snapshot.bulletin.overflowTotal, 0)

        try bridge.dispatch(.clearAllBulletins)
        XCTAssertTrue(bridge.snapshot.bulletin.visibleSlips.isEmpty)
        XCTAssertFalse(bridge.snapshot.bulletin.isVisible)
    }
}
