import AppKit
import XCTest
@testable import SonoriMacOS

@MainActor
final class CapsulePanelTests: XCTestCase {
    func testCapsulePanelNonActivatingGeometryAndDismissal() throws {
        var dismissCount = 0
        let capsule = CapsulePanel(onDismissRequested: { dismissCount += 1 })

        XCTAssertTrue(capsule.styleMask.contains(.borderless))
        XCTAssertTrue(capsule.styleMask.contains(.nonactivatingPanel))
        XCTAssertFalse(capsule.canBecomeKey)
        XCTAssertFalse(capsule.canBecomeMain)
        XCTAssertEqual(capsule.level, .floating)

        let screenRect = NSRect(x: 0, y: 0, width: 1440, height: 900)
        let target = CapsulePanel.targetFrame(in: screenRect)
        XCTAssertEqual(target.width, 520)
        XCTAssertEqual(target.height, 48)
        XCTAssertEqual(target.origin.x, (1440 - 520) * 0.5)
        XCTAssertEqual(target.origin.y, 900 - 80)

        let visibleState = CapsulePanelState(
            isVisible: true,
            speakerTitle: "项目 · sonori",
            text: "已完成原生外骨骼构建。",
            sourcePlatform: "codex",
            dismissalGeneration: 7,
            shownAtSecs: 1_700_000_000
        )
        capsule.apply(state: visibleState, visibleFrame: screenRect, showOnScreen: false)
        XCTAssertTrue(capsule.currentState.isVisible)
        XCTAssertEqual(capsule.frame, target)

        capsule.dismissImmediately()
        XCTAssertFalse(capsule.currentState.isVisible)
        XCTAssertEqual(dismissCount, 1)
    }

    func testCapsuleDismissalSyncsToHostAndPreventsResurrectionOnNextSnapshot() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }
        let delegate = AppDelegate(
            bridge: bridge,
            activationPolicySink: RecordingActivationPolicySink(),
            installStatusItem: false,
            showWindowsOnScreen: false
        )

        try bridge.dispatch(.setPlatformEnabled(platformId: "codex", enabled: true))
        let spk = SpeakerIdentity(source: "codex", sessionId: "project:/Users/dev/p1")
        try bridge.dispatch(
            .ingestReport(
                reportId: "cap-r1",
                speaker: spk,
                isOpening: false,
                bodyText: "已完成胶囊测试回报。",
                occurredAtSecs: 1_700_000_200
            )
        )
        XCTAssertTrue(bridge.snapshot.capsule.isVisible)
        XCTAssertTrue(delegate.capsulePanel.currentState.isVisible)

        XCTAssertEqual(delegate.capsulePanel.contentView?.acceptsFirstMouse(for: nil), true)

        delegate.capsulePanel.dismissImmediately()
        XCTAssertFalse(bridge.snapshot.capsule.isVisible)

        try bridge.dispatch(.setPaused(true))
        XCTAssertFalse(delegate.capsulePanel.currentState.isVisible)
    }
}
