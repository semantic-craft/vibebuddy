import AppKit
import Darwin

@MainActor
public final class AppDelegate: NSObject, NSApplicationDelegate, NSWindowDelegate {
    public let bridge: SonoriBridge
    public let statusController: SuzuStatusController
    public let menuBarPanel: MenuBarPanel
    public let capsulePanel: CapsulePanel
    public let bulletinPanel: BulletinPanel
    public let activationPolicySink: ActivationPolicySink
    public let showWindowsOnScreen: Bool

    public private(set) var shellWindows: [ShellWindowId: NSWindow] = [:]
    public private(set) var lastAppliedPolicy: NSApplication.ActivationPolicy?
    public var installedMenu: NSMenu?
    public private(set) var mountedShellWindows: Set<ShellWindowId> = []
    public var onRequestTerminate: @MainActor () -> Void = { NSApplication.shared.terminate(nil) }
    internal weak var checkUpdatesMenuItem: NSMenuItem?

    private var isTerminating = false
    private var unmountingShellWindows: Set<ShellWindowId> = []
    private var snapshotObserverToken: BridgeObserverToken?
    private var windowViewBuilders: [ShellWindowId: @MainActor (SonoriBridge) -> NSView] = [:]
    private var previouslyVisibleShellWindows: Set<ShellWindowId> = []
    private var previousKeyWindow: ShellWindowId?
    private var lastFocusedWindowDuringReconcile: ShellWindowId?
    private var didRequestRelaunchTermination = false
    private var lastMenuBarSnapshot: MenuBarSnapshot?
    private var lastCapsuleState: CapsulePanelState?
    private var lastCapsuleVisibleFrame: NSRect?
    private var lastBulletinSnapshot: BulletinOverlaySnapshot?
    private var lastWindowTitles: [ShellWindowId: String] = [:]

    public init(
        bridge: SonoriBridge,
        activationPolicySink: ActivationPolicySink? = nil,
        installStatusItem: Bool = true,
        showWindowsOnScreen: Bool = true
    ) {
        self.bridge = bridge
        self.activationPolicySink = activationPolicySink ?? SystemActivationPolicySink()
        self.showWindowsOnScreen = showWindowsOnScreen
        self.menuBarPanel = MenuBarPanel(bridge: bridge)
        self.capsulePanel = CapsulePanel()
        self.bulletinPanel = BulletinPanel(bridge: bridge)
        self.statusController = SuzuStatusController(installInSystemStatusBar: installStatusItem) {
            bridge.send(.toggleMenuPanel)
        }
        super.init()
        statusController.menuActions = StatusBarMenuActions(
            onOpenLineup: { [weak self] in self?.openAndFocusShellWindow(.lineup) },
            onOpenSettings: { [weak self] in self?.openAndFocusShellWindow(.settings) },
            onOpenAbout: { [weak self] in self?.openSettingsAbout() },
            onToggleQuiet: { [weak self] in self?.menuBarPanel.triggerQuietToggle() },
            onDismissPanel: { [weak self] in self?.dismissMenuPanelIfOpen() },
            onQuit: { [weak self] in self?.menuBarPanel.triggerQuit() }
        )
        menuBarPanel.onRequestOpenShellWindow = { [weak self] kind in
            self?.openAndFocusShellWindow(kind)
        }
        menuBarPanel.onRequestNavigate = { [weak self] kind, intent in
            self?.openWindowAndFocus(kind) {
                bridge.send(intent)
            }
        }
        menuBarPanel.statusBarWindowProvider = { [weak self] in
            self?.statusController.statusItem?.button?.window
        }
        capsulePanel.onDismissRequested = { [weak self] in
            guard let self else { return }
            self.bridge.send(.dismissCapsule(generation: self.capsulePanel.currentState.dismissalGeneration))
        }
        registerDefaultWorkbenchViews()

        snapshotObserverToken = bridge.observeSnapshots(emitInitial: true) { [weak self] snap in
            self?.reconcile(with: snap)
        }
    }

