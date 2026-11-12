import AppKit
import Combine
import Darwin
import SwiftUI

@MainActor
public protocol ActivationPolicySink {
    @discardableResult
    func setActivationPolicy(_ policy: NSApplication.ActivationPolicy) -> Bool
}

@MainActor
public final class SystemActivationPolicySink: ActivationPolicySink {
    public init() {}
    @discardableResult
    public func setActivationPolicy(_ policy: NSApplication.ActivationPolicy) -> Bool {
        NSApplication.shared.setActivationPolicy(policy)
    }
}

@MainActor
public final class RecordingActivationPolicySink: ActivationPolicySink {
    public private(set) var appliedPolicies: [NSApplication.ActivationPolicy] = []
    public init() {}
    @discardableResult
    public func setActivationPolicy(_ policy: NSApplication.ActivationPolicy) -> Bool {
        appliedPolicies.append(policy)
        return true
    }
    public var currentPolicy: NSApplication.ActivationPolicy? { appliedPolicies.last }
}

public struct SonoriLaunchConfig: Equatable, Sendable {
    public let rawArgs: [String]
    public let versionJsonOnly: Bool
    public let uiSmokeTest: Bool
    public let isPreview: Bool
    public let qaLifetimeSeconds: UInt64?
    public let holdFullQaLifetime: Bool

    public init(
        arguments: [String] = Array(CommandLine.arguments.dropFirst()),
        environment: [String: String] = ProcessInfo.processInfo.environment
    ) {
        self.rawArgs = arguments
        self.versionJsonOnly = arguments.contains("--version-json")
        self.uiSmokeTest = arguments.contains("--ui-smoke-test")
        self.isPreview = arguments.contains("--lineup-preview")
            || arguments.contains("--onboarding-preview")
            || arguments.contains("--hook-preview")
        self.holdFullQaLifetime = environment["SONORI_QA_HOLD_FULL"] != nil

        var parsedLifetime: UInt64?
        var idx = 0
        while idx < arguments.count {
            let arg = arguments[idx]
            if arg == "--qa-lifetime-seconds", idx + 1 < arguments.count {
                parsedLifetime = UInt64(arguments[idx + 1])
                idx += 1
            } else if let raw = arg.split(separator: "=", maxSplits: 1).last,
                      arg.hasPrefix("--qa-lifetime-seconds=") {
                parsedLifetime = UInt64(raw)
            }
            idx += 1
        }
        self.qaLifetimeSeconds = parsedLifetime
    }

    public var holdDurationSeconds: UInt64? {
        if let secs = qaLifetimeSeconds {
            return secs == 0 ? nil : secs
        }
        return isPreview ? 1800 : nil
    }

    public var shouldRunResidentLoop: Bool {
        if versionJsonOnly { return false }
        if uiSmokeTest { return holdDurationSeconds != nil }
        return true
    }

    public var effectiveExitDelaySeconds: Double? {
        guard let nominal = holdDurationSeconds else { return nil }
        if uiSmokeTest && nominal == 1800 && !holdFullQaLifetime {
            return 3.5
        }
        return Double(nominal)
    }

    public func toCliJsonString() throws -> String {
        var effectiveArgs = rawArgs
        if versionJsonOnly && !effectiveArgs.contains("--hook-preview") && !effectiveArgs.contains("--ui-smoke-test") {
            effectiveArgs.append("--hook-preview")
        }
        let payload: [String: Any] = ["args": effectiveArgs]
        let data = try JSONSerialization.data(withJSONObject: payload, options: [.sortedKeys])
        return String(decoding: data, as: UTF8.self)
    }
}

private nonisolated(unsafe) var sonoriTerminationFlag: sig_atomic_t = 0

private func sonoriSignalTrap(_ signalNumber: Int32) {
    sonoriTerminationFlag = signalNumber
}

@MainActor
public final class SonoriProcessLifecycle {
    private let config: SonoriLaunchConfig
    private let bridge: SonoriBridge
    private let parentPid: pid_t
    private var signalPollTimer: DispatchSourceTimer?
    private var qaLifetimeTimer: DispatchSourceTimer?
    private var orphanWatchdogTimer: DispatchSourceTimer?

    public static nonisolated func installEarlySignalTrap() {
        sonoriTerminationFlag = 0
        signal(SIGTERM, sonoriSignalTrap)
        signal(SIGINT, sonoriSignalTrap)
    }

    public static nonisolated var isTerminationRequested: Bool {
        sonoriTerminationFlag != 0
    }

    public init(config: SonoriLaunchConfig, bridge: SonoriBridge) {
        self.config = config
        self.bridge = bridge
        self.parentPid = getppid()
    }

    public func start() {
        ProcessInfo.processInfo.disableSuddenTermination()
        if Self.isTerminationRequested {
            shutdownAndExit(code: 0)
        }

        let sigPoll = DispatchSource.makeTimerSource(queue: .main)
        sigPoll.schedule(deadline: .now() + 0.02, repeating: 0.02)
        sigPoll.setEventHandler { [weak self] in
            if Self.isTerminationRequested { self?.shutdownAndExit(code: 0) }
        }
        sigPoll.resume()
        signalPollTimer = sigPoll

        if let delay = config.effectiveExitDelaySeconds {
            let timer = DispatchSource.makeTimerSource(queue: .main)
            timer.schedule(deadline: .now() + delay)
            timer.setEventHandler { [weak self] in self?.shutdownAndExit(code: 0) }
            timer.resume()
            qaLifetimeTimer = timer
        }

        let watchdog = DispatchSource.makeTimerSource(queue: .main)
        watchdog.schedule(deadline: .now() + 1.0, repeating: 1.0)
        watchdog.setEventHandler { [weak self] in
            if let self, self.parentPid > 1, getppid() != self.parentPid { self.shutdownAndExit(code: 0) }
        }
        watchdog.resume()
        orphanWatchdogTimer = watchdog
    }

