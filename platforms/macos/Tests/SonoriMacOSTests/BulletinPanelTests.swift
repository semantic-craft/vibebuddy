import AppKit
import XCTest
@testable import SonoriMacOS

@MainActor
final class BulletinPanelTests: XCTestCase {
    private func makeDragBridge() throws -> SonoriBridge {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        try bridge.dispatch(.setBroadcastMode(.silentBulletin))
        try bridge.dispatch(.setPlatformEnabled(platformId: "codex", enabled: true))
        try bridge.dispatch(.ingestReport(reportId: "drag", speaker: .init(source: "codex", sessionId: "drag"),
                                          isOpening: false, bodyText: "完成", occurredAtSecs: 1_700_002_000))
        return bridge
    }

    func testNotchDragKeepsDropAnchorThroughSynchronousSnapshotUpdates() throws {
        let bridge = try makeDragBridge()
        defer { bridge.shutdown() }
        let screen = try XCTUnwrap(NSScreen.main)
        let metrics = ScreenDisplayMetrics(screen: screen)
        let drop = metrics.visibleFrame.insetBy(dx: BulletinPanel.cornerInset, dy: BulletinPanel.cornerInset).origin
        let panel = BulletinPanel(bridge: bridge)
        let token = bridge.observeSnapshots(emitInitial: true) { snapshot in
            panel.apply(snapshot: snapshot.bulletin, metrics: metrics, showOnScreen: false)
            if snapshot.bulletin.surface == .cornerStack {
                XCTAssertEqual(panel.frame.origin, drop)
            }
        }
        defer { token.cancel() }
        XCTAssertEqual(panel.currentSnapshot?.surface, .notchBadge)
        XCTAssertEqual(panel.currentSnapshot?.anchor, .preset(corner: .topRight))
        let translation = CGSize(width: drop.x - panel.frame.minX, height: panel.frame.minY - drop.y)
        panel.handleDragChanged(translation: translation)
        panel.handleDragEnded(translation: translation, screen: screen)
        XCTAssertEqual(bridge.snapshot.bulletin.surface, .cornerStack)
        XCTAssertEqual(bridge.snapshot.bulletin.anchor, .preset(corner: .bottomLeft))
        XCTAssertEqual(panel.frame.origin, drop)
        XCTAssertEqual(panel.frame.width, BulletinPanel.stackWidth)
    }

    func testShortCornerDragRestoresAnchoredFrame() throws {
        let bridge = try makeDragBridge()
        defer { bridge.shutdown() }
        try bridge.dispatch(.setBulletinSurface(.cornerStack))
        let screen = try XCTUnwrap(NSScreen.main)
        let panel = BulletinPanel(bridge: bridge)
        panel.apply(snapshot: bridge.snapshot.bulletin, metrics: ScreenDisplayMetrics(screen: screen), showOnScreen: false)
        let anchored = panel.frame
        XCTAssertEqual(anchored.maxX, screen.visibleFrame.maxX - BulletinPanel.cornerInset)
        XCTAssertEqual(anchored.maxY, screen.visibleFrame.maxY - BulletinPanel.cornerInset)
        let translation = CGSize(width: -6, height: 0)
        panel.handleDragChanged(translation: translation)
        XCTAssertEqual(panel.frame, anchored.offsetBy(dx: -6, dy: 0))
        panel.handleDragEnded(translation: translation, screen: screen)
        XCTAssertEqual(panel.frame, anchored)
        XCTAssertEqual(bridge.snapshot.bulletin.anchor, .preset(corner: .topRight))
    }

