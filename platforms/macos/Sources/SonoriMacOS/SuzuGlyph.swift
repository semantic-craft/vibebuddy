import AppKit
import Foundation

public enum SuzuGlyph {
    public static let canvasSize = NSSize(width: 18, height: 18)
    public static let statusGap: CGFloat = 3
    public static let strokeWidth: CGFloat = 1.3
    public static let beadRadius: CGFloat = 0.85
    public static let bellCenter = CGPoint(x: 9, y: 11.3)
    public static let bellRadius: CGFloat = 5.2
    public static let cordBeadY: [CGFloat] = [1.1, 2.9, 4.7]

    private static let imageCacheLock = NSLock()
    private nonisolated(unsafe) static var cachedImages: [SuzuBellState: NSImage] = [:]

    public static func image(for state: SuzuBellState) -> NSImage {
        imageCacheLock.lock()
        if let cached = cachedImages[state] {
            imageCacheLock.unlock()
            return cached
        }
        imageCacheLock.unlock()

        let image = NSImage(size: canvasSize, flipped: true) { _ in
            guard let ctx = NSGraphicsContext.current?.cgContext else { return false }
            draw(state: state, in: ctx)
            return true
        }
        image.isTemplate = true
        image.accessibilityDescription = accessibilityValue(for: state, headline: defaultHeadline(for: state), pendingCount: 0)

        imageCacheLock.lock()
        if let existing = cachedImages[state] {
            imageCacheLock.unlock()
            return existing
        }
        cachedImages[state] = image
        imageCacheLock.unlock()
        return image
    }

    public static func defaultHeadline(for state: SuzuBellState) -> String {
        switch state {
        case .quiet: return "安静待命"
        case .speaking: return "正在朗读"
        case .pending: return "等待播报"
        case .paused: return "已暂停"
        case .doNotDisturb: return "勿扰模式"
        case .silentBulletin: return "静音简报"
        }
    }

    public static func accessibilityValue(for state: SuzuBellState, headline: String, pendingCount: Int) -> String {
        let base = headline.isEmpty ? defaultHeadline(for: state) : headline
        if pendingCount > 0 {
            return "\(base)，待播 \(pendingCount) 条"
        }
        return base
    }