    public func stop() {
        signalPollTimer?.cancel(); signalPollTimer = nil
        qaLifetimeTimer?.cancel(); qaLifetimeTimer = nil
        orphanWatchdogTimer?.cancel(); orphanWatchdogTimer = nil
    }

    public func shutdownAndExit(code: Int32 = 0) {
        stop()
        bridge.shutdown()
        exit(code)
    }
}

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

        bridge.$snapshot
            .sink { [weak self] snap in
                self?.reconcile(with: snap)
            }
            .store(in: &cancellables)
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
        if let existing = shellWindows[kind] {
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
        bridge.shutdown()
    }

    public func reconcile(with snapshot: WorkbenchSnapshot) {
        let hasShellWindow = snapshot.visibleWindows.contains(where: \.isShellWindow)
        let desiredPolicy: NSApplication.ActivationPolicy =
            (hasShellWindow || !snapshot.menuBar.showMenuBar || snapshot.activationPolicy == .regular)
            ? .regular
            : .accessory

        if lastAppliedPolicy != desiredPolicy {
            lastAppliedPolicy = desiredPolicy
            _ = activationPolicySink.setActivationPolicy(desiredPolicy)
        }

        statusController.update(with: snapshot.menuBar)

        let menuPanelOpen = snapshot.menuBar.isPanelOpen || snapshot.visibleWindows.contains(.menuPanelPreview)
        menuBarPanel.isReconcilingVisibility = true
        defer { menuBarPanel.isReconcilingVisibility = false }

        let statusScreenFrame = statusController.statusItem?.button?.window?.screen?.visibleFrame ?? NSScreen.main?.visibleFrame

        var openedOrFocusedShellWindow = false
        for kind in [ShellWindowId.lineup, .settings, .onboarding] {
            let shouldBeVisible = snapshot.visibleWindows.contains(kind)
            if shouldBeVisible {
                let win = ensureShellWindow(for: kind)
                win.title = windowTitle(for: kind, in: snapshot)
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
            }
        }
        previouslyVisibleShellWindows = Set(snapshot.visibleWindows.filter(\.isShellWindow))
        previousKeyWindow = snapshot.keyWindow
        if showWindowsOnScreen && openedOrFocusedShellWindow {
            NSApplication.shared.activate(ignoringOtherApps: true)
        }

        if menuPanelOpen {
            if showWindowsOnScreen {
                menuBarPanel.apply(snapshot: snapshot, visibleFrame: statusScreenFrame)
                positionMenuBarPanel(in: statusScreenFrame)
                menuBarPanel.presentOverlay(makeKeyPanel: true)
                menuBarPanel.setTransientMonitoringActive(true)
            }
        } else {
            menuBarPanel.setTransientMonitoringActive(false)
            menuBarPanel.orderOut(nil)
        }

        capsulePanel.apply(
            state: snapshot.capsule,
            visibleFrame: NSScreen.main?.visibleFrame,
            showOnScreen: showWindowsOnScreen
        )
        bulletinPanel.apply(
            snapshot: snapshot.bulletin,
            showOnScreen: showWindowsOnScreen
        )
    }

    @discardableResult
    public func ensureShellWindow(for kind: ShellWindowId) -> NSWindow {
        if let existing = shellWindows[kind] {
            return existing
        }
        let size = kind.defaultContentSize
        let window = NSWindow(
            contentRect: NSRect(origin: .zero, size: size),
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered,
            defer: false
        )
        window.title = kind.defaultWindowTitle
        window.setContentSize(size)
        window.isReleasedWhenClosed = false
        window.delegate = self
        window.setAccessibilityIdentifier(kind.axIdentifier)
        if let builder = windowViewBuilders[kind] {
            window.contentView = builder(bridge)
        } else {
            window.contentView = NSHostingView(rootView: EmptyView())
        }
        window.center()
        shellWindows[kind] = window
        return window
    }

    public func windowShouldClose(_ sender: NSWindow) -> Bool {
        if let (kind, _) = shellWindows.first(where: { $0.value === sender }) {
            sender.orderOut(nil)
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
        if showWindowsOnScreen {
            let win = ensureShellWindow(for: kind)
            win.makeKeyAndOrderFront(nil)
            NSApplication.shared.activate(ignoringOtherApps: true)
        }
    }

    private func dismissMenuPanelIfOpen() {
        if bridge.snapshot.menuBar.isPanelOpen || bridge.snapshot.visibleWindows.contains(.menuPanelPreview) {
            bridge.send(.closeWindow(.menuPanelPreview))
        }
    }

    @objc private func handleShortcutLineupToggle(_ sender: Any?) { bridge.send(.triggerShortcut(.lineupToggle)) }
    @objc private func handleShortcutSettingsOpen(_ sender: Any?) { bridge.send(.triggerShortcut(.settingsOpen)) }
    @objc private func handleShortcutSearch(_ sender: Any?) { bridge.send(.triggerShortcut(.search)) }
    @objc private func handleShortcutPlaybackTogglePause(_ sender: Any?) { bridge.send(.triggerShortcut(.playbackTogglePause)) }
    @objc private func handleShortcutPlaybackSkip(_ sender: Any?) { bridge.send(.triggerShortcut(.playbackSkip)) }
    @objc private func handleShortcutPlaybackQuiet(_ sender: Any?) { bridge.send(.triggerShortcut(.playbackQuiet)) }
}