    func testSameAnchorDropsSnapToTopRightWithDeduplicatedSnapshots() throws {
        let screen = try XCTUnwrap(NSScreen.main)
        let metrics = ScreenDisplayMetrics(screen: screen)
        let corner = metrics.visibleFrame.insetBy(dx: BulletinPanel.cornerInset, dy: BulletinPanel.cornerInset)
        for surface in [BulletinSurface.notchBadge, .cornerStack] {
            let bridge = try makeDragBridge()
            defer { bridge.shutdown() }
            try bridge.dispatch(.setBulletinSurface(surface))
            let panel = BulletinPanel(bridge: bridge)
            var lastSnapshot: BulletinOverlaySnapshot?
            let token = bridge.observeSnapshots(emitInitial: true) { snapshot in
                guard snapshot.bulletin != lastSnapshot else { return }
                lastSnapshot = snapshot.bulletin
                panel.apply(snapshot: snapshot.bulletin, metrics: metrics, showOnScreen: false)
            }
            defer { token.cancel() }

            XCTAssertEqual(panel.currentSnapshot?.surface, surface)
            XCTAssertEqual(panel.currentSnapshot?.anchor, .preset(corner: .topRight))
            let translation = CGSize(width: corner.maxX - 12 - panel.frame.maxX,
                                     height: panel.frame.maxY - (corner.maxY - 12))
            XCTAssertGreaterThanOrEqual(hypot(translation.width, translation.height), surface == .notchBadge ? 32 : 8)
            panel.handleDragChanged(translation: translation)
            panel.handleDragEnded(translation: translation, screen: screen)
            XCTAssertEqual(bridge.snapshot.bulletin.surface, .cornerStack)
            XCTAssertEqual(bridge.snapshot.bulletin.anchor, .preset(corner: .topRight))
            XCTAssertEqual(panel.frame.width, BulletinPanel.stackWidth)
            XCTAssertEqual(panel.frame.maxX, corner.maxX)
            XCTAssertEqual(panel.frame.maxY, corner.maxY)
        }
    }

