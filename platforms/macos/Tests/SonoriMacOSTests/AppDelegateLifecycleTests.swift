import AppKit
import SwiftUI
import XCTest
@testable import SonoriMacOS

@MainActor
final class AppDelegateLifecycleTests: XCTestCase {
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
        XCTAssertTrue(lineupWin1.styleMask.contains(.resizable))
        XCTAssertEqual(FirstMouseHostingView(rootView: EmptyView()).sizingOptions, [])
        XCTAssertEqual(lineupWin1.standardWindowButton(.zoomButton)?.isEnabled, true)
        XCTAssertTrue(delegate.mountedShellWindows.contains(.lineup))

        let shouldClose = delegate.windowShouldClose(lineupWin1)
        XCTAssertFalse(shouldClose)
        XCTAssertFalse(delegate.mountedShellWindows.contains(.lineup))
        XCTAssertEqual(lineupWin1.contentRect(forFrameRect: lineupWin1.frame).size, NSSize(width: 1180, height: 740))
        XCTAssertTrue(bridge.snapshot.visibleWindows.isEmpty)
        XCTAssertEqual(sink.currentPolicy, .accessory)

        try bridge.dispatch(.openWindow(.lineup))
        XCTAssertTrue(delegate.mountedShellWindows.contains(.lineup))
        _ = delegate.windowShouldClose(lineupWin1)

        try bridge.dispatch(.setShowMenuBar(false))
        XCTAssertEqual(sink.currentPolicy, .regular)
        try bridge.dispatch(.setShowMenuBar(true))
        XCTAssertEqual(sink.currentPolicy, .accessory)

        let settingsWin = delegate.ensureShellWindow(for: .settings)
        XCTAssertEqual(settingsWin.contentRect(forFrameRect: settingsWin.frame).size, NSSize(width: 820, height: 620))
        XCTAssertEqual(settingsWin.accessibilityIdentifier(), "settingsWindow")
        XCTAssertFalse(settingsWin.styleMask.contains(.resizable))
        XCTAssertEqual(settingsWin.standardWindowButton(.zoomButton)?.isEnabled, false)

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

    func testUnrelatedSnapshotDoesNotHijackWindowOrder() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }
        let sink = RecordingActivationPolicySink()
        let delegate = AppDelegate(bridge: bridge, activationPolicySink: sink, installStatusItem: false, showWindowsOnScreen: true)
        let auxWin = NSWindow(
            contentRect: NSRect(x: 100, y: 100, width: 200, height: 200),
            styleMask: [.titled],
            backing: .buffered,
            defer: false
        )
        auxWin.isReleasedWhenClosed = false
        defer {
            auxWin.orderOut(nil)
            delegate.shellWindows.values.forEach { $0.orderOut(nil) }
            delegate.menuBarPanel.orderOut(nil)
            delegate.capsulePanel.orderOut(nil)
            delegate.bulletinPanel.orderOut(nil)
        }

        try bridge.dispatch(.openWindow(.lineup))
        let lineup = delegate.ensureShellWindow(for: .lineup)
        XCTAssertTrue(lineup.isVisible)
        auxWin.makeKeyAndOrderFront(nil)
        let before = NSApplication.shared.orderedWindows.filter { $0 === auxWin || $0 === lineup }
        XCTAssertTrue(before.first === auxWin)

        try bridge.dispatch(.setPaused(true))
        XCTAssertEqual(bridge.snapshot.keyWindow, .lineup)
        let after = NSApplication.shared.orderedWindows.filter { $0 === auxWin || $0 === lineup }
        XCTAssertTrue(after.first === auxWin)
    }
}
