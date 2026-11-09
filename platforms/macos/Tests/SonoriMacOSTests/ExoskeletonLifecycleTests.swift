import AppKit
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
}
