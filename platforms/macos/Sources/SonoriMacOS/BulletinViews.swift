import AppKit

public final class BulletinRootView: SurfaceStack {
    public init(
        bridge: SonoriBridge, snapshot: BulletinOverlaySnapshot, topCollarHeight: CGFloat = 0,
        onDragChanged: @escaping (CGSize) -> Void = { _ in },
        onDragEnded: @escaping (CGSize) -> Void = { _ in }
    ) {
        super.init(gap: 0)
        var views: [NSView] = []
        if topCollarHeight > 0 {
            let collar = NSView().sized(height: topCollarHeight)
            collar.wantsLayer = true
            collar.layer?.backgroundColor = NSColor.black.cgColor
            views.append(collar)
        }
        let notch = snapshot.surface == .notchBadge
        if notch && !snapshot.notchExpanded {
            let content = row([
                symbol("circle.fill", color: snapshot.unreadCount > 0 ? .systemTeal : .secondaryLabelColor, size: 7),
                heading(snapshot.collapsedBadgeTitle, 12), detail(snapshot.collapsedBadgeHeadline, lines: 1),
                symbol("chevron.down", size: 10)
            ])
            content.edgeInsets = NSEdgeInsets(top: 0, left: 12, bottom: 0, right: 12)
            content.decorate(CalmNativeTheme.Surface.canvas, radius: 15, border: .separatorColor)
            let badge = rowButton(content, "展开静音简报", "sonori.bulletin.notchBadge") { bridge.send(.setNotchTrayExpanded(true)) }
            badge.setAccessibilityValue(snapshot.collapsedBadgeTitle)
            views.append(badge.sized(height: BulletinPanel.collapsedBadgeHeight))
        } else {
            let header = BulletinHeader(snapshot: snapshot, bridge: bridge)
            header.changed = onDragChanged
            header.ended = onDragEnded
            var items: [NSView] = [header]
            for slip in snapshot.visibleSlips {
                items.append(BulletinSlipCardView(slip: slip, onJump: {
                    bridge.send(.activateBulletinSlip(slip.conversationKey))
                }, onDismiss: { bridge.send(.dismissBulletinSlip(slip.conversationKey)) }))
            }
            if let title = snapshot.overflowBadgeLabel {
                let content = row([symbol(snapshot.overflowExpanded ? "chevron.up" : "tray.full"), label(title), spring()])
                items.append(rowButton(content, title, "sonori.bulletin.overflow") {
                    bridge.send(.setBulletinOverflowExpanded(!snapshot.overflowExpanded))
                })
            }
            let stack = column(items, inset: 10)
            stack.decorate(CalmNativeTheme.Surface.canvas, radius: 12, border: .separatorColor)
            views.append(stack)
        }
        setContent(views)
    }
}

private final class BulletinHeader: SurfaceStack {
    var changed: (CGSize) -> Void = { _ in }
    var ended: (CGSize) -> Void = { _ in }
    private var origin: NSPoint?
    private var dragging = false

    init(snapshot: BulletinOverlaySnapshot, bridge: SonoriBridge) {
        super.init(.horizontal, gap: 4)
        let notch = snapshot.surface == .notchBadge
        let title = snapshot.unreadCount > 0 ? "静音简报 · \(snapshot.unreadCount) 待阅" : "静音简报"
        var views: [NSView] = [symbol("line.3.horizontal", size: 12), heading(title, 13), spring()]
        if snapshot.visitedCount > 0 {
            let clear = button("清理已阅", "sonori.bulletin.clearVisited") { bridge.send(.clearVisitedBulletins) }
            clear.isBordered = false
            views.append(clear)
        }
        let clearAll = button("清空", "sonori.bulletin.clearAll") { bridge.send(.clearAllBulletins) }
        clearAll.isBordered = false
        views.append(clearAll)
        views.append(iconButton(notch ? "pip.exit" : "menubar.dock.rectangle", notch ? "移至屏幕角落便签栈" : "停靠至灵动岛微章") {
            bridge.send(.setBulletinSurface(notch ? .cornerStack : .notchBadge))
        })
        if notch {
            views.append(iconButton("chevron.up", "收起灵动岛面板") { bridge.send(.setNotchTrayExpanded(false)) })
        }
        setContent(views)
    }

    override func hitTest(_ point: NSPoint) -> NSView? {
        guard let hit = super.hitTest(point) else { return nil }
        return hit is NSButton ? hit : self
    }

    override func mouseDown(with event: NSEvent) { origin = NSEvent.mouseLocation }

    private var translation: CGSize {
        guard let origin else { return .zero }
        let point = NSEvent.mouseLocation
        return CGSize(width: point.x - origin.x, height: origin.y - point.y)
    }

    override func mouseDragged(with event: NSEvent) {
        let delta = translation
        guard dragging || hypot(delta.width, delta.height) >= 4 else { return }
        dragging = true
        changed(delta)
    }

    override func mouseUp(with event: NSEvent) {
        if dragging { ended(translation) }
        origin = nil
        dragging = false
    }
}

public final class BulletinSlipCardView: SurfaceStack {
    public init(slip: BulletinSlipSnapshot, onJump: @escaping () -> Void, onDismiss: @escaping () -> Void) {
        super.init(.horizontal, inset: 8)
        let visited = slip.readState == .visited
        decorate(CalmNativeTheme.Surface.card, border: .separatorColor)
        alphaValue = visited ? 0.78 : 1
        let accent = NSView().sized(width: 3)
        accent.wantsLayer = true
        accent.layer?.backgroundColor = CalmNativeTheme.color(hex: slip.brandTile.hexColor).cgColor
        var top: [NSView] = [BrandTileView(spec: slip.brandTile, size: 16), heading(slip.projectTitle, 13)]
        if let tag = slip.sessionDisambiguator { top.append(detail(tag, lines: 1)) }
        top += [spring(), symbol(visited ? "arrow.uturn.forward.circle" : "circle.fill", size: 9),
                label(slip.statusBadgeLabel, 11, color: visited ? .secondaryLabelColor : .systemTeal)]
        var lines: [NSView] = [row(top, gap: 4), heading(slip.headline, 13), label(slip.lead, lines: 3)]
        for item in slip.highlights { lines.append(detail(item, lines: 1)) }
        lines.append(label(slip.jumpFailureText ?? slip.jumpLabel, 12,
                           color: slip.jumpFailureText == nil ? .secondaryLabelColor : CalmNativeTheme.Surface.caution, lines: 0))
        let jump = rowButton(column(lines, gap: 4), "\(slip.jumpLabel)，\(slip.headline)", slip.axSlipId, action: onJump)
        jump.setAccessibilityValue(slip.statusBadgeLabel)
        let dismiss = iconButton("checkmark", "归档 \(slip.projectTitle) 便签", slip.axDismissId, action: onDismiss)
        setContent([accent, jump, dismiss])
        accent.heightAnchor.constraint(equalTo: jump.heightAnchor).isActive = true
    }
}