    public func mountShellWindowContentIfNeeded(for kind: ShellWindowId, into window: NSWindow) {
        guard !isTerminating, !unmountingShellWindows.contains(kind),
              !mountedShellWindows.contains(kind) else { return }
        let contentSize = window.contentRect(forFrameRect: window.frame).size
        let content = windowViewBuilders[kind]?(bridge) ?? NSView(frame: NSRect(origin: .zero, size: contentSize))
        content.widthAnchor.constraint(greaterThanOrEqualToConstant: kind.defaultContentSize.width).isActive = true
        content.heightAnchor.constraint(greaterThanOrEqualToConstant: kind.defaultContentSize.height).isActive = true
        window.contentView = content
        window.setContentSize(contentSize)
        mountedShellWindows.insert(kind)
    }

    public func unmountShellWindowContent(for kind: ShellWindowId, window: NSWindow) {
        // Detaching fields and sliders synchronously dispatches their last edits.
        // Keep this window out of nested visibility reconciliation until detached.
        guard unmountingShellWindows.insert(kind).inserted else { return }
        defer { unmountingShellWindows.remove(kind) }
        window.orderOut(nil)
        guard mountedShellWindows.remove(kind) != nil else { return }
        let contentSize = window.contentRect(forFrameRect: window.frame).size
        window.contentView = NSView(frame: NSRect(origin: .zero, size: contentSize))
    }

    public func registerDefaultWorkbenchViews() {
        registerWindowContent(for: .lineup) { LineupWallView(bridge: $0) }
        registerWindowContent(for: .settings) { ShellSettingsView(bridge: $0) }
        registerWindowContent(for: .onboarding) { OnboardingView(bridge: $0) }
    }

    public func registerWindowContent(
        for kind: ShellWindowId,
        builder: @escaping @MainActor (SonoriBridge) -> NSView
    ) {
        windowViewBuilders[kind] = builder
        if let existing = shellWindows[kind], mountedShellWindows.contains(kind) {
            existing.contentView = builder(bridge)
        }
    }

    public func applicationDidFinishLaunching(_ notification: Notification) {
        _ = installMainMenu(into: NSApplication.shared)
        bridge.startPolling(interval: 0.05)
        reconcile(with: bridge.snapshot)
    }

    public func applicationDidBecomeActive(_ notification: Notification) {
        bridge.refreshLoginItemState()
    }

