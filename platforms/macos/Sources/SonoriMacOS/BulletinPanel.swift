import AppKit
import SwiftUI

public struct ScreenDisplayMetrics: Equatable, Sendable {
    public let fullFrame: NSRect
    public let visibleFrame: NSRect
    public let safeTopInset: CGFloat
    public let auxLeftMaxX: CGFloat?
    public let auxRightMinX: CGFloat?

    @MainActor
    public init(screen: NSScreen) {
        self.fullFrame = screen.frame; self.visibleFrame = screen.visibleFrame
        self.safeTopInset = screen.safeAreaInsets.top
        self.auxLeftMaxX = screen.auxiliaryTopLeftArea?.maxX
        self.auxRightMinX = screen.auxiliaryTopRightArea?.minX
    }

    public init(fullFrame: NSRect, visibleFrame: NSRect, safeTopInset: CGFloat, auxLeftMaxX: CGFloat? = nil, auxRightMinX: CGFloat? = nil) {
        self.fullFrame = fullFrame; self.visibleFrame = visibleFrame; self.safeTopInset = safeTopInset
        self.auxLeftMaxX = auxLeftMaxX; self.auxRightMinX = auxRightMinX
    }

    public var hasHardwareNotch: Bool { safeTopInset > 0 && auxLeftMaxX != nil && auxRightMinX != nil }
    public var notchCenterX: CGFloat {
        if let l = auxLeftMaxX, let r = auxRightMinX, r > l { return (l + r) * 0.5 }
        return fullFrame.midX
    }
}

@MainActor
public final class FirstMouseHostingView<Content: View>: NSHostingView<Content> {
    public required init(rootView: Content) {
        super.init(rootView: rootView)
        self.sizingOptions = []
    }

    @available(*, unavailable)
    public dynamic required init?(coder aDecoder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override public func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override public var mouseDownCanMoveWindow: Bool { false }

    public func measuredFittingSize() -> NSSize {
        sizingOptions = [.intrinsicContentSize]
        defer { sizingOptions = [] }
        invalidateIntrinsicContentSize()
        layoutSubtreeIfNeeded()
        return fittingSize
    }
}

@MainActor
public final class BulletinPanel: ResidentOverlayPanel {
    public static let panelIdentifier = "sonori.bulletin.panel"
    public static let stackWidth: CGFloat = 344
    public static let collapsedBadgeWidth: CGFloat = 256
    public static let collapsedBadgeHeight: CGFloat = 30
    public static let cornerInset: CGFloat = 16
    public static let snapThreshold: CGFloat = 28

    public let bridge: SonoriBridge
    public private(set) var currentSnapshot: BulletinOverlaySnapshot?
    private var hostingView: FirstMouseHostingView<BulletinRootView>?
    private var dragOriginBeforeMove: NSPoint?

    public init(bridge: SonoriBridge) {
        self.bridge = bridge
        super.init(contentRect: NSRect(x: 0, y: 0, width: Self.stackWidth, height: Self.collapsedBadgeHeight))
        level = NSWindow.Level(rawValue: NSWindow.Level.statusBar.rawValue + 1)
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary]
        setAccessibilityIdentifier(Self.panelIdentifier)
    }

    override public var canBecomeKey: Bool { false }
    override public var canBecomeMain: Bool { false }

    override public func constrainFrameRect(_ frameRect: NSRect, to screen: NSScreen?) -> NSRect {
        guard let targetScreen = screen ?? self.screen ?? NSScreen.main else { return frameRect }
        var r = frameRect
        if currentSnapshot?.surface == .notchBadge {
            r.origin.x = max(targetScreen.frame.minX + 8, min(r.origin.x, targetScreen.frame.maxX - r.width - 8))
            r.origin.y = min(r.origin.y, targetScreen.frame.maxY - r.height)
            return r
        }
        let bounds = targetScreen.visibleFrame.insetBy(dx: 8, dy: 8)
        r.origin.x = max(bounds.minX, min(r.origin.x, bounds.maxX - r.width))
        r.origin.y = max(bounds.minY, min(r.origin.y, bounds.maxY - r.height))
        return r
    }

