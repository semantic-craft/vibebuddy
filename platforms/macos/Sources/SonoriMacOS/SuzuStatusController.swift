import AppKit
import Foundation

public struct StatusBarMenuActions {
    public var onOpenLineup: @MainActor () -> Void
    public var onOpenSettings: @MainActor () -> Void
    public var onOpenAbout: @MainActor () -> Void
    public var onToggleQuiet: @MainActor () -> Void
    public var onDismissPanel: @MainActor () -> Void
    public var onQuit: @MainActor () -> Void

    public init(
        onOpenLineup: @escaping @MainActor () -> Void = {},
        onOpenSettings: @escaping @MainActor () -> Void = {},
        onOpenAbout: @escaping @MainActor () -> Void = {},
        onToggleQuiet: @escaping @MainActor () -> Void = {},
        onDismissPanel: @escaping @MainActor () -> Void = {},
        onQuit: @escaping @MainActor () -> Void = {}
    ) {
        self.onOpenLineup = onOpenLineup
        self.onOpenSettings = onOpenSettings
        self.onOpenAbout = onOpenAbout
        self.onToggleQuiet = onToggleQuiet
        self.onDismissPanel = onDismissPanel
        self.onQuit = onQuit
    }
}

@MainActor
public final class SuzuStatusController: NSObject {
    public let isQaInstance: Bool
    public var menuActions: StatusBarMenuActions
    public private(set) var statusItem: NSStatusItem?
    public private(set) var lastState: SuzuBellState = .quiet
    public private(set) var lastPendingCount: Int = 0
    public private(set) var lastIsQuietActive: Bool = false
    public private(set) var lastAccessibilityIdentifier: String = "menuIcon"
    public private(set) var lastAccessibilityLabel: String = "VibeBuddy"
    public private(set) var lastAccessibilityValue: String = "安静待命"
    public private(set) var lastRenderedTitle: String = ""
    public private(set) var lastPresentedContextMenu: NSMenu?

    private let installInSystemStatusBar: Bool
    private let onActivate: @MainActor () -> Void

    public init(
        installInSystemStatusBar: Bool = true,
        isQaInstance: Bool = Bundle.main.bundleIdentifier == "com.vibebuddy.mac.qa",
        menuActions: StatusBarMenuActions = StatusBarMenuActions(),
        onActivate: @escaping @MainActor () -> Void
    ) {
        self.installInSystemStatusBar = installInSystemStatusBar
        self.isQaInstance = isQaInstance
        self.menuActions = menuActions
        self.onActivate = onActivate
        self.lastAccessibilityLabel = isQaInstance ? "VibeBuddy QA" : "VibeBuddy"
        super.init()
        if installInSystemStatusBar {
            ensureStatusItem()
        }
    }

    public static func isContextClick(_ event: NSEvent?) -> Bool {
        guard let event else { return false }
        switch event.type {
        case .rightMouseDown, .rightMouseUp:
            return true
        case .leftMouseDown, .leftMouseUp:
            return event.modifierFlags.contains(.control)
        default:
            return false
        }
    }

    public func buildContextMenu() -> NSMenu {
        let menu = NSMenu(title: isQaInstance ? "VibeBuddy QA" : "VibeBuddy")
        menu.autoenablesItems = false
        menu.addItem(
            makeMenuItem(
                title: "打开阵容…",
                key: "l",
                modifiers: [.command],
                identifier: "sonori.statusMenu.lineup",
                action: #selector(handleContextMenuOpenLineup(_:))
            )
        )
        menu.addItem(
            makeMenuItem(
                title: "设置…",
                key: ",",
                modifiers: [.command],
                identifier: "sonori.statusMenu.settings",
                action: #selector(handleContextMenuOpenSettings(_:))
            )
        )
        menu.addItem(
            makeMenuItem(
                title: "关于 VibeBuddy…",
                key: "",
                modifiers: [],
                identifier: "sonori.statusMenu.about",
                action: #selector(handleContextMenuOpenAbout(_:))
            )
        )
        let quietItem = makeMenuItem(
            title: lastIsQuietActive ? "关闭勿扰" : "勿扰模式",
            key: "d",
            modifiers: [.command, .shift],
            identifier: "sonori.statusMenu.quiet",
            action: #selector(handleContextMenuToggleQuiet(_:))
        )
        quietItem.state = lastIsQuietActive ? .on : .off
        menu.addItem(quietItem)
        menu.addItem(.separator())
        menu.addItem(
            makeMenuItem(
                title: "退出 VibeBuddy",
                key: "q",
                modifiers: [.command],
                identifier: "sonori.statusMenu.quit",
                action: #selector(handleContextMenuQuit(_:))
            )
        )
        return menu
    }

