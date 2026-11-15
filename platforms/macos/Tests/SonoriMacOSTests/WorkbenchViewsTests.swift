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
        XCTAssertEqual(initialWall.platforms.count, 5)
        XCTAssertEqual(initialWall.selectedPlatformId, nil)
        XCTAssertEqual(initialWall.lifecycleFilter, .active)
        XCTAssertEqual(initialWall.windowSize, CGSize(width: 1180, height: 740))

        bridge.send(.selectLineupPlatform("antigravity"))
        bridge.send(.setLineupSearchQuery("重构"))
        let filteredWall = LineupWallViewModel(snapshot: bridge.snapshot)
        XCTAssertEqual(filteredWall.selectedPlatformId, "antigravity")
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
        XCTAssertEqual(drawer.targetBrandTile.id, "codex")
        XCTAssertEqual(drawer.tabs, [.voice, .announce, .sessions, .advanced])
        XCTAssertEqual(drawer.comboRows.count, 3)
        XCTAssertEqual(drawer.styleGroups.count, 2)
        XCTAssertEqual(drawer.styleGroups.map(\.category), [.editorial, .character])
        XCTAssertEqual(drawer.styleGroups[0].items.map(\.id), ["standard", "serious", "shape.action"])
        XCTAssertEqual(drawer.styleGroups[1].items.map(\.id), ["huola", "sajiao", "reviewer", "butler"])
        let allDrawerStyleIds = drawer.styleGroups.flatMap(\.items).map(\.id)
        XCTAssertFalse(allDrawerStyleIds.contains(where: { $0 == "coquettish" || $0 == "sultry" }))
        XCTAssertEqual(drawer.styleGroups[0].items.first(where: { $0.id == "standard" })?.axId, "preset.standard")

        let selectedStyleId: () -> String? = {
            bridge.snapshot.voiceDrawer.styleGroups.flatMap(\.items).first(where: \.isSelected)?.id
        }

        bridge.send(.setGlobalPersona("serious"))
        bridge.send(.setSpeakerPersona(speaker: target, personaId: "sajiao"))
        XCTAssertEqual(bridge.snapshot.settings.personas.globalPersonaId, "serious")
        XCTAssertEqual(selectedStyleId(), "sajiao")
        XCTAssertEqual(bridge.snapshot.voiceDrawer.comboRows.first(where: { $0.field == .persona })?.isOverridden, true)
        XCTAssertTrue(bridge.snapshot.voiceDrawer.sample.synthesisInstruction.contains("style=sajiao"))

        bridge.send(.setSpeakerPersona(speaker: target, personaId: "standard"))
        XCTAssertEqual(selectedStyleId(), "standard")

        bridge.send(.setSpeakerPersona(speaker: target, personaId: nil))
        XCTAssertEqual(selectedStyleId(), "serious")
        XCTAssertEqual(bridge.snapshot.voiceDrawer.comboRows.first(where: { $0.field == .persona })?.isOverridden, false)
        bridge.send(.setGlobalPersona(nil))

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
        bridge.send(.setCustomDeliveryCue(speaker: target, cue: "先说结论 "))
        bridge.send(.selectReadingShape(speaker: target, shape: .short))

        let updatedDrawer = LineupVoiceDrawerViewModel(snapshot: bridge.snapshot.voiceDrawer)
        XCTAssertEqual(updatedDrawer.rateMultiplierText, "1.25×")
        XCTAssertEqual(updatedDrawer.volumePercentText, "85%")
        XCTAssertTrue(updatedDrawer.isMuted)
        XCTAssertEqual(updatedDrawer.deliveryCue, "先说结论 ")
        XCTAssertEqual(updatedDrawer.comboRows.first(where: { $0.field == .persona })?.isOverridden, true)
        XCTAssertEqual(updatedDrawer.comboRows.first(where: { $0.field == .persona })?.summaryLabel, "标准 · 先说结论")
        XCTAssertEqual(updatedDrawer.comboRows.first(where: { $0.field == .shape })?.summaryLabel, "简短")
        XCTAssertEqual(updatedDrawer.readingShape, .short)

        let platformTarget = SpeakerIdentity.platformSpeaker("codex")
        bridge.send(.setSpeakerPersona(speaker: platformTarget, personaId: "serious"))
        bridge.send(.setCustomDeliveryCue(speaker: platformTarget, cue: "平台级约束"))
        bridge.send(.setSpeakerPersona(speaker: target, personaId: nil))
        XCTAssertEqual(bridge.snapshot.voiceDrawer.deliveryCue, "平台级约束")
        bridge.send(.setSpeakerPersona(speaker: target, personaId: "huola"))
        XCTAssertEqual(bridge.snapshot.voiceDrawer.deliveryCue, "")
        bridge.send(.setSpeakerPersona(speaker: target, personaId: nil))
        bridge.send(.setCustomDeliveryCue(speaker: target, cue: ""))
        XCTAssertEqual(bridge.snapshot.voiceDrawer.deliveryCue, "")
        XCTAssertEqual(bridge.snapshot.voiceDrawer.comboRows.first(where: { $0.field == .persona })?.isOverridden, true)

        bridge.send(.setSpeakerPersona(speaker: target, personaId: nil))
        bridge.send(.setSpeakerPersona(speaker: platformTarget, personaId: nil))
        XCTAssertEqual(bridge.snapshot.voiceDrawer.deliveryCue, "")
        XCTAssertEqual(bridge.snapshot.voiceDrawer.comboRows.first(where: { $0.field == .persona })?.isOverridden, false)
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
        XCTAssertEqual(initialSettings.sidebarItems.count, 7)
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

        bridge.send(.setPlatformEnabled(platformId: "antigravity", enabled: true))
        bridge.send(.installPlatformHook(platformId: "antigravity"))
        let afterHook = ShellSettingsViewModel(snapshot: bridge.snapshot.settings)
        XCTAssertEqual(
            afterHook.platforms.items.first(where: { $0.id == "antigravity" })?.link.state,
            "watching"
        )
        bridge.send(.uninstallPlatformHook(platformId: "antigravity"))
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

        XCTAssertEqual(SummaryProvider.allCases.count, 4)
        bridge.send(.selectSummaryProvider(.gemini))
        bridge.send(.selectSummaryForm(.detailed))
        XCTAssertEqual(bridge.snapshot.settings.voices.summaryProvider, .gemini)
        XCTAssertEqual(bridge.snapshot.settings.voices.summaryForm, .detailed)

        XCTAssertFalse(bridge.snapshot.settings.announce.bulletin.decisionTriageEnabled)
        XCTAssertFalse(bridge.snapshot.settings.announce.bulletin.geminiDecisionKeyConfigured)
        bridge.send(.setDecisionTriageEnabled(true))
        XCTAssertTrue(bridge.snapshot.settings.announce.bulletin.decisionTriageEnabled)
        try bridge.dispatchCredentialAction(.saveVoiceKey(provider: .gemini, secret: "gm-test-key"))
        XCTAssertTrue(bridge.snapshot.settings.announce.bulletin.geminiDecisionKeyConfigured)
        try bridge.dispatchCredentialAction(.deleteVoiceKey(provider: .gemini))
        XCTAssertFalse(bridge.snapshot.settings.announce.bulletin.geminiDecisionKeyConfigured)

        bridge.send(.selectSettingsTab(.announce))
        bridge.send(.setQuietHours(enabled: true, startHour: 22, endHour: 7))
        bridge.send(.setPrefixMode(mode: .custom, customPrefix: "注意："))
        XCTAssertTrue(bridge.snapshot.settings.announce.quietHoursEnabled)
        XCTAssertEqual(bridge.snapshot.settings.announce.prefixMode, .custom)
        XCTAssertEqual(bridge.snapshot.settings.announce.customPrefix, "注意：")
        XCTAssertEqual(bridge.snapshot.settings.announce.bulletin.currentStyleTitle, "标准")

        bridge.send(.selectSettingsTab(.personas))
        XCTAssertEqual(bridge.snapshot.settings.personas.styleGroups.count, 2)
        bridge.send(.setGlobalPersona("reviewer"))
        bridge.send(.setBulletinStyle(prompt: "先报边界隐患 "))
        XCTAssertEqual(bridge.snapshot.settings.personas.stylePrompt, "先报边界隐患 ")
        XCTAssertEqual(bridge.snapshot.settings.announce.bulletin.currentStyleTitle, "毒舌主审 · 含补充要求")
        bridge.send(.setBulletinStyle(prompt: ""))
        bridge.send(.setGlobalPersona(nil))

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

        bridge.send(.setPlatformEnabled(platformId: "antigravity", enabled: true))
        XCTAssertEqual(
            bridge.snapshot.onboarding.sources.first(where: { $0.platformId == "antigravity" })?.enabled,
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
        bridge.send(.toggleQuiet(true))
        bridge.send(
            .ingestReport(
                reportId: "onboarding-sample-skipped",
                speaker: .platformSpeaker("codex"),
                isOpening: false,
                bodyText: "静音时跳过播报的测试回报",
                occurredAtSecs: 1_760_000_887
            )
        )
        let skippedSample = OnboardingViewModel(workbench: bridge.snapshot)
        XCTAssertEqual(skippedSample.currentStep, .report)
        XCTAssertTrue(skippedSample.hasReceivedReport)
        XCTAssertEqual(skippedSample.reportStatusHeadline, "已收到首条智能体回报（本次未朗读）")

        bridge.send(.toggleQuiet(false))
        bridge.send(.setPaused(true))
        bridge.send(
            .ingestReport(
                reportId: "onboarding-sample-test",
                speaker: .platformSpeaker("codex"),
                isOpening: false,
                bodyText: "测试首条回报",
                occurredAtSecs: 1_760_000_888
            )
        )
        let pausedSample = OnboardingViewModel(workbench: bridge.snapshot)
        XCTAssertEqual(pausedSample.reportStatusHeadline, "已收到首条智能体回报（当前已暂停播报）")

        let baseSnapshot = bridge.snapshot.onboarding
        let speaker = SpeakerIdentity.platformSpeaker("codex")
        let makeDelivery: (ReportPlaybackState) -> RecentDeliverySnapshot = { state in
            RecentDeliverySnapshot(
                reportId: "onboarding-sample-test",
                speaker: speaker,
                platformId: "codex",
                platformName: "Codex",
                speakerLabel: "Codex",
                bodyExcerpt: "测试首条回报",
                isOpening: false,
                occurredAtSecs: 1_760_000_888,
                playbackState: state
            )
        }
        XCTAssertEqual(
            OnboardingViewModel(snapshot: baseSnapshot, recentDeliveries: [makeDelivery(.queued)]).reportStatusHeadline,
            "已收到首条智能体回报（待播报）"
        )
        XCTAssertEqual(
            OnboardingViewModel(snapshot: baseSnapshot, recentDeliveries: [makeDelivery(.playing)]).reportStatusHeadline,
            "已收到首条智能体回报，正在播报"
        )
        XCTAssertEqual(
            OnboardingViewModel(snapshot: baseSnapshot, recentDeliveries: [makeDelivery(.played)]).reportStatusHeadline,
            "已收到首条智能体回报并完成播报"
        )
        XCTAssertEqual(
            OnboardingViewModel(snapshot: baseSnapshot, recentDeliveries: [makeDelivery(.failed)]).reportStatusHeadline,
            "已收到首条智能体回报，但播报失败"
        )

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

        let smokeLifetime = SonoriLaunchConfig(
            arguments: ["--ui-smoke-test", "--qa-lifetime-seconds", "1800"]
        )
        XCTAssertTrue(smokeLifetime.shouldRunResidentLoop)
        XCTAssertEqual(smokeLifetime.effectiveExitDelaySeconds, 1800.0)

        let smokeEqualsLifetime = SonoriLaunchConfig(
            arguments: ["--ui-smoke-test", "--qa-lifetime-seconds=1800"]
        )
        XCTAssertEqual(smokeEqualsLifetime.effectiveExitDelaySeconds, 1800.0)

        let headlessSmoke = SonoriLaunchConfig(arguments: ["--ui-smoke-test"])
        XCTAssertFalse(headlessSmoke.shouldRunResidentLoop)
    }

    func testLineupPlatformSwitchingIsolatesSurfaceStoresAndPreservesAllSpeakersCount() throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test","--lineup-preview"]}"#)
        defer { bridge.shutdown() }

        XCTAssertEqual(bridge.lineupStore.emissionCount, 0)
        XCTAssertEqual(bridge.settingsStore.emissionCount, 0)
        XCTAssertEqual(bridge.onboardingStore.emissionCount, 0)
        XCTAssertEqual(bridge.voiceDrawerStore.emissionCount, 0)
        XCTAssertEqual(bridge.menuBarPanelStore.emissionCount, 0)
        XCTAssertEqual(bridge.bulletinStore.emissionCount, 0)

        let baselineAllCount = LineupWallViewModel(snapshot: bridge.snapshot).allSpeakersCount
        XCTAssertGreaterThan(baselineAllCount, 0)

        bridge.send(.selectLineupPlatform("antigravity"))
        let antigravityVm = LineupWallViewModel(snapshot: bridge.snapshot)
        XCTAssertEqual(antigravityVm.selectedPlatformId, "antigravity")
        XCTAssertEqual(antigravityVm.allSpeakersCount, baselineAllCount)

        bridge.send(.selectLineupPlatform("codex"))
        let codexVm = LineupWallViewModel(snapshot: bridge.snapshot)
        XCTAssertEqual(codexVm.selectedPlatformId, "codex")
        XCTAssertEqual(codexVm.allSpeakersCount, baselineAllCount)

        bridge.send(.selectLineupPlatform(nil))
        let allVm = LineupWallViewModel(snapshot: bridge.snapshot)
        XCTAssertNil(allVm.selectedPlatformId)
        XCTAssertEqual(allVm.allSpeakersCount, baselineAllCount)

        XCTAssertEqual(bridge.lineupStore.emissionCount, 3)
        XCTAssertEqual(bridge.settingsStore.emissionCount, 0)
        XCTAssertEqual(bridge.onboardingStore.emissionCount, 0)
        XCTAssertEqual(bridge.voiceDrawerStore.emissionCount, 0)
        XCTAssertEqual(bridge.menuBarPanelStore.emissionCount, 0)
        XCTAssertEqual(bridge.bulletinStore.emissionCount, 0)
    }

    func testSvgPathCacheAndFastHexColorParser() {
        let initialCount = SVGPathParser.cachedCount
        let customPath = "M 0 0 L 10 0 L 10 10 Z"
        let firstCustom = SVGPathParser.path(customPath)
        let countAfterCustom = SVGPathParser.cachedCount
        let secondCustom = SVGPathParser.path(customPath)
        XCTAssertEqual(countAfterCustom, initialCount + 1)
        XCTAssertEqual(SVGPathParser.cachedCount, countAfterCustom)
        XCTAssertEqual(firstCustom, secondCustom)
        XCTAssertFalse(firstCustom.isEmpty)

        let firstOpenAI = SVGPathParser.path(BrandPaths.openai)
        let countAfterOpenAI = SVGPathParser.cachedCount
        let secondOpenAI = SVGPathParser.path(BrandPaths.openai)
        XCTAssertEqual(SVGPathParser.cachedCount, countAfterOpenAI)
        XCTAssertEqual(firstOpenAI, secondOpenAI)
        XCTAssertFalse(firstOpenAI.isEmpty)

        let expectedBlue = Color(.sRGB, red: Double(0x3B) / 255.0, green: Double(0x5B) / 255.0, blue: Double(0x7C) / 255.0, opacity: 1)
        let fallbackColor = Color(.sRGB, red: 0.43, green: 0.42, blue: 0.39, opacity: 1)
        XCTAssertEqual(CalmNativeTheme.color(hex: "#3B5B7C"), expectedBlue)
        XCTAssertEqual(CalmNativeTheme.color(hex: "3B5B7C"), expectedBlue)
        XCTAssertEqual(CalmNativeTheme.color(hex: "  #3b5b7c\n"), expectedBlue)
        XCTAssertNotEqual(expectedBlue, fallbackColor)
        XCTAssertEqual(CalmNativeTheme.color(hex: "invalid-hex-value"), fallbackColor)
        XCTAssertEqual(CalmNativeTheme.color(hex: "#3B5B7"), fallbackColor)
        XCTAssertEqual(CalmNativeTheme.color(hex: "#3B5B7C9"), fallbackColor)
        XCTAssertEqual(CalmNativeTheme.color(hex: ""), fallbackColor)
        XCTAssertEqual(CalmNativeTheme.color(hex: "# 3B5B7C"), fallbackColor)
    }
}
