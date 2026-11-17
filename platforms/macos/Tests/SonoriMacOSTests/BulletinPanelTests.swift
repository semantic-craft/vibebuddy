import AppKit
import SwiftUI
import XCTest
@testable import SonoriMacOS

@MainActor
final class BulletinPanelTests: XCTestCase {
    func testBulletinPanelNotchAndCornerGeometryDragSnapAndNonDismissingJump() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        let panel = BulletinPanel(bridge: bridge)
        XCTAssertTrue(panel.styleMask.contains(.borderless))
        XCTAssertTrue(panel.styleMask.contains(.nonactivatingPanel))
        XCTAssertFalse(panel.canBecomeKey)
        XCTAssertFalse(panel.canBecomeMain)

        let hosting = FirstMouseHostingView(rootView: EmptyView())
        XCTAssertTrue(hosting.acceptsFirstMouse(for: nil))
        XCTAssertFalse(hosting.mouseDownCanMoveWindow)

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
        let firstHosting = try XCTUnwrap(panel.contentView)
        XCTAssertEqual(panel.frame.maxY, 982, accuracy: 0.5)
        XCTAssertEqual(panel.frame.midX, 756, accuracy: 0.5)
        XCTAssertEqual(panel.frame.width, BulletinPanel.collapsedBadgeWidth, accuracy: 0.5)

        panel.handleDragEnded(translation: CGSize(width: 12, height: 12))
        XCTAssertEqual(bridge.snapshot.bulletin.surface, .notchBadge)
        XCTAssertEqual(bridge.snapshot.bulletin.anchor, .preset(corner: .topRight))

        panel.apply(snapshot: bridge.snapshot.bulletin, metrics: notchedMetrics, showOnScreen: false)
        XCTAssertTrue(panel.contentView === firstHosting)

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
