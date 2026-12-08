import AppKit
import CSonoriHostAPI
import XCTest
@testable import SonoriMacOS

@MainActor
final class BridgeDecodingTests: XCTestCase {
    func testBridgeBootstrapsDecodesWorkbenchAndGatesRevisionPolling() throws {
        XCTAssertEqual(sonori_host_api_version(), UInt32(SONORI_HOST_API_VERSION))
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true,"lineupPreview":true}"#)
        XCTAssertEqual(bridge.snapshot.apiVersion, 1)
        XCTAssertGreaterThanOrEqual(bridge.snapshot.revision, 1)
        XCTAssertEqual(bridge.snapshot.visibleWindows, [.lineup])
        XCTAssertEqual(bridge.snapshot.activationPolicy, .regular)
        XCTAssertEqual(bridge.snapshot.lineupWall.platforms.count, 5)
        XCTAssertEqual(bridge.snapshot.settings.voices.providers.count, 9)
        XCTAssertEqual(bridge.snapshotDecodeCount, 1)

        let changed = try bridge.pollOnce()
        XCTAssertFalse(changed)
        XCTAssertEqual(bridge.snapshotDecodeCount, 1)
    }

    func testAllFiveBellStatesAndMixedCaseIntentsRoundtripAcrossFFI() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true,"lineupPreview":true}"#)
        XCTAssertEqual(bridge.snapshot.menuBar.bellState, .quiet)
        XCTAssertEqual(bridge.snapshot.menuBar.statusHeadline, "安静待命")
        XCTAssertEqual(bridge.snapshot.nowPlaying.phase, .idle)

        try bridge.dispatch(.setPaused(true))
        XCTAssertEqual(bridge.snapshot.menuBar.bellState, .paused)
        XCTAssertTrue(bridge.snapshot.nowPlaying.isPaused)

        let speaker = SpeakerIdentity(source: "codex", sessionId: "project:/Users/dev/sonori")
        try bridge.dispatch(
            .ingestReport(
                reportId: "rep-1",
                speaker: speaker,
                isOpening: false,
                bodyText: "已完成第一阶段验证。",
                occurredAtSecs: 1_700_000_100
            )
        )
        try bridge.dispatch(.setPaused(false))
        XCTAssertEqual(bridge.snapshot.menuBar.bellState, .pending)
        XCTAssertEqual(bridge.snapshot.menuBar.pendingQueueCount, 1)
        XCTAssertEqual(bridge.snapshot.recentDeliveries.first?.reportId, "rep-1")

        let activeGen: UInt64
        switch bridge.snapshot.nowPlaying.phase {
        case .preparing(_, let gen), .speaking(_, let gen):
            activeGen = gen
        default:
            activeGen = 1
        }
        try bridge.dispatch(.playbackStarted(reportId: "rep-1", generation: activeGen))
        XCTAssertEqual(bridge.snapshot.menuBar.bellState, .speaking)
        XCTAssertEqual(bridge.snapshot.nowPlaying.phase, .speaking(reportId: "rep-1", generation: activeGen))
        XCTAssertTrue(bridge.snapshot.nowPlaying.isSpeaking)

        try bridge.dispatch(.toggleQuiet(true))
        XCTAssertEqual(bridge.snapshot.menuBar.bellState, .doNotDisturb)
        XCTAssertEqual(bridge.snapshot.menuBar.quietMode, .manual)

        try bridge.dispatch(.toggleQuiet(false))
        try bridge.dispatch(.playbackFinished(reportId: "rep-1", generation: activeGen))
        XCTAssertEqual(bridge.snapshot.menuBar.bellState, .quiet)

        try bridge.dispatch(.setGlobalPersona("serious"))
        XCTAssertEqual(bridge.snapshot.menuBar.globalPersonaId, "serious")
        try bridge.dispatch(.setSpeakerVoice(speaker: speaker, voiceId: "openai:marin"))
        try bridge.dispatch(.selectLineupSpeaker(speaker))
        XCTAssertTrue(bridge.snapshot.voiceDrawer.isOpen)
        XCTAssertEqual(bridge.snapshot.voiceDrawer.voicePicker.currentVoiceId, "openai:marin")
        try bridge.dispatch(.followPlatformVoice(speaker))
        try bridge.dispatch(.selectSettingsTab(.personas))
        XCTAssertEqual(bridge.snapshot.settings.activeTab, .personas)

        try bridge.dispatchCredentialAction(.saveVoiceKey(provider: .gemini, secret: "test-key-123"))
        let geminiRow = bridge.snapshot.settings.voices.providers.first { $0.provider == .gemini }
        XCTAssertEqual(geminiRow?.connectionState.state, "verified")
    }

    func testSuzuGlyphRendersFiveDistinct18PtTemplateImagesAndStatusMetadata() throws {
        var bitmaps: [[UInt8]] = []
        for state in SuzuBellState.allCases {
            let img = SuzuGlyph.image(for: state)
            XCTAssertTrue(img.isTemplate)
            XCTAssertEqual(img.size, NSSize(width: 18, height: 18))
            let alpha = SuzuGlyph.renderAlphaBitmap(for: state)
            XCTAssertEqual(alpha.count, 36 * 36)
            XCTAssertTrue(alpha.contains { $0 > 0 }, "Bitmap for \(state) should not be empty")
            for existing in bitmaps {
                XCTAssertNotEqual(alpha, existing, "State \(state) must render a distinct glyph bitmap")
            }
            bitmaps.append(alpha)
        }

        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        let status = SuzuStatusController(installInSystemStatusBar: false, onActivate: {})
        status.update(with: bridge.snapshot.menuBar)
        XCTAssertEqual(status.lastAccessibilityIdentifier, "menuIcon")
        XCTAssertEqual(status.lastAccessibilityLabel, "VibeBuddy")
        XCTAssertEqual(status.lastAccessibilityValue, "安静待命")
        XCTAssertEqual(status.lastRenderedTitle, "")
        XCTAssertNil(status.statusItem)

        let speaker = SpeakerIdentity(source: "codex", sessionId: "project:/Users/dev/sonori")
        try bridge.dispatch(.setPaused(true))
        try bridge.dispatch(
            .ingestReport(
                reportId: "rep-pending",
                speaker: speaker,
                isOpening: false,
                bodyText: "Queue item",
                occurredAtSecs: 1_700_000_200
            )
        )
        try bridge.dispatch(.setPaused(false))
        status.update(with: bridge.snapshot.menuBar)
        XCTAssertEqual(status.lastState, .pending)
        XCTAssertEqual(status.lastPendingCount, 1)
        XCTAssertEqual(status.lastRenderedTitle, " 1")
        XCTAssertEqual(status.lastAccessibilityValue, "等待播报，待播 1 条")
        try bridge.dispatch(.setShowMenuBar(false))
        status.update(with: bridge.snapshot.menuBar)
        try bridge.dispatch(.setShowMenuBar(true))
        status.update(with: bridge.snapshot.menuBar)
        XCTAssertNil(status.statusItem)
    }

    func testMenuBarIconReturnsAfterHidingAndStillOpensThePanel() throws {
        _ = NSApplication.shared
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }
        let status = SuzuStatusController {
            bridge.send(.toggleMenuPanel)
        }
        defer {
            if let item = status.statusItem {
                NSStatusBar.system.removeStatusItem(item)
            }
        }

        status.update(with: bridge.snapshot.menuBar)
        let initialItem = try XCTUnwrap(status.statusItem)
        let initialButton = try XCTUnwrap(initialItem.button)
        XCTAssertTrue(initialItem.isVisible)
        XCTAssertEqual(initialButton.image?.size, NSSize(width: 18, height: 18))
        XCTAssertTrue(initialButton.image?.isTemplate == true)

        try bridge.dispatch(.setShowMenuBar(false))
        status.update(with: bridge.snapshot.menuBar)
        XCTAssertNil(status.statusItem)

        try bridge.dispatch(.setShowMenuBar(true))
        status.update(with: bridge.snapshot.menuBar)
        let restoredItem = try XCTUnwrap(status.statusItem, "Showing the menu bar must restore the removed status item")
        let restoredButton = try XCTUnwrap(restoredItem.button)
        XCTAssertTrue(restoredItem.isVisible)
        XCTAssertEqual(restoredButton.image?.size, NSSize(width: 18, height: 18))
        XCTAssertTrue(restoredButton.image?.isTemplate == true)
        XCTAssertEqual(restoredButton.accessibilityIdentifier(), "menuIcon")
        XCTAssertEqual(restoredButton.accessibilityValue() as? String, "安静待命")

        status.update(with: bridge.snapshot.menuBar)
        XCTAssertTrue(status.statusItem === restoredItem)
        XCTAssertFalse(bridge.snapshot.menuBar.isPanelOpen)
        restoredButton.performClick(nil)
        XCTAssertTrue(bridge.snapshot.menuBar.isPanelOpen)
    }

    func testRuntimeWakeupFdPushesEventsToBridgeWithoutTimerPolling() throws {
        _ = NSApplication.shared
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }

        try bridge.dispatch(.setPlatformEnabled(platformId: "codex", enabled: true))
        bridge.startPolling()
        defer { bridge.stopPolling() }

        let exp = expectation(description: "Snapshot updated via push wakeup")
        var fulfilled = false
        let token = bridge.observeSnapshots(emitInitial: true) { snapshot in
            if !fulfilled, snapshot.recentDeliveries.first(where: { $0.reportId == "rep-wakeup-1" })?.playbackState == .played {
                fulfilled = true
                exp.fulfill()
            }
        }
        defer { token.cancel() }

        try bridge.dispatch(
            .ingestReport(
                reportId: "rep-wakeup-1",
                speaker: SpeakerIdentity(source: "codex", sessionId: "project:/Users/dev/wakeup"),
                isOpening: false,
                bodyText: "异步唤醒验证。",
                occurredAtSecs: 1_700_009_000
            )
        )
        wait(for: [exp], timeout: 2.0)
        XCTAssertEqual(bridge.snapshot.recentDeliveries.first?.playbackState, .played)
    }

    func testIncrementalSurfacePatchReconcilesHiddenLineupAndRetainsLicenseTextAcrossSettingsToggles() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }

        XCTAssertEqual(bridge.snapshot.settings.about.licenseText?.contains("MIT"), true)
        XCTAssertEqual(bridge.settingsStore.value.settings.about.licenseText?.contains("MIT"), true)

        for idx in 0..<25 {
            let spk = SpeakerIdentity(source: "codex", sessionId: "project:/Users/dev/hidden-\(idx)")
            try bridge.dispatch(.setSpeakerRate(speaker: spk, rateMilli: UInt16(1000 + (idx % 4) * 50)))
        }
        XCTAssertEqual(bridge.lineupStore.emissionCount, 0)

        let targetSpeaker = SpeakerIdentity(source: "codex", sessionId: "project:/Users/dev/hidden-12")
        try bridge.dispatch(.setSpeakerVoice(speaker: targetSpeaker, voiceId: "openai:marin"))
        XCTAssertEqual(bridge.lineupStore.emissionCount, 0)

        try bridge.dispatch(.toggleQuiet(true))
        XCTAssertEqual(bridge.snapshot.menuBar.bellState, .doNotDisturb)
        XCTAssertEqual(bridge.snapshot.menuBar.personaChips?.count, 7)
        XCTAssertEqual(bridge.lineupStore.emissionCount, 0)
        XCTAssertEqual(bridge.settingsStore.emissionCount, 0)

        try bridge.dispatch(.setGlobalPersona("serious"))
        XCTAssertEqual(bridge.snapshot.menuBar.personaChips?.first(where: \.isSelected)?.id, "serious")
        XCTAssertEqual(bridge.lineupStore.emissionCount, 0)

        try bridge.dispatch(.openWindow(.settings))
        try bridge.dispatch(.setAutomaticSpeech(false))
        try bridge.dispatch(.selectSettingsTab(.about))
        XCTAssertFalse(bridge.snapshot.settings.general.automaticSpeech)
        XCTAssertEqual(bridge.snapshot.settings.activeTab, .about)
        XCTAssertEqual(bridge.snapshot.settings.about.licenseText?.contains("MIT"), true)
        XCTAssertEqual(bridge.settingsStore.value.settings.about.licenseText?.contains("MIT"), true)
        XCTAssertEqual(bridge.lineupStore.emissionCount, 0)

        try bridge.dispatch(.openWindow(.lineup))
        XCTAssertGreaterThan(bridge.lineupStore.emissionCount, 0)
        let card12 = bridge.lineupStore.value.lineupWall.speakers.first { $0.identity == targetSpeaker }
        XCTAssertEqual(card12?.voiceChipLabel.contains("openai:marin"), true)
    }

    func testOnboardingVoiceSelectionUpdatesVoiceItemsSelectedFlagWhenDrawerClosed() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true,"lineupPreview":true}"#)
        defer { bridge.shutdown() }

        try bridge.dispatch(.setDrawerVoiceSearch("gemini"))
        try bridge.dispatch(.closeVoiceDrawer)
        try bridge.dispatch(.closeWindow(.lineup))
        XCTAssertFalse(bridge.snapshot.voiceDrawer.isOpen)

        try bridge.dispatch(.openWindow(.onboarding))
        XCTAssertEqual(bridge.onboardingStore.value.voiceItems.count, 10)
        XCTAssertEqual(
            bridge.onboardingStore.value.voiceItems.filter(\.isSelected).map(\.voiceId),
            ["edge-tts:zh-CN-XiaoxiaoNeural"]
        )

        let codexPlatform = SpeakerIdentity.platformSpeaker("codex")
        try bridge.dispatch(.setSpeakerVoice(speaker: codexPlatform, voiceId: "openai:marin"))
        XCTAssertFalse(bridge.snapshot.voiceDrawer.isOpen)
        XCTAssertEqual(bridge.onboardingStore.value.model.selectedVoiceId, "openai:marin")
        XCTAssertEqual(
            bridge.onboardingStore.value.voiceItems.filter(\.isSelected).map(\.voiceId),
            ["openai:marin"]
        )
    }
}