    public func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        false
    }

    public func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        bridge.send(.applicationReopen(hasVisibleWindows: flag))
        return true
    }

    public func applicationWillTerminate(_ notification: Notification) {
        guard !isTerminating else { return }
        isTerminating = true
        for (kind, win) in shellWindows {
            unmountShellWindowContent(for: kind, window: win)
        }
        bridge.shutdown()
    }

    public func reconcile(with snapshot: WorkbenchSnapshot) {
        guard !isTerminating else { return }
        if (snapshot.relaunchRequested ?? false) && !didRequestRelaunchTermination {
            didRequestRelaunchTermination = true
            onRequestTerminate()
            return
        }

        checkUpdatesMenuItem?.isEnabled = snapshot.settings.about.update.eligibility.allowsNetworkCheck

        let hasShellWindow = snapshot.visibleWindows.contains(where: \.isShellWindow)
        let desiredPolicy: NSApplication.ActivationPolicy =
            (hasShellWindow || !snapshot.menuBar.showMenuBar || snapshot.activationPolicy == .regular)
            ? .regular
            : .accessory

        if lastAppliedPolicy != desiredPolicy {
            lastAppliedPolicy = desiredPolicy
            _ = activationPolicySink.setActivationPolicy(desiredPolicy)
        }

        if lastMenuBarSnapshot != snapshot.menuBar {
            lastMenuBarSnapshot = snapshot.menuBar
            statusController.update(with: snapshot.menuBar)
        }

        let menuPanelOpen = snapshot.menuBar.isPanelOpen || snapshot.visibleWindows.contains(.menuPanelPreview)
        menuBarPanel.isReconcilingVisibility = true
        defer { menuBarPanel.isReconcilingVisibility = false }

        let statusScreenFrame = statusController.statusItem?.button?.window?.screen?.visibleFrame ?? NSScreen.main?.visibleFrame

        reconcileShellWindows(snapshot: snapshot, menuPanelOpen: menuPanelOpen)
        reconcileOverlayPanels(snapshot: snapshot, menuPanelOpen: menuPanelOpen, statusScreenFrame: statusScreenFrame)
        bridge.drainAndPublishMobileBroadcastsIfEnabled()
    }

    private func reconcileShellWindows(snapshot: WorkbenchSnapshot, menuPanelOpen: Bool) {
        var focusedWindow: ShellWindowId?
        for kind in [ShellWindowId.lineup, .settings, .onboarding] {
            guard !unmountingShellWindows.contains(kind) else { continue }
            let shouldBeVisible = snapshot.visibleWindows.contains(kind)
            if shouldBeVisible {
                let win = ensureShellWindow(for: kind)
                mountShellWindowContentIfNeeded(for: kind, into: win)
                let title = windowTitle(for: kind, in: snapshot)
                if lastWindowTitles[kind] != title {
                    lastWindowTitles[kind] = title
                    win.title = title
                }
                let wasVisible = previouslyVisibleShellWindows.contains(kind)
                let keyTransitionedToKind = (snapshot.keyWindow == kind) && (previousKeyWindow != kind)
                if showWindowsOnScreen {
                    if !menuPanelOpen && snapshot.keyWindow == kind && (!wasVisible || keyTransitionedToKind) {
                        win.makeKeyAndOrderFront(nil)
                        focusedWindow = kind
                    } else if !wasVisible {
                        win.orderFront(nil)
                    }
                }
            } else if let win = shellWindows[kind] {
                unmountShellWindowContent(for: kind, window: win)
            }
        }
        previouslyVisibleShellWindows = Set(snapshot.visibleWindows.filter(\.isShellWindow))
        previousKeyWindow = snapshot.keyWindow
        lastFocusedWindowDuringReconcile = focusedWindow
        if showWindowsOnScreen && focusedWindow != nil {
            NSApplication.shared.activate(ignoringOtherApps: true)
        }
    }

    private func reconcileOverlayPanels(
        snapshot: WorkbenchSnapshot,
        menuPanelOpen: Bool,
        statusScreenFrame: NSRect?
    ) {
        if menuPanelOpen {
            menuBarPanel.applyIfNeededBeforePresent(snapshot: snapshot, visibleFrame: statusScreenFrame)
            if showWindowsOnScreen {
                positionMenuBarPanel(in: statusScreenFrame)
                menuBarPanel.presentOverlay(makeKeyPanel: true)
                menuBarPanel.setTransientMonitoringActive(true)
            }
        } else {
            menuBarPanel.setTransientMonitoringActive(false)
            menuBarPanel.orderOut(nil)
        }

        let capsuleFrame = NSScreen.main?.visibleFrame
        if lastCapsuleState != snapshot.capsule || (snapshot.capsule.isVisible && lastCapsuleVisibleFrame != capsuleFrame) {
            lastCapsuleState = snapshot.capsule
            lastCapsuleVisibleFrame = capsuleFrame
            capsulePanel.apply(
                state: snapshot.capsule,
                visibleFrame: capsuleFrame,
                showOnScreen: showWindowsOnScreen
            )
        }
        if lastBulletinSnapshot != snapshot.bulletin {
            lastBulletinSnapshot = snapshot.bulletin
            bulletinPanel.apply(
                snapshot: snapshot.bulletin,
                showOnScreen: showWindowsOnScreen
            )
        }
    }

    @discardableResult
    public func ensureShellWindow(for kind: ShellWindowId) -> NSWindow {
        if let existing = shellWindows[kind] {
            return existing
        }
        let size = kind.defaultContentSize
        var styleMask: NSWindow.StyleMask = [.titled, .closable, .miniaturizable]
        if kind.allowsZoom {
            styleMask.insert(.resizable)
        }
        let window = NSWindow(
            contentRect: NSRect(origin: .zero, size: size),
            styleMask: styleMask,
            backing: .buffered,
            defer: false
        )
        window.title = kind.defaultWindowTitle
        window.setContentSize(size)
        window.contentMinSize = size
        window.standardWindowButton(.zoomButton)?.isEnabled = kind.allowsZoom
        window.isReleasedWhenClosed = false
        window.delegate = self
        window.setAccessibilityIdentifier(kind.axIdentifier)
        window.center()
        shellWindows[kind] = window
        return window
    }

    public func windowDidBecomeKey(_ notification: Notification) {
        guard let window = notification.object as? NSWindow,
              let (kind, _) = shellWindows.first(where: { $0.value === window }),
              bridge.snapshot.keyWindow != kind
        else { return }
        bridge.send(.windowBecameKey(kind))
    }

    public func windowShouldClose(_ sender: NSWindow) -> Bool {
        if let (kind, _) = shellWindows.first(where: { $0.value === sender }) {
            unmountShellWindowContent(for: kind, window: sender)
            bridge.send(.closeWindow(kind))
            return false
        }
        return true
    }

    private func windowTitle(for kind: ShellWindowId, in snapshot: WorkbenchSnapshot) -> String {
        switch kind {
        case .lineup: return snapshot.lineupWall.windowTitle
        case .settings: return snapshot.settings.windowTitle
        case .onboarding: return snapshot.onboarding.windowTitle
        case .menuPanelPreview: return "VibeBuddy"
        }
    }

    private func positionMenuBarPanel(in visibleFrame: NSRect? = nil) {
        let screenFrame = visibleFrame ?? statusController.statusItem?.button?.window?.screen?.visibleFrame ?? NSScreen.main?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let bounds = screenFrame.insetBy(dx: 8, dy: 8)
        let rawOrigin: NSPoint
        if let btn = statusController.statusItem?.button, let btnWin = btn.window {
            let btnRect = btnWin.convertToScreen(btn.convert(btn.bounds, to: nil))
            rawOrigin = NSPoint(x: btnRect.midX - MenuBarPanel.panelWidth * 0.5, y: btnRect.minY - menuBarPanel.frame.height - 6)
        } else {
            rawOrigin = NSPoint(x: bounds.maxX - MenuBarPanel.panelWidth, y: bounds.maxY - menuBarPanel.frame.height)
        }
        let clampedX = min(max(rawOrigin.x, bounds.minX), max(bounds.minX, bounds.maxX - MenuBarPanel.panelWidth))
        let clampedY = min(max(rawOrigin.y, bounds.minY), max(bounds.minY, bounds.maxY - menuBarPanel.frame.height))
        menuBarPanel.setFrameOrigin(NSPoint(x: clampedX, y: clampedY))
    }

    public func openAndFocusShellWindow(_ kind: ShellWindowId) {
        openWindowAndFocus(kind) {
            bridge.send(.openWindow(kind))
        }
    }

    public func openWindowAndFocus(_ kind: ShellWindowId, dispatch: () -> Void) {
        guard !isTerminating, !unmountingShellWindows.contains(kind) else { return }
        dismissMenuPanelIfOpen()
        lastFocusedWindowDuringReconcile = nil
        dispatch()
        let win = ensureShellWindow(for: kind)
        mountShellWindowContentIfNeeded(for: kind, into: win)
        if showWindowsOnScreen && lastFocusedWindowDuringReconcile != kind {
            win.makeKeyAndOrderFront(nil)
            NSApplication.shared.activate(ignoringOtherApps: true)
        }
    }

    private func dismissMenuPanelIfOpen() {
        if bridge.snapshot.menuBar.isPanelOpen || bridge.snapshot.visibleWindows.contains(.menuPanelPreview) {
            bridge.send(.closeWindow(.menuPanelPreview))
        }
    }

    public func openSettingsAbout() {
        openWindowAndFocus(.settings) {
            bridge.send(.openSettingsTo(tab: .about, platformId: nil))
        }
    }

    public func checkForUpdatesFromMenu() {
        handleMenuCheckUpdates(nil)
    }

    @objc internal func handleMenuAbout(_ sender: Any?) { openSettingsAbout() }

    @objc internal func handleMenuCheckUpdates(_ sender: Any?) {
        openWindowAndFocus(.settings) {
            bridge.send(.openSettingsTo(tab: .about, platformId: nil))
            bridge.send(.checkForUpdates)
        }
    }
}
