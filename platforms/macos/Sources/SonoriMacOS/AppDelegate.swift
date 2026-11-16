import AppKit
import Combine
import Darwin
import SwiftUI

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
    public private(set) var installedMenu: NSMenu?

    private var cancellables: Set<AnyCancellable> = []
    private var windowViewBuilders: [ShellWindowId: @MainActor (SonoriBridge) -> NSView] = [:]
    private var previouslyVisibleShellWindows: Set<ShellWindowId> = []
    private var previousKeyWindow: ShellWindowId?
    private var didRequestRelaunchTermination: Bool = false
    private var lastMenuBarSnapshot: MenuBarSnapshot?
    private var lastCapsuleState: CapsulePanelState?
    private var lastCapsuleVisibleFrame: NSRect?
    private var lastBulletinSnapshot: BulletinOverlaySnapshot?
    private var lastWindowTitles: [ShellWindowId: String] = [:]
    public private(set) var mountedShellWindows: Set<ShellWindowId> = []
    public var onRequestTerminate: @MainActor () -> Void = { NSApplication.shared.terminate(nil) }
    private weak var checkUpdatesMenuItem: NSMenuItem?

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
            onToggleQuiet: { [weak self] in
                self?.menuBarPanel.triggerQuietToggle()
            },
            onDismissPanel: { [weak self] in
                self?.dismissMenuPanelIfOpen()
            },
            onQuit: { [weak self] in
                self?.menuBarPanel.triggerQuit()
            }
        )
        menuBarPanel.onRequestOpenShellWindow = { [weak self] kind in self?.openAndFocusShellWindow(kind) }
        menuBarPanel.statusBarWindowProvider = { [weak self] in self?.statusController.statusItem?.button?.window }
        capsulePanel.onDismissRequested = { [weak self] in
            guard let self else { return }
            self.bridge.send(.dismissCapsule(generation: self.capsulePanel.currentState.dismissalGeneration))
        }
        registerDefaultWorkbenchViews()

        bridge.snapshotPublisher
            .sink { [weak self] snap in
                self?.reconcile(with: snap)
            }
            .store(in: &cancellables)
    }

    public func mountShellWindowContentIfNeeded(for kind: ShellWindowId, into window: NSWindow) {
        guard !mountedShellWindows.contains(kind) else { return }
        let contentSize = window.contentRect(forFrameRect: window.frame).size
        window.contentView = windowViewBuilders[kind]?(bridge) ?? NSView(frame: NSRect(origin: .zero, size: contentSize))
        window.setContentSize(contentSize)
        mountedShellWindows.insert(kind)
    }

    public func unmountShellWindowContent(for kind: ShellWindowId, window: NSWindow) {
        guard mountedShellWindows.remove(kind) != nil else { return }
        let contentSize = window.contentRect(forFrameRect: window.frame).size
        window.contentView = NSView(frame: NSRect(origin: .zero, size: contentSize))
    }

    public func registerDefaultWorkbenchViews() {
        registerWindowContent(for: .lineup) { NSHostingView(rootView: LineupWallView(bridge: $0)) }
        registerWindowContent(for: .settings) { NSHostingView(rootView: ShellSettingsView(bridge: $0)) }
        registerWindowContent(for: .onboarding) { NSHostingView(rootView: OnboardingView(bridge: $0)) }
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

    public func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        false
    }

    public func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        bridge.send(.applicationReopen(hasVisibleWindows: flag))
        return true
    }

    public func applicationWillTerminate(_ notification: Notification) {
        for (kind, win) in shellWindows {
            win.orderOut(nil)
            unmountShellWindowContent(for: kind, window: win)
        }
        bridge.shutdown()
    }

    public func reconcile(with snapshot: WorkbenchSnapshot) {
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

        var openedOrFocusedShellWindow = false
        for kind in [ShellWindowId.lineup, .settings, .onboarding] {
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
                        openedOrFocusedShellWindow = true
                    } else if !wasVisible {
                        win.orderFront(nil)
                    }
                }
            } else if let win = shellWindows[kind] {
                win.orderOut(nil)
                unmountShellWindowContent(for: kind, window: win)
            }
        }
        previouslyVisibleShellWindows = Set(snapshot.visibleWindows.filter(\.isShellWindow))
        previousKeyWindow = snapshot.keyWindow
        if showWindowsOnScreen && openedOrFocusedShellWindow {
            NSApplication.shared.activate(ignoringOtherApps: true)
        }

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
        window.standardWindowButton(.zoomButton)?.isEnabled = kind.allowsZoom
        window.isReleasedWhenClosed = false
        window.delegate = self
        window.setAccessibilityIdentifier(kind.axIdentifier)
        window.center()
        shellWindows[kind] = window
        return window
    }

    public func windowShouldClose(_ sender: NSWindow) -> Bool {
        if let (kind, _) = shellWindows.first(where: { $0.value === sender }) {
            sender.orderOut(nil)
            unmountShellWindowContent(for: kind, window: sender)
            bridge.send(.closeWindow(kind))
            return false
        }
        return true
    }

    @discardableResult
    public func installMainMenu(into app: NSApplication? = nil) -> NSMenu {
        let mainMenu = NSMenu(title: "MainMenu")

        let appItem = NSMenuItem(title: "Sonori", action: nil, keyEquivalent: "")
        let appMenu = NSMenu(title: "Sonori")
        let aboutItem = NSMenuItem(title: "关于 Sonori", action: #selector(handleMenuAbout(_:)), keyEquivalent: "")
        aboutItem.identifier = NSUserInterfaceItemIdentifier("sonori.mainMenu.about")
        aboutItem.target = self
        appMenu.addItem(aboutItem)
        let checkItem = NSMenuItem(title: "检查更新…", action: #selector(handleMenuCheckUpdates(_:)), keyEquivalent: "")
        checkItem.identifier = NSUserInterfaceItemIdentifier("sonori.mainMenu.checkUpdates")
        checkItem.target = self
        checkUpdatesMenuItem = checkItem
        appMenu.addItem(checkItem)
        appMenu.addItem(.separator())
        appMenu.addItem(makeShortcutItem(title: "设置…", key: ",", modifiers: [.command], action: #selector(handleShortcutSettingsOpen(_:))))
        appMenu.addItem(.separator())
        let quitItem = NSMenuItem(title: "退出 Sonori", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        quitItem.keyEquivalentModifierMask = [.command]
        appMenu.addItem(quitItem)
        appItem.submenu = appMenu
        mainMenu.addItem(appItem)

        let viewItem = NSMenuItem(title: "视图", action: nil, keyEquivalent: "")
        let viewMenu = NSMenu(title: "视图")
        viewMenu.addItem(makeShortcutItem(title: "阵容", key: "l", modifiers: [.command], action: #selector(handleShortcutLineupToggle(_:))))
        viewMenu.addItem(makeShortcutItem(title: "搜索说话者", key: "f", modifiers: [.command], action: #selector(handleShortcutSearch(_:))))
        viewItem.submenu = viewMenu
        mainMenu.addItem(viewItem)

        let playbackItem = NSMenuItem(title: "播放", action: nil, keyEquivalent: "")
        let playbackMenu = NSMenu(title: "播放")
        playbackMenu.addItem(makeShortcutItem(title: "暂停 / 继续", key: " ", modifiers: [.command, .shift], action: #selector(handleShortcutPlaybackTogglePause(_:))))
        let rightArrow = String(UnicodeScalar(NSRightArrowFunctionKey)!)
        playbackMenu.addItem(makeShortcutItem(title: "跳过当前播报", key: rightArrow, modifiers: [.command, .shift], action: #selector(handleShortcutPlaybackSkip(_:))))
        playbackMenu.addItem(makeShortcutItem(title: "勿扰模式", key: "d", modifiers: [.command, .shift], action: #selector(handleShortcutPlaybackQuiet(_:))))
        playbackItem.submenu = playbackMenu
        mainMenu.addItem(playbackItem)

        installedMenu = mainMenu
        app?.mainMenu = mainMenu
        return mainMenu
    }

    public func invokeShortcutMenuItem(for shortcut: ShellShortcut) -> Bool {
        let menu = installedMenu ?? installMainMenu()
        let action: Selector = switch shortcut {
        case .lineupToggle: #selector(handleShortcutLineupToggle(_:))
        case .settingsOpen: #selector(handleShortcutSettingsOpen(_:))
        case .search: #selector(handleShortcutSearch(_:))
        case .playbackTogglePause: #selector(handleShortcutPlaybackTogglePause(_:))
        case .playbackSkip: #selector(handleShortcutPlaybackSkip(_:))
        case .playbackQuiet: #selector(handleShortcutPlaybackQuiet(_:))
        }
        for top in menu.items {
            if let sub = top.submenu,
               let item = sub.items.first(where: { $0.action == action }) {
                _ = perform(action, with: item)
                return true
            }
        }
        return false
    }

    private func makeShortcutItem(title: String, key: String, modifiers: NSEvent.ModifierFlags, action: Selector) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: action, keyEquivalent: key)
        item.keyEquivalentModifierMask = modifiers
        item.target = self
        return item
    }

    private func windowTitle(for kind: ShellWindowId, in snapshot: WorkbenchSnapshot) -> String {
        switch kind {
        case .lineup: return snapshot.lineupWall.windowTitle
        case .settings: return snapshot.settings.windowTitle
        case .onboarding: return snapshot.onboarding.windowTitle
        case .menuPanelPreview: return "Sonori"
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
        dismissMenuPanelIfOpen()
        bridge.send(.openWindow(kind))
        let win = ensureShellWindow(for: kind)
        mountShellWindowContentIfNeeded(for: kind, into: win)
        if showWindowsOnScreen {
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
        bridge.send(.selectSettingsPanel(.about))
        bridge.send(.selectSettingsTab(.about))
        openAndFocusShellWindow(.settings)
    }

    public func checkForUpdatesFromMenu() {
        handleMenuCheckUpdates(nil)
    }

    @objc private func handleMenuAbout(_ sender: Any?) { openSettingsAbout() }
    @objc private func handleMenuCheckUpdates(_ sender: Any?) {
        bridge.send(.selectSettingsPanel(.about))
        bridge.send(.selectSettingsTab(.about))
        openAndFocusShellWindow(.settings)
        bridge.send(.checkForUpdates)
    }

    @objc private func handleShortcutLineupToggle(_ sender: Any?) { bridge.send(.triggerShortcut(.lineupToggle)) }
    @objc private func handleShortcutSettingsOpen(_ sender: Any?) { bridge.send(.triggerShortcut(.settingsOpen)) }
    @objc private func handleShortcutSearch(_ sender: Any?) { bridge.send(.triggerShortcut(.search)) }
    @objc private func handleShortcutPlaybackTogglePause(_ sender: Any?) { bridge.send(.triggerShortcut(.playbackTogglePause)) }
    @objc private func handleShortcutPlaybackSkip(_ sender: Any?) { bridge.send(.triggerShortcut(.playbackSkip)) }
    @objc private func handleShortcutPlaybackQuiet(_ sender: Any?) { bridge.send(.triggerShortcut(.playbackQuiet)) }
}
