import AppKit
import CoreGraphics
import QuartzCore
import XCTest
@testable import SonoriMacOS

@MainActor
final class MenuBarCorrectnessTests: XCTestCase {
    private func ensureAccessoryWindowServerConnection() {
        let app = NSApplication.shared
        if app.activationPolicy() == .prohibited {
            _ = app.setActivationPolicy(.accessory)
        }
        if !app.isRunning {
            app.finishLaunching()
        }
    }

    private func drainAppKitEvents(duration: TimeInterval = 0.03) {
        let app = NSApplication.shared
        let deadline = Date().addingTimeInterval(duration)
        while let event = app.nextEvent(matching: .any, until: deadline, inMode: .default, dequeue: true) {
            app.sendEvent(event)
        }
    }

    private func windowServerEntry(for windowNumber: Int) -> [String: Any]? {
        CATransaction.flush()
        guard windowNumber > 0,
              let rawList = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]]
        else {
            return nil
        }
        return rawList.first { ($0[kCGWindowNumber as String] as? Int) == windowNumber }
    }

    func testOverlayPanelsInheritResidentOverlayPanelAndLockHidesOnDeactivateFalse() throws {
        ensureAccessoryWindowServerConnection()

        let rawDefaultPanel = NSPanel()
        defer { rawDefaultPanel.orderOut(nil) }
        XCTAssertTrue(rawDefaultPanel.hidesOnDeactivate)

        let rawBrokenPanel = NSPanel(
            contentRect: NSRect(x: 80, y: 80, width: 200, height: 120),
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        defer { rawBrokenPanel.orderOut(nil) }
        rawBrokenPanel.level = .statusBar
        rawBrokenPanel.hidesOnDeactivate = true
        XCTAssertTrue(rawBrokenPanel.hidesOnDeactivate)
        drainAppKitEvents()
        if !NSApplication.shared.isActive {
            rawBrokenPanel.orderFrontRegardless()
            rawBrokenPanel.displayIfNeeded()
            XCTAssertNil(windowServerEntry(for: rawBrokenPanel.windowNumber))
        }

        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }

        let menuPanel = MenuBarPanel(bridge: bridge)
        let capsulePanel = CapsulePanel()
        let bulletinPanel = BulletinPanel(bridge: bridge)
        defer {
            menuPanel.orderOut(nil)
            capsulePanel.orderOut(nil)
            bulletinPanel.orderOut(nil)
        }

        for panel: NSPanel in [menuPanel, capsulePanel, bulletinPanel] {
            XCTAssertTrue((panel as AnyObject) is ResidentOverlayPanel)
            XCTAssertFalse(panel.hidesOnDeactivate)
            panel.hidesOnDeactivate = true
            XCTAssertFalse(panel.hidesOnDeactivate)
        }
    }

    func testStatusBarLeftClickPresentsMenuBarPanelInWindowServerAndSecondClickCloses() throws {
        ensureAccessoryWindowServerConnection()

        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }
        let delegate = AppDelegate(
            bridge: bridge,
            installStatusItem: false,
            showWindowsOnScreen: true
        )
        defer {
            delegate.menuBarPanel.orderOut(nil)
            delegate.capsulePanel.orderOut(nil)
            delegate.bulletinPanel.orderOut(nil)
        }

        delegate.statusController.handleActivation(isContextClick: false, popUpOnButton: false)
        delegate.menuBarPanel.displayIfNeeded()
        XCTAssertTrue(bridge.snapshot.menuBar.isPanelOpen)
        XCTAssertTrue(delegate.menuBarPanel.isVisible)

        let winNumber = delegate.menuBarPanel.windowNumber
        XCTAssertGreaterThan(winNumber, 0)
        let onscreenEntry = try XCTUnwrap(windowServerEntry(for: winNumber))
        XCTAssertEqual(onscreenEntry[kCGWindowIsOnscreen as String] as? Bool, true)

        let anchoredPanel = MenuBarPanel(bridge: bridge)
        anchoredPanel.setFrameOrigin(NSPoint(x: 120, y: 400))
        anchoredPanel.presentOverlay(makeKeyPanel: false)
        defer { anchoredPanel.orderOut(nil) }

        let initialHeight = delegate.menuBarPanel.frame.height
        let initialTopY = delegate.menuBarPanel.frame.maxY
        let anchoredInitialHeight = anchoredPanel.frame.height
        let anchoredInitialTopY = anchoredPanel.frame.maxY

        try bridge.dispatch(.setPlatformEnabled(platformId: "codex", enabled: true))
        try bridge.dispatch(.setPaused(true))
        for idx in 1...3 {
            let spk = SpeakerIdentity(source: "codex", sessionId: "project:/Users/dev/top-edge-\(idx)")
            try bridge.dispatch(
                .ingestReport(
                    reportId: "top-edge-\(idx)",
                    speaker: spk,
                    isOpening: false,
                    bodyText: "面板增长时保持上沿锚定测试回报 \(idx)",
                    occurredAtSecs: Int64(1_700_000_600 + idx)
                )
            )
        }
        XCTAssertGreaterThan(delegate.menuBarPanel.frame.height, initialHeight)
        XCTAssertLessThanOrEqual(delegate.menuBarPanel.frame.maxY, initialTopY)
        XCTAssertGreaterThan(anchoredPanel.frame.height, anchoredInitialHeight)
        XCTAssertEqual(anchoredPanel.frame.maxY, anchoredInitialTopY, accuracy: 0.5)

        delegate.statusController.handleActivation(isContextClick: false, popUpOnButton: false)
        XCTAssertFalse(bridge.snapshot.menuBar.isPanelOpen)
        XCTAssertFalse(delegate.menuBarPanel.isVisible)
        XCTAssertNil(windowServerEntry(for: winNumber))
    }

    func testStatusBarContextClickDismissesOpenPanelAndFallbackMenuDispatchesAllActions() throws {
        let rightDown = try XCTUnwrap(
            NSEvent.mouseEvent(
                with: .rightMouseDown,
                location: .zero,
                modifierFlags: [],
                timestamp: 0,
                windowNumber: 0,
                context: nil,
                eventNumber: 1,
                clickCount: 1,
                pressure: 1
            )
        )
        let controlLeftDown = try XCTUnwrap(
            NSEvent.mouseEvent(
                with: .leftMouseDown,
                location: .zero,
                modifierFlags: [.control],
                timestamp: 0,
                windowNumber: 0,
                context: nil,
                eventNumber: 2,
                clickCount: 1,
                pressure: 1
            )
        )
        let plainLeftDown = try XCTUnwrap(
            NSEvent.mouseEvent(
                with: .leftMouseDown,
                location: .zero,
                modifierFlags: [],
                timestamp: 0,
                windowNumber: 0,
                context: nil,
                eventNumber: 3,
                clickCount: 1,
                pressure: 1
            )
        )
        XCTAssertTrue(SuzuStatusController.isContextClick(rightDown))
        XCTAssertTrue(SuzuStatusController.isContextClick(controlLeftDown))
        XCTAssertFalse(SuzuStatusController.isContextClick(plainLeftDown))
        XCTAssertFalse(SuzuStatusController.isContextClick(nil))

        ensureAccessoryWindowServerConnection()
        let onscreenBridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { onscreenBridge.shutdown() }
        let onscreenDelegate = AppDelegate(
            bridge: onscreenBridge,
            installStatusItem: false,
            showWindowsOnScreen: true
        )
        defer {
            onscreenDelegate.menuBarPanel.orderOut(nil)
            onscreenDelegate.capsulePanel.orderOut(nil)
            onscreenDelegate.bulletinPanel.orderOut(nil)
        }
        onscreenDelegate.statusController.handleActivation(isContextClick: false, popUpOnButton: false)
        onscreenDelegate.menuBarPanel.displayIfNeeded()
        XCTAssertTrue(onscreenBridge.snapshot.menuBar.isPanelOpen)
        XCTAssertTrue(onscreenDelegate.menuBarPanel.isVisible)

        onscreenDelegate.statusController.handleActivation(isContextClick: true, popUpOnButton: false)
        XCTAssertFalse(onscreenBridge.snapshot.menuBar.isPanelOpen)
        XCTAssertFalse(onscreenDelegate.menuBarPanel.isVisible)

        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }
        let delegate = AppDelegate(
            bridge: bridge,
            activationPolicySink: RecordingActivationPolicySink(),
            installStatusItem: false,
            showWindowsOnScreen: false
        )

        var quitRequested = 0
        delegate.menuBarPanel.onRequestQuit = { quitRequested += 1 }
        delegate.statusController.handleActivation(isContextClick: false, popUpOnButton: false)
        XCTAssertTrue(bridge.snapshot.menuBar.isPanelOpen)

        delegate.statusController.handleActivation(isContextClick: true, popUpOnButton: false)
        XCTAssertFalse(bridge.snapshot.menuBar.isPanelOpen)

        let menu = try XCTUnwrap(delegate.statusController.lastPresentedContextMenu)
        func item(_ id: String) throws -> NSMenuItem {
            try XCTUnwrap(menu.items.first { $0.identifier?.rawValue == id })
        }

        let lineupItem = try item("sonori.statusMenu.lineup")
        let settingsItem = try item("sonori.statusMenu.settings")
        let quietItem = try item("sonori.statusMenu.quiet")
        let quitItem = try item("sonori.statusMenu.quit")

        XCTAssertEqual(quietItem.state, .off)
        XCTAssertTrue(NSApplication.shared.sendAction(try XCTUnwrap(lineupItem.action), to: lineupItem.target, from: lineupItem))
        XCTAssertTrue(bridge.snapshot.visibleWindows.contains(.lineup))

        XCTAssertTrue(NSApplication.shared.sendAction(try XCTUnwrap(settingsItem.action), to: settingsItem.target, from: settingsItem))
        XCTAssertTrue(bridge.snapshot.visibleWindows.contains(.settings))

        XCTAssertTrue(NSApplication.shared.sendAction(try XCTUnwrap(quietItem.action), to: quietItem.target, from: quietItem))
        XCTAssertTrue(bridge.snapshot.menuBar.manualDnd)
        XCTAssertTrue(delegate.statusController.lastIsQuietActive)
        let quietActiveMenu = delegate.statusController.buildContextMenu()
        let activeQuietItem = try XCTUnwrap(quietActiveMenu.items.first { $0.identifier?.rawValue == "sonori.statusMenu.quiet" })
        XCTAssertEqual(activeQuietItem.state, .on)
        XCTAssertEqual(activeQuietItem.title, "关闭勿扰")

        XCTAssertTrue(NSApplication.shared.sendAction(try XCTUnwrap(quitItem.action), to: quitItem.target, from: quitItem))
        XCTAssertEqual(quitRequested, 1)
    }

    func testQaStatusControllerRendersVisibleQaBadgeAndAccessibilityLabel() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }

        let qaStatus = SuzuStatusController(installInSystemStatusBar: false, isQaInstance: true, onActivate: {})
        let prodStatus = SuzuStatusController(installInSystemStatusBar: false, isQaInstance: false, onActivate: {})

        qaStatus.update(with: bridge.snapshot.menuBar)
        prodStatus.update(with: bridge.snapshot.menuBar)
        XCTAssertEqual(qaStatus.lastAccessibilityLabel, "Sonori QA")
        XCTAssertEqual(qaStatus.lastRenderedTitle, " QA")
        XCTAssertEqual(prodStatus.lastAccessibilityLabel, "Sonori")
        XCTAssertEqual(prodStatus.lastRenderedTitle, "")

        let speaker = SpeakerIdentity(source: "codex", sessionId: "project:/Users/dev/sonori")
        try bridge.dispatch(.setPaused(true))
        for idx in 1...2 {
            try bridge.dispatch(
                .ingestReport(
                    reportId: "qa-badge-\(idx)",
                    speaker: speaker,
                    isOpening: false,
                    bodyText: "QA badge queue item \(idx)",
                    occurredAtSecs: Int64(1_700_000_500 + idx)
                )
            )
        }
        try bridge.dispatch(.setPaused(false))

        qaStatus.update(with: bridge.snapshot.menuBar)
        prodStatus.update(with: bridge.snapshot.menuBar)
        XCTAssertEqual(bridge.snapshot.menuBar.pendingQueueCount, 2)
        XCTAssertEqual(qaStatus.lastAccessibilityLabel, "Sonori QA")
        XCTAssertEqual(qaStatus.lastRenderedTitle, " QA 2")
        XCTAssertEqual(prodStatus.lastAccessibilityLabel, "Sonori")
        XCTAssertEqual(prodStatus.lastRenderedTitle, " 2")
    }

    func testDismissingMenuBarPanelDoesNotHijackFocusWhileExplicitOpenBringsBackgroundLineupFront() throws {
        ensureAccessoryWindowServerConnection()

        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }
        let delegate = AppDelegate(
            bridge: bridge,
            activationPolicySink: RecordingActivationPolicySink(),
            installStatusItem: false,
            showWindowsOnScreen: true
        )
        let auxWin = NSWindow(
            contentRect: NSRect(x: 140, y: 140, width: 240, height: 180),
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
            drainAppKitEvents()
            NSApplication.shared.deactivate()
            drainAppKitEvents()
        }

        try bridge.dispatch(.openWindow(.lineup))
        let lineup = try XCTUnwrap(delegate.shellWindows[.lineup])
        XCTAssertTrue(lineup.isVisible)

        auxWin.makeKeyAndOrderFront(nil)
        XCTAssertTrue(NSApplication.shared.orderedWindows.first === auxWin)

        delegate.statusController.handleActivation(isContextClick: false, popUpOnButton: false)
        XCTAssertTrue(delegate.menuBarPanel.isVisible)

        delegate.menuBarPanel.orderOut(nil)
        XCTAssertFalse(delegate.menuBarPanel.isVisible)
        XCTAssertFalse(bridge.snapshot.menuBar.isPanelOpen)
        let afterPassiveDismiss = NSApplication.shared.orderedWindows.filter { $0 === auxWin || $0 === lineup }
        XCTAssertTrue(afterPassiveDismiss.first === auxWin)

        delegate.openAndFocusShellWindow(.lineup)
        let afterExplicitOpen = NSApplication.shared.orderedWindows.filter { $0 === auxWin || $0 === lineup }
        XCTAssertTrue(afterExplicitOpen.first === lineup)

        auxWin.makeKeyAndOrderFront(nil)
        delegate.statusController.handleActivation(isContextClick: false, popUpOnButton: false)
        delegate.menuBarPanel.triggerOpenLineup()
        XCTAssertFalse(delegate.menuBarPanel.isVisible)
        let afterPanelOpenLineup = NSApplication.shared.orderedWindows.filter { $0 === auxWin || $0 === lineup }
        XCTAssertTrue(afterPanelOpenLineup.first === lineup)
    }
}