    public func handleActivation(isContextClick: Bool, popUpOnButton: Bool = true) {
        if isContextClick {
            menuActions.onDismissPanel()
            let menu = buildContextMenu()
            lastPresentedContextMenu = menu
            if popUpOnButton, let button = statusItem?.button {
                menu.popUp(positioning: nil, at: NSPoint(x: 0, y: button.bounds.height + 4), in: button)
            }
        } else {
            onActivate()
        }
    }

    public func update(with snapshot: MenuBarSnapshot) {
        lastState = snapshot.bellState
        lastPendingCount = snapshot.pendingQueueCount
        lastIsQuietActive = snapshot.manualDnd || snapshot.quietMode != .off
        lastAccessibilityIdentifier = snapshot.axMenuIcon
        lastAccessibilityLabel = isQaInstance ? "VibeBuddy QA" : "VibeBuddy"
        lastAccessibilityValue = SuzuGlyph.accessibilityValue(
            for: snapshot.bellState,
            headline: snapshot.statusHeadline,
            pendingCount: snapshot.pendingQueueCount
        )
        let badgeText = visibleBadgeText(pendingQueueCount: snapshot.pendingQueueCount)
        lastRenderedTitle = badgeText.isEmpty ? "" : " \(badgeText)"

        if !snapshot.showMenuBar {
            if let item = statusItem {
                NSStatusBar.system.removeStatusItem(item)
                statusItem = nil
            }
            return
        }

        if installInSystemStatusBar {
            ensureStatusItem()
        }
        if let button = statusItem?.button {
            configureButton(button, snapshot: snapshot, badgeText: badgeText)
        }
    }

    public func ensureStatusItem() {
        guard statusItem == nil else { return }
        let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        if let button = item.button {
            button.target = self
            button.action = #selector(handleStatusBarButtonClick(_:))
            button.sendAction(on: [.leftMouseDown, .rightMouseDown])
            button.imagePosition = .imageLeading
        }
        statusItem = item
    }

    private func visibleBadgeText(pendingQueueCount: Int) -> String {
        if isQaInstance {
            return pendingQueueCount > 0 ? "QA \(pendingQueueCount)" : "QA"
        }
        return pendingQueueCount > 0 ? "\(pendingQueueCount)" : ""
    }

    private func configureButton(_ button: NSStatusBarButton, snapshot: MenuBarSnapshot, badgeText: String) {
        let img = SuzuGlyph.image(for: snapshot.bellState)
        button.image = img
        if !badgeText.isEmpty {
            let font = NSFont.monospacedDigitSystemFont(ofSize: 12, weight: .semibold)
            let attr = NSAttributedString(
                string: badgeText,
                attributes: [
                    .font: font,
                    .baselineOffset: -0.5,
                ]
            )
            button.attributedTitle = attr
            button.imageHugsTitle = true
        } else {
            button.title = ""
        }
        button.setAccessibilityIdentifier(snapshot.axMenuIcon)
        button.setAccessibilityLabel(lastAccessibilityLabel)
        button.setAccessibilityValue(lastAccessibilityValue)
    }

    private func makeMenuItem(
        title: String,
        key: String,
        modifiers: NSEvent.ModifierFlags,
        identifier: String,
        action: Selector
    ) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: action, keyEquivalent: key)
        item.keyEquivalentModifierMask = modifiers
        item.identifier = NSUserInterfaceItemIdentifier(identifier)
        item.target = self
        return item
    }

    @objc private func handleStatusBarButtonClick(_ sender: Any?) {
        handleActivation(isContextClick: Self.isContextClick(NSApplication.shared.currentEvent))
    }

    @objc private func handleContextMenuOpenLineup(_ sender: Any?) { menuActions.onOpenLineup() }
    @objc private func handleContextMenuOpenSettings(_ sender: Any?) { menuActions.onOpenSettings() }
    @objc private func handleContextMenuOpenAbout(_ sender: Any?) { menuActions.onOpenAbout() }
    @objc private func handleContextMenuToggleQuiet(_ sender: Any?) { menuActions.onToggleQuiet() }
    @objc private func handleContextMenuQuit(_ sender: Any?) { menuActions.onQuit() }
}
