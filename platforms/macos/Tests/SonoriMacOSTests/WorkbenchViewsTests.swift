import AppKit
import SwiftUI
import XCTest
@testable import SonoriMacOS

@MainActor
final class WorkbenchViewsTests: XCTestCase {
    func testLineupWallAndVoiceDrawerViewModelsRoundtripIntentsAcrossFFI() throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test","--lineup-preview"]}"#)
        defer { bridge.shutdown() }

        let initialWall = LineupWallViewModel(snapshot: bridge.snapshot)
        XCTAssertEqual(initialWall.platforms.count, bridge.snapshot.settings.platforms.items.count)
        XCTAssertGreaterThanOrEqual(initialWall.platforms.count, 8)
        XCTAssertEqual(initialWall.selectedPlatformId, nil)
        XCTAssertEqual(initialWall.lifecycleFilter, .active)
        XCTAssertEqual(initialWall.windowSize, CGSize(width: 1180, height: 740))

        bridge.send(.selectLineupPlatform("claude-code"))
        bridge.send(.setLineupSearchQuery("重构"))
        let filteredWall = LineupWallViewModel(snapshot: bridge.snapshot)
        XCTAssertEqual(filteredWall.selectedPlatformId, "claude-code")
        XCTAssertEqual(filteredWall.searchQuery, "重构")

        bridge.send(.selectLineupPlatform(nil))
        bridge.send(.setLineupSearchQuery(""))
        bridge.send(.setLineupLifecycleFilter(.inactive))
        XCTAssertEqual(bridge.snapshot.lineupWall.lifecycleFilter, .inactive)
        bridge.send(.setLineupLifecycleFilter(.active))

        let target = SpeakerIdentity(source: "codex", sessionId: "session-alpha")
        bridge.send(.selectLineupSpeaker(target))
        let drawer = LineupVoiceDrawerViewModel(snapshot: bridge.snapshot.voiceDrawer)
        XCTAssertTrue(drawer.isOpen)
        XCTAssertEqual(drawer.targetSpeaker, target)
        XCTAssertEqual(drawer.tabs, [.voice, .announce, .sessions, .advanced])
        XCTAssertEqual(drawer.comboRows.count, 4)

        bridge.send(.toggleDrawerComboField(.persona))
        XCTAssertEqual(bridge.snapshot.voiceDrawer.expandedComboField, .persona)
        bridge.send(.toggleDrawerComboField(.voice))
        XCTAssertEqual(bridge.snapshot.voiceDrawer.expandedComboField, .voice)

        bridge.send(.setDrawerVoiceSearch("Marin"))
        XCTAssertEqual(bridge.snapshot.voiceDrawer.voicePicker.searchQuery, "Marin")
        bridge.send(.setDrawerVoiceSearch(""))

        bridge.send(.setSpeakerRate(speaker: target, rateMilli: 1250))
        bridge.send(.setSpeakerVolume(speaker: target, volumeMilli: 850))
        bridge.send(.setSpeakerMuted(speaker: target, muted: true))
        bridge.send(.setCustomDeliveryCue(speaker: target, cue: "先说结论"))
        bridge.send(.selectReadingShape(speaker: target, shape: .short))

        let updatedDrawer = LineupVoiceDrawerViewModel(snapshot: bridge.snapshot.voiceDrawer)
        XCTAssertEqual(updatedDrawer.rateMultiplierText, "1.25×")
        XCTAssertEqual(updatedDrawer.volumePercentText, "85%")
        XCTAssertTrue(updatedDrawer.isMuted)
        XCTAssertEqual(updatedDrawer.deliveryCue, "先说结论")
        XCTAssertEqual(updatedDrawer.readingShape, .short)

        bridge.send(.applyQuickPreset(speaker: target, preset: .serious))
        XCTAssertEqual(bridge.snapshot.voiceDrawer.readingShape, .short)