    func testExpandedNotchBoundsAndScrollToCollapseOnSmallScreens() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }
        try bridge.dispatch(.setBroadcastMode(.silentBulletin))
        try bridge.dispatch(.setPlatformEnabled(platformId: "codex", enabled: true))
        for i in 1...15 {
            let speaker = SpeakerIdentity(source: "codex", sessionId: "slip-\(i)")
            try bridge.dispatch(.ingestReport(reportId: "report-\(i)", speaker: speaker, isOpening: false,
                                              bodyText: "已完成模块 \(i) 的验证。", occurredAtSecs: Int64(1_700_002_000 + i)))
        }
        try bridge.dispatch(.setNotchTrayExpanded(true))
        try bridge.dispatch(.setBulletinOverflowExpanded(true))
        let snapshot = bridge.snapshot.bulletin
        XCTAssertEqual(snapshot.visibleSlips.count, 15)
        let panel = BulletinPanel(bridge: bridge)
        for height: CGFloat in [720, 900] {
            for notch in [true, false] {
                let metrics = ScreenDisplayMetrics(
                    fullFrame: NSRect(x: 0, y: 0, width: 1440, height: height),
                    visibleFrame: NSRect(x: 0, y: 40, width: 1440, height: height - 78),
                    safeTopInset: notch ? 38 : 0, auxLeftMaxX: notch ? 620 : nil, auxRightMinX: notch ? 820 : nil)
                let frame = BulletinPanel.computeTargetFrame(snapshot: snapshot, contentHeight: 1200, metrics: metrics)
                let top = notch ? height : height - 42
                XCTAssertEqual(frame.maxY, top)
                XCTAssertGreaterThanOrEqual(frame.minY, 56)
                XCTAssertLessThanOrEqual(frame.height, top - 56)
                panel.apply(snapshot: snapshot, metrics: metrics, showOnScreen: false)
                let root = try XCTUnwrap(panel.contentView as? OverlayContent)
                root.layoutSubtreeIfNeeded()
                let collapse = try XCTUnwrap(findView("sonori.bulletin.overflow", in: root))
                let scroll = try XCTUnwrap(collapse.enclosingScrollView)
                XCTAssertGreaterThanOrEqual(panel.frame.minY, metrics.visibleFrame.minY)
                let document = try XCTUnwrap(scroll.documentView)
                XCTAssertGreaterThan(document.frame.height, scroll.contentSize.height)
                collapse.scrollToVisible(collapse.bounds)
                XCTAssertGreaterThan(scroll.documentVisibleRect.minY, 0)
                let buttonRect = collapse.convert(collapse.bounds, to: document)
                XCTAssertTrue(scroll.documentVisibleRect.contains(buttonRect))
            }
        }
        let screen = try XCTUnwrap(NSScreen.main)
        let oversized = NSRect(x: 0, y: screen.frame.minY - 500, width: 344, height: screen.frame.height + 500)
        let clamped = panel.constrainFrameRect(oversized, to: screen)
        XCTAssertGreaterThanOrEqual(clamped.minY, screen.visibleFrame.minY)
        XCTAssertLessThanOrEqual(clamped.maxY, screen.frame.maxY)
    }

    func testBulletinPanelNotchAndCornerGeometryDragSnapAndNonDismissingJump() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        let panel = BulletinPanel(bridge: bridge)
        XCTAssertTrue(panel.styleMask.contains(.borderless))
        XCTAssertTrue(panel.styleMask.contains(.nonactivatingPanel))
        XCTAssertFalse(panel.canBecomeKey)
        XCTAssertFalse(panel.canBecomeMain)

        let overlay = OverlayContent(width: BulletinPanel.stackWidth)
        XCTAssertTrue(overlay.acceptsFirstMouse(for: nil))
        XCTAssertFalse(overlay.mouseDownCanMoveWindow)

        try bridge.dispatch(.setBroadcastMode(.silentBulletin))
        try bridge.dispatch(.setPlatformEnabled(platformId: "codex", enabled: true))
        XCTAssertEqual(bridge.snapshot.menuBar.bellState, .silentBulletin)
        XCTAssertEqual(bridge.snapshot.menuBar.broadcastMode, .silentBulletin)

        for i in 1...4 {
            let spk = SpeakerIdentity(source: "codex", sessionId: "sess-swift-\(i)")
            try bridge.dispatch(
                .ingestReport(
                    reportId: "swift-rep-\(i)",
                    speaker: spk,
                    isOpening: false,
                    bodyText: "已完成模块 \(i) 的验证。",
                    occurredAtSecs: Int64(1_700_002_000 + i)
                )
            )
        }

        let notchedMetrics = ScreenDisplayMetrics(
            fullFrame: NSRect(x: 0, y: 0, width: 1512, height: 982),
            visibleFrame: NSRect(x: 0, y: 0, width: 1512, height: 944),
            safeTopInset: 38,
            auxLeftMaxX: 660,
            auxRightMinX: 852
        )
        panel.apply(snapshot: bridge.snapshot.bulletin, metrics: notchedMetrics, showOnScreen: false)
        let firstContent = try XCTUnwrap(panel.contentView)
        XCTAssertEqual(panel.frame.maxY, 982, accuracy: 0.5)
        XCTAssertEqual(panel.frame.midX, 756, accuracy: 0.5)
        XCTAssertEqual(panel.frame.width, BulletinPanel.collapsedBadgeWidth, accuracy: 0.5)

        panel.handleDragEnded(translation: CGSize(width: 12, height: 12))
        XCTAssertEqual(bridge.snapshot.bulletin.surface, .notchBadge)
        XCTAssertEqual(bridge.snapshot.bulletin.anchor, .preset(corner: .topRight))

        panel.apply(snapshot: bridge.snapshot.bulletin, metrics: notchedMetrics, showOnScreen: false)
        XCTAssertTrue(panel.contentView === firstContent)

        try bridge.dispatch(.setBulletinSurface(.cornerStack))
        try bridge.dispatch(.setBulletinAnchor(.preset(corner: .bottomRight)))
        let externalMetrics = ScreenDisplayMetrics(
            fullFrame: NSRect(x: 0, y: 0, width: 1920, height: 1080),
            visibleFrame: NSRect(x: 0, y: 40, width: 1920, height: 1015),
            safeTopInset: 0
        )
        panel.apply(snapshot: bridge.snapshot.bulletin, metrics: externalMetrics, showOnScreen: false)
        XCTAssertEqual(panel.frame.maxX, 1920 - BulletinPanel.cornerInset, accuracy: 0.5)
        XCTAssertEqual(panel.frame.minY, 40 + BulletinPanel.cornerInset, accuracy: 0.5)

        let midDragAnchor = BulletinPanel.resolveDraggedAnchor(
            frame: NSRect(x: 500, y: 700, width: 344, height: 260),
            visibleFrame: externalMetrics.visibleFrame
        )
        if case .customNormalized(_, _, let growDownward) = midDragAnchor {
            XCTAssertTrue(growDownward)
        } else {
            XCTFail("Expected customNormalized anchor in middle of screen")
        }

        let topKey = bridge.snapshot.bulletin.visibleSlips[0].conversationKey
        try bridge.dispatch(.activateBulletinSlip(topKey))
        XCTAssertEqual(bridge.snapshot.bulletin.visibleSlips.count, 3)
        XCTAssertEqual(bridge.snapshot.bulletin.visibleSlips[0].readState, .visited)
        XCTAssertEqual(bridge.snapshot.bulletin.unreadCount, 3)

        try bridge.dispatch(.dismissBulletinSlip(topKey))
        XCTAssertEqual(bridge.snapshot.bulletin.visibleSlips.count, 3)
        XCTAssertEqual(bridge.snapshot.bulletin.overflowTotal, 0)

        try bridge.dispatch(.clearAllBulletins)
        XCTAssertTrue(bridge.snapshot.bulletin.visibleSlips.isEmpty)
        XCTAssertFalse(bridge.snapshot.bulletin.isVisible)
    }
}