    public static func renderAlphaBitmap(for state: SuzuBellState) -> [UInt8] {
        let width = 36
        let height = 36
        var pixels = [UInt8](repeating: 0, count: width * height * 4)
        let colorSpace = CGColorSpaceCreateDeviceRGB()
        guard let ctx = CGContext(
            data: &pixels,
            width: width,
            height: height,
            bitsPerComponent: 8,
            bytesPerRow: width * 4,
            space: colorSpace,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else {
            return []
        }
        ctx.translateBy(x: 0, y: CGFloat(height))
        ctx.scaleBy(x: 2.0, y: -2.0)
        draw(state: state, in: ctx)
        return stride(from: 3, to: pixels.count, by: 4).map { pixels[$0] }
    }

    public static func draw(state: SuzuBellState, in ctx: CGContext) {
        ctx.saveGState()
        ctx.setFillColor(NSColor.black.cgColor)
        ctx.setStrokeColor(NSColor.black.cgColor)
        ctx.setLineWidth(strokeWidth)
        ctx.setLineCap(.round)
        ctx.setLineJoin(.round)

        switch state {
        case .quiet:
            drawCordBeads(in: ctx)
            drawStrokedBell(in: ctx)
            drawSlit(in: ctx)
        case .speaking:
            ctx.saveGState()
            ctx.translateBy(x: 9.0, y: 1.1)
            ctx.rotate(by: -8.0 * .pi / 180.0)
            ctx.translateBy(x: -9.0, y: -1.1)
            drawCordBeads(in: ctx)
            drawStrokedBell(in: ctx)
            drawSlit(in: ctx)
            ctx.restoreGState()
            drawLeftWaveArc(in: ctx, chordX: 2.9, halfChord: 1.8, radius: 2.6, centerY: bellCenter.y)
            drawLeftWaveArc(in: ctx, chordX: 1.3, halfChord: 3.0, radius: 4.6, centerY: bellCenter.y)
        case .pending:
            drawCordBeads(in: ctx)
            drawStrokedBell(in: ctx)
            drawSlit(in: ctx)
            fillCircle(in: ctx, center: CGPoint(x: 15.3, y: 3.0), radius: 2.1)
        case .paused:
            drawCordBeads(in: ctx)
            drawStrokedBell(in: ctx)
            strokeSegment(in: ctx, from: CGPoint(x: 7.7, y: 11.4), to: CGPoint(x: 7.7, y: 14.8))
            strokeSegment(in: ctx, from: CGPoint(x: 10.3, y: 11.4), to: CGPoint(x: 10.3, y: 14.8))
        case .doNotDisturb:
            drawCordBeads(in: ctx)
            fillCircle(in: ctx, center: bellCenter, radius: bellRadius + strokeWidth * 0.5)
            ctx.saveGState()
            ctx.setBlendMode(.clear)
            drawSlit(in: ctx)
            ctx.restoreGState()
            fillCircle(in: ctx, center: CGPoint(x: 15.0, y: 3.2), radius: 2.6)
            ctx.saveGState()
            ctx.setBlendMode(.clear)
            fillCircle(in: ctx, center: CGPoint(x: 16.4, y: 2.2), radius: 2.1)
            ctx.restoreGState()
        case .silentBulletin:
            drawCordBeads(in: ctx)
            drawStrokedBell(in: ctx)
            let noteRect = CGRect(x: 11.8, y: 1.4, width: 5.2, height: 4.2)
            let notePath = CGPath(roundedRect: noteRect, cornerWidth: 1.1, cornerHeight: 1.1, transform: nil)
            ctx.addPath(notePath)
            ctx.strokePath()
            strokeSegment(in: ctx, from: CGPoint(x: 13.0, y: 2.9), to: CGPoint(x: 15.8, y: 2.9))
            strokeSegment(in: ctx, from: CGPoint(x: 13.0, y: 4.3), to: CGPoint(x: 15.0, y: 4.3))
        }
        ctx.restoreGState()
    }

    private static func drawCordBeads(in ctx: CGContext) {
        for y in cordBeadY {
            fillCircle(in: ctx, center: CGPoint(x: 9.0, y: y), radius: beadRadius)
        }
    }

    private static func drawStrokedBell(in ctx: CGContext) {
        let rect = CGRect(
            x: bellCenter.x - bellRadius,
            y: bellCenter.y - bellRadius,
            width: bellRadius * 2,
            height: bellRadius * 2
        )
        ctx.strokeEllipse(in: rect)
    }

    private static func drawSlit(in ctx: CGContext) {
        strokeSegment(in: ctx, from: CGPoint(x: 7.0, y: 14.0), to: CGPoint(x: 11.0, y: 14.0))
    }

    private static func fillCircle(in ctx: CGContext, center: CGPoint, radius: CGFloat) {
        let rect = CGRect(
            x: center.x - radius,
            y: center.y - radius,
            width: radius * 2,
            height: radius * 2
        )
        ctx.fillEllipse(in: rect)
    }

    private static func strokeSegment(in ctx: CGContext, from start: CGPoint, to end: CGPoint) {
        ctx.beginPath()
        ctx.move(to: start)
        ctx.addLine(to: end)
        ctx.strokePath()
    }

    private static func drawLeftWaveArc(
        in ctx: CGContext,
        chordX: CGFloat,
        halfChord: CGFloat,
        radius: CGFloat,
        centerY: CGFloat
    ) {
        let dx = sqrt(max(0, radius * radius - halfChord * halfChord))
        let arcCenter = CGPoint(x: chordX + dx, y: centerY)
        let angle = atan2(halfChord, dx)
        ctx.beginPath()
        ctx.addArc(
            center: arcCenter,
            radius: radius,
            startAngle: .pi - angle,
            endAngle: .pi + angle,
            clockwise: false
        )
        ctx.strokePath()
    }
}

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
    public private(set) var lastAccessibilityLabel: String = "Sonori"
    public private(set) var lastAccessibilityValue: String = "安静待命"
    public private(set) var lastRenderedTitle: String = ""
    public private(set) var lastPresentedContextMenu: NSMenu?

    private let installInSystemStatusBar: Bool
    private let onActivate: @MainActor () -> Void

    public init(
        installInSystemStatusBar: Bool = true,
        isQaInstance: Bool = Bundle.main.bundleIdentifier == "com.sonori.agentvoice.qa",
        menuActions: StatusBarMenuActions = StatusBarMenuActions(),
        onActivate: @escaping @MainActor () -> Void
    ) {
        self.installInSystemStatusBar = installInSystemStatusBar
        self.isQaInstance = isQaInstance
        self.menuActions = menuActions
        self.onActivate = onActivate
        self.lastAccessibilityLabel = isQaInstance ? "Sonori QA" : "Sonori"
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
        let menu = NSMenu(title: isQaInstance ? "Sonori QA" : "Sonori")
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
                title: "关于 Sonori…",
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
                title: "退出 Sonori",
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
        lastAccessibilityLabel = isQaInstance ? "Sonori QA" : "Sonori"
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