    public static func computeTargetFrame(snapshot: BulletinOverlaySnapshot, contentHeight: CGFloat, metrics: ScreenDisplayMetrics) -> NSRect {
        if snapshot.surface == .notchBadge {
            let width = snapshot.notchExpanded ? Self.stackWidth : Self.collapsedBadgeWidth
            let collar = metrics.hasHardwareNotch ? metrics.safeTopInset : 0
            let bodyH = max(snapshot.notchExpanded ? contentHeight : Self.collapsedBadgeHeight, Self.collapsedBadgeHeight)
            let totalH = collar + bodyH
            let centerX = metrics.hasHardwareNotch ? metrics.notchCenterX : metrics.visibleFrame.midX
            let topY = metrics.hasHardwareNotch ? metrics.fullFrame.maxY : (metrics.visibleFrame.maxY - 4)
            return NSRect(x: centerX - width * 0.5, y: topY - totalH, width: width, height: totalH)
        }
        let vf = metrics.visibleFrame
        let width = min(Self.stackWidth, max(240, vf.width - Self.cornerInset * 2))
        let height = max(72, min(contentHeight, vf.height - Self.cornerInset * 2))
        let inset = vf.insetBy(dx: Self.cornerInset, dy: Self.cornerInset)
        switch snapshot.anchor {
        case .preset(let corner):
            let x = (corner == .topRight || corner == .bottomRight) ? (inset.maxX - width) : inset.minX
            let y = corner.growsDownward ? (inset.maxY - height) : inset.minY
            return NSRect(x: x, y: y, width: width, height: height)
        case .customNormalized(let xMilli, let yMilli, let growDownward):
            let x = inset.minX + max(0, inset.width - width) * (CGFloat(min(xMilli, 1000)) / 1000.0)
            let anchorY = inset.minY + inset.height * (CGFloat(min(yMilli, 1000)) / 1000.0)
            let rawY = growDownward ? (anchorY - height) : anchorY
            return NSRect(x: x, y: max(inset.minY, min(rawY, inset.maxY - height)), width: width, height: height)
        }
    }

    public static func resolveDraggedAnchor(frame: NSRect, visibleFrame: NSRect) -> CornerAnchor {
        let inset = visibleFrame.insetBy(dx: Self.cornerInset, dy: Self.cornerInset)
        let nearL = abs(frame.minX - inset.minX) <= Self.snapThreshold
        let nearR = abs(frame.maxX - inset.maxX) <= Self.snapThreshold
        let nearT = abs(frame.maxY - inset.maxY) <= Self.snapThreshold
        let nearB = abs(frame.minY - inset.minY) <= Self.snapThreshold
        if nearR && nearT { return .preset(corner: .topRight) }
        if nearR && nearB { return .preset(corner: .bottomRight) }
        if nearL && nearB { return .preset(corner: .bottomLeft) }
        if nearL && nearT { return .preset(corner: .topLeft) }
        let normX = max(0, min(1, (frame.minX - inset.minX) / max(1, inset.width - frame.width)))
        let growDownward = frame.midY >= inset.midY
        let normY = max(0, min(1, ((growDownward ? frame.maxY : frame.minY) - inset.minY) / max(1, inset.height)))
        return .customNormalized(xMilli: UInt16((normX * 1000).rounded()), yMilli: UInt16((normY * 1000).rounded()), growDownward: growDownward)
    }

    public func handleDragChanged(translation: CGSize) {
        if dragOriginBeforeMove == nil { dragOriginBeforeMove = frame.origin }
        if let base = dragOriginBeforeMove {
            setFrameOrigin(NSPoint(x: base.x + translation.width, y: base.y - translation.height))
        }
    }

    public func handleDragEnded(translation: CGSize, screen: NSScreen? = NSScreen.main) {
        handleDragChanged(translation: translation)
        dragOriginBeforeMove = nil
        guard let targetScreen = screen ?? self.screen ?? NSScreen.main else { return }
        let dist = hypot(translation.width, translation.height)
        if currentSnapshot?.surface == .notchBadge {
            guard dist >= 32 else {
                if let snap = currentSnapshot {
                    apply(snapshot: snap, metrics: ScreenDisplayMetrics(screen: targetScreen), showOnScreen: isVisible)
                }
                return
            }
            bridge.send(.setBulletinSurface(.cornerStack))
        } else {
            guard dist >= 8 else { return }
        }
        bridge.send(.setBulletinAnchor(Self.resolveDraggedAnchor(frame: frame, visibleFrame: targetScreen.visibleFrame)))
    }

    public func apply(snapshot: BulletinOverlaySnapshot, metrics: ScreenDisplayMetrics? = nil, showOnScreen: Bool = true) {
        currentSnapshot = snapshot
        guard snapshot.isVisible else {
            dragOriginBeforeMove = nil
            orderOut(nil)
            return
        }
        let resolvedMetrics = metrics ?? NSScreen.main.map(ScreenDisplayMetrics.init(screen:))
        let collar = (snapshot.surface == .notchBadge && (resolvedMetrics?.hasHardwareNotch == true)) ? (resolvedMetrics?.safeTopInset ?? 0) : 0
        let root = BulletinRootView(
            bridge: bridge, snapshot: snapshot, topCollarHeight: collar,
            onDragChanged: { [weak self] t in self?.handleDragChanged(translation: t) },
            onDragEnded: { [weak self] t in self?.handleDragEnded(translation: t) }
        )
        let hosting: FirstMouseHostingView<BulletinRootView>
        if let existing = hostingView {
            existing.rootView = root
            hosting = existing
        } else {
            let created = FirstMouseHostingView(rootView: root)
            hostingView = created
            contentView = created
            hosting = created
        }
        let fittingH = max(hosting.measuredFittingSize().height - collar, Self.collapsedBadgeHeight)
        if dragOriginBeforeMove == nil, let m = resolvedMetrics {
            setFrame(Self.computeTargetFrame(snapshot: snapshot, contentHeight: fittingH, metrics: m), display: true)
        }
        if showOnScreen { presentOverlay(makeKeyPanel: false) }
    }
}
