import AppKit
import Combine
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

    public var currentPolicy: NSApplication.ActivationPolicy? {
        appliedPolicies.last
    }
}

@MainActor
public final class AppDelegate: NSObject, NSApplicationDelegate, NSWindowDelegate {
    public let bridge: SonoriBridge
    public let statusController: SuzuStatusController
    public let menuBarPanel: MenuBarPanel
    public let capsulePanel: CapsulePanel
    public let activationPolicySink: ActivationPolicySink
    public let showWindowsOnScreen: Bool

    public private(set) var shellWindows: [ShellWindowId: NSWindow] = [:]
    public private(set) var lastAppliedPolicy: NSApplication.ActivationPolicy?
    public private(set) var installedMenu: NSMenu?

    private var cancellables: Set<AnyCancellable> = []
    private var windowViewBuilders: [ShellWindowId: @MainActor (SonoriBridge) -> NSView] = [:]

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
        self.statusController = SuzuStatusController(installInSystemStatusBar: installStatusItem) {
            bridge.send(.toggleMenuPanel)
        }
        super.init()

        bridge.$snapshot
            .sink { [weak self] snap in
                self?.reconcile(with: snap)
            }
            .store(in: &cancellables)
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
        bridge.stopPolling()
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

        for kind in [ShellWindowId.lineup, .settings, .onboarding] {
            let shouldBeVisible = snapshot.visibleWindows.contains(kind)
            if shouldBeVisible {
                let win = ensureShellWindow(for: kind)
                win.title = windowTitle(for: kind, in: snapshot)
                if showWindowsOnScreen {
                    if snapshot.keyWindow == kind {
                        win.makeKeyAndOrderFront(nil)
                    } else {
                        win.orderFront(nil)
                    }
                }
            } else if let win = shellWindows[kind] {
                win.orderOut(nil)
            }
        }

        if snapshot.menuBar.isPanelOpen || snapshot.visibleWindows.contains(.menuPanelPreview) {
            if showWindowsOnScreen {
                positionMenuBarPanel()
                menuBarPanel.makeKeyAndOrderFront(nil)
            }
        } else {
            menuBarPanel.orderOut(nil)
        }

        capsulePanel.apply(
            state: snapshot.capsule,
            visibleFrame: NSScreen.main?.visibleFrame,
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

    private func makeShortcutItem(
        title: String,
        key: String,
        modifiers: NSEvent.ModifierFlags,
        action: Selector
    ) -> NSMenuItem {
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

    private func positionMenuBarPanel() {
        if let buttonWindow = statusController.statusItem?.button?.window {
            let btnFrame = buttonWindow.frame
            let x = btnFrame.midX - MenuBarPanel.panelWidth * 0.5
            let y = btnFrame.minY - menuBarPanel.frame.height - 6
            menuBarPanel.setFrameOrigin(NSPoint(x: x, y: y))
        } else if let screenFrame = NSScreen.main?.visibleFrame {
            let x = screenFrame.maxX - MenuBarPanel.panelWidth - 16
            let y = screenFrame.maxY - menuBarPanel.frame.height - 8
            menuBarPanel.setFrameOrigin(NSPoint(x: x, y: y))
        }
    }

    @objc private func handleShortcutLineupToggle(_ sender: Any?) { bridge.send(.triggerShortcut(.lineupToggle)) }
    @objc private func handleShortcutSettingsOpen(_ sender: Any?) { bridge.send(.triggerShortcut(.settingsOpen)) }
    @objc private func handleShortcutSearch(_ sender: Any?) { bridge.send(.triggerShortcut(.search)) }
    @objc private func handleShortcutPlaybackTogglePause(_ sender: Any?) { bridge.send(.triggerShortcut(.playbackTogglePause)) }
    @objc private func handleShortcutPlaybackSkip(_ sender: Any?) { bridge.send(.triggerShortcut(.playbackSkip)) }
    @objc private func handleShortcutPlaybackQuiet(_ sender: Any?) { bridge.send(.triggerShortcut(.playbackQuiet)) }
}