        bridge.send(.followPlatformVoice(target))
        bridge.send(.closeVoiceDrawer)
        XCTAssertFalse(bridge.snapshot.voiceDrawer.isOpen)
    }

    func testShellSettingsViewModelNavigatesTabsPlatformDrilldownAndCredentials() throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test","--open-settings"]}"#)
        defer { bridge.shutdown() }

        let initialSettings = ShellSettingsViewModel(snapshot: bridge.snapshot.settings)
        XCTAssertEqual(initialSettings.windowSize, CGSize(width: 820, height: 620))
        XCTAssertEqual(initialSettings.sidebarItems.count, 6)
        XCTAssertEqual(initialSettings.voices.providers.count, 9)

        bridge.send(.setLaunchAtLogin(true))
        bridge.send(.setAutomaticSpeech(false))
        bridge.send(.setShowTopCapsule(false))
        XCTAssertTrue(bridge.snapshot.settings.general.launchAtLogin)
        XCTAssertFalse(bridge.snapshot.settings.general.automaticSpeech)
        XCTAssertFalse(bridge.snapshot.settings.general.showTopCapsule)

        bridge.send(.selectSettingsTab(.platforms))
        bridge.send(.inspectSettingsPlatform("codex"))
        let drilldown = ShellSettingsViewModel(snapshot: bridge.snapshot.settings)
        XCTAssertEqual(drilldown.activeTab, .platforms)
        XCTAssertEqual(drilldown.inspectedPlatform?.id, "codex")

        bridge.send(.setPlatformEnabled(platformId: "claude-code", enabled: true))
        bridge.send(.installPlatformHook(platformId: "claude-code"))
        let afterHook = ShellSettingsViewModel(snapshot: bridge.snapshot.settings)
        XCTAssertEqual(
            afterHook.platforms.items.first(where: { $0.id == "claude-code" })?.link.state,
            "watching"
        )
        bridge.send(.uninstallPlatformHook(platformId: "claude-code"))
        bridge.send(.inspectSettingsPlatform(nil))
        XCTAssertNil(bridge.snapshot.settings.platforms.inspectedPlatformId)

        bridge.send(.selectSettingsTab(.voices))
        try bridge.dispatchCredentialAction(.saveVoiceKey(provider: .openai, secret: "sk-test-123456"))
        let voicesAfterSave = ShellSettingsViewModel(snapshot: bridge.snapshot.settings).voices
        XCTAssertEqual(
            voicesAfterSave.providers.first(where: { $0.provider == .openai })?.hasStoredKey,
            true
        )
        try bridge.dispatchCredentialAction(.deleteVoiceKey(provider: .openai))

        bridge.send(.selectSummaryProvider(.gemini))
        bridge.send(.selectSummaryForm(.detailed))
        XCTAssertEqual(bridge.snapshot.settings.voices.summaryProvider, .gemini)
        XCTAssertEqual(bridge.snapshot.settings.voices.summaryForm, .detailed)

        bridge.send(.selectSettingsTab(.announce))
        bridge.send(.setAnnouncesTurnStart(true))
        bridge.send(.setQuietHours(enabled: true, startHour: 22, endHour: 7))
        bridge.send(.setPrefixMode(mode: .custom, customPrefix: "注意："))
        XCTAssertTrue(bridge.snapshot.settings.announce.announcesTurnStart)
        XCTAssertTrue(bridge.snapshot.settings.announce.quietHoursEnabled)
        XCTAssertEqual(bridge.snapshot.settings.announce.prefixMode, .custom)
        XCTAssertEqual(bridge.snapshot.settings.announce.customPrefix, "注意：")

        bridge.send(.selectSettingsTab(.status))
        bridge.send(.selectStatusFilter(.inconsistent))
        let filteredStatus = ShellSettingsViewModel(snapshot: bridge.snapshot.settings)
        XCTAssertEqual(filteredStatus.status.activeFilter, .inconsistent)
    }

    func testOnboardingViewModelProgressesThroughThreeSteps() throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test","--onboarding-preview"]}"#)
        defer { bridge.shutdown() }

        let initial = OnboardingViewModel(snapshot: bridge.snapshot.onboarding)
        XCTAssertEqual(initial.windowSize, CGSize(width: 720, height: 620))
        XCTAssertEqual(initial.currentStep, .sources)
        XCTAssertEqual(initial.steps.count, 3)
        XCTAssertTrue(initial.showsCautionBanner)

        bridge.send(.setPlatformEnabled(platformId: "claude-code", enabled: true))
        XCTAssertEqual(
            bridge.snapshot.onboarding.sources.first(where: { $0.platformId == "claude-code" })?.enabled,
            true
        )

        bridge.send(.advanceOnboardingStep(.voice))
        bridge.send(
            .setSpeakerVoice(
                speaker: .platformSpeaker("codex"),
                voiceId: "openai:marin"
            )
        )
        XCTAssertEqual(bridge.snapshot.onboarding.currentStep, .voice)
        XCTAssertEqual(bridge.snapshot.onboarding.selectedVoiceId, "openai:marin")

        bridge.send(.advanceOnboardingStep(.report))
        bridge.send(
            .ingestReport(
                reportId: "onboarding-sample-test",
                speaker: .platformSpeaker("codex"),
                isOpening: false,
                bodyText: "测试首条回报",
                occurredAtSecs: 1_760_000_888
            )
        )
        let afterSample = OnboardingViewModel(snapshot: bridge.snapshot.onboarding)
        XCTAssertEqual(afterSample.currentStep, .report)
        XCTAssertTrue(afterSample.hasReceivedReport)

        bridge.send(.completeOnboarding)
        XCTAssertTrue(bridge.snapshot.onboarding.isCompleted)
    }

    func testAppDelegateMountsDefaultWorkbenchViewsAndLaunchConfigParsesArgs() throws {
        let bridge = try SonoriBridge(
            cliJson: #"{"args":["--ui-smoke-test","--lineup-preview","--open-settings","--onboarding-preview"]}"#
        )
        defer { bridge.shutdown() }

        let sink = RecordingActivationPolicySink()
        let delegate = AppDelegate(
            bridge: bridge,
            activationPolicySink: sink,
            installStatusItem: false,
            showWindowsOnScreen: false
        )
        delegate.reconcile(with: bridge.snapshot)

        for kind in [ShellWindowId.lineup, .settings, .onboarding] {
            let window = try XCTUnwrap(delegate.shellWindows[kind])
            XCTAssertNotNil(window.contentView)
            window.contentView?.layoutSubtreeIfNeeded()
        }

        let smokeShort = SonoriLaunchConfig(
            arguments: ["--ui-smoke-test", "--qa-lifetime-seconds", "1800"],
            environment: [:]
        )
        XCTAssertTrue(smokeShort.shouldRunResidentLoop)
        XCTAssertEqual(smokeShort.effectiveExitDelaySeconds, 3.5)

        let smokeHold = SonoriLaunchConfig(
            arguments: ["--ui-smoke-test", "--qa-lifetime-seconds=1800"],
            environment: ["SONORI_QA_HOLD_FULL": "1"]
        )
        XCTAssertEqual(smokeHold.effectiveExitDelaySeconds, 1800.0)

        let headlessSmoke = SonoriLaunchConfig(arguments: ["--ui-smoke-test"], environment: [:])
        XCTAssertFalse(headlessSmoke.shouldRunResidentLoop)
    }
}
