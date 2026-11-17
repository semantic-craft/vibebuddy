import AppKit
import Foundation
import Testing
@testable import SonoriMacOS

@Suite("Contract, Codable, and Fixed Behaviors")
@MainActor
struct SwiftTestingContractAndFixesTests {
    @Test("HostIntent encodes camelCase JSON matching Rust contract")
    func hostIntentEncodesCamelCase() throws {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys]

        let speaker = SpeakerIdentity(source: "codex", sessionId: "sess-1")
        let intents: [(HostIntent, [String])] = [
            (.previewSpeaker(speaker), [#""intent":"previewSpeaker""#, #""sessionId":"sess-1""#]),
            (.retryReport("rep-9"), [#""intent":"retryReport""#, #""reportId":"rep-9""#]),
            (.clearSearchFocus, [#""intent":"clearSearchFocus""#]),
            (.windowBecameKey(.settings), [#""intent":"windowBecameKey""#, #""window":"settings""#]),
            (.openSettingsTo(tab: .platforms, platformId: "codex"), [#""intent":"openSettingsTo""#, #""platformId":"codex""#, #""tab":"platforms""#]),
            (.openLineupTo(platformId: "antigravity"), [#""intent":"openLineupTo""#, #""platformId":"antigravity""#]),
            (.playbackStarted(reportId: "r1", generation: 3), [#""intent":"playbackTransition""#, #""reportId":"r1""#, #""transition":"started""#]),
            (.playbackFailed(reportId: "r2", generation: 4, reasonCode: "tts"), [#""reasonCode":"tts""#, #""transition":"failed""#]),
        ]

        for (intent, expectedFragments) in intents {
            let json = String(decoding: try encoder.encode(intent), as: UTF8.self)
            for fragment in expectedFragments {
                #expect(json.contains(fragment), "Missing \(fragment) in \(json)")
            }
        }
    }

    @Test("Blank credential returns SONORI_STATUS_ERR_VALIDATION and credential actions roundtrip")
    func credentialValidationAndSummaryKeys() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }

        #expect(throws: SonoriBridgeError.credentialValidationFailed) {
            try bridge.dispatchCredentialAction(.saveVoiceKey(provider: .openai, secret: "   "))
        }
        #expect(throws: SonoriBridgeError.credentialValidationFailed) {
            try bridge.dispatchCredentialAction(.saveSummaryKey(provider: .gemini, secret: ""))
        }

        try bridge.dispatchCredentialAction(.saveSummaryKey(provider: .qwen, secret: "sk-qwen-123"))
        #expect(bridge.snapshot.settings.voices.summaryProvider == .qwen)
        #expect(bridge.snapshot.settings.voices.summaryConnected)

        try bridge.dispatchCredentialAction(.deleteSummaryKey(provider: .qwen))
        try bridge.dispatchCredentialAction(.refreshCredentials)
    }

    @Test("UpdatePhaseSnapshot and InstallEligibilitySnapshot decode all variants and throw on unknown tags")
    func updateSnapshotDecodingAndStrictErrors() throws {
        let decoder = JSONDecoder()

        let phasePayloads: [(String, UpdatePhaseSnapshot)] = [
            (#"{"phase":"downloading","targetVersion":"0.20.0"}"#, .downloading(targetVersion: "0.20.0")),
            (#"{"phase":"verifying","targetVersion":"0.20.0"}"#, .verifying(targetVersion: "0.20.0")),
            (#"{"phase":"installing","targetVersion":"0.20.0"}"#, .installing(targetVersion: "0.20.0")),
            (
                #"{"phase":"readyToInstall","targetVersion":"0.20.0","stagedBundlePath":"/tmp/Sonori.app","releaseNotes":"notes","releaseUrl":"https://example.com"}"#,
                .readyToInstall(targetVersion: "0.20.0", stagedBundlePath: "/tmp/Sonori.app", releaseNotes: "notes", releaseUrl: "https://example.com")
            ),
            (
                #"{"phase":"updateAvailable","checkedAtSecs":42,"targetVersion":"0.20.0","publishedAt":null,"releaseNotes":"r","releaseUrl":"https://example.com","archiveAsset":{"name":"a.zip","downloadUrl":"https://example.com/a.zip","byteSize":10},"checksumAsset":{"name":"a.sha256","downloadUrl":"https://example.com/a.sha256","byteSize":64}}"#,
                .updateAvailable(
                    checkedAtSecs: 42,
                    targetVersion: "0.20.0",
                    publishedAt: nil,
                    releaseNotes: "r",
                    releaseUrl: "https://example.com",
                    archiveAsset: ReleaseAssetInfoSnapshot(name: "a.zip", downloadUrl: "https://example.com/a.zip", byteSize: 10),
                    checksumAsset: ReleaseAssetInfoSnapshot(name: "a.sha256", downloadUrl: "https://example.com/a.sha256", byteSize: 64)
                )
            ),
            (
                #"{"phase":"failed","message":"network","retryable":true,"occurredAtSecs":99}"#,
                .failed(message: "network", retryable: true, occurredAtSecs: 99)
            ),
        ]

        for (json, expected) in phasePayloads {
            let decoded = try decoder.decode(UpdatePhaseSnapshot.self, from: Data(json.utf8))
            #expect(decoded == expected)
        }

        #expect(throws: DecodingError.self) {
            try decoder.decode(UpdatePhaseSnapshot.self, from: Data(#"{"phase":"futureUnknownPhase"}"#.utf8))
        }
        #expect(throws: DecodingError.self) {
            try decoder.decode(InstallEligibilitySnapshot.self, from: Data(#"{"status":"futureUnknownStatus"}"#.utf8))
        }
    }

    @Test("CornerAnchor, QuietMode, and PlaybackPhase decode non-default cases")
    func coreSnapshotVariantsDecode() throws {
        let decoder = JSONDecoder()

        let anchor = try decoder.decode(
            CornerAnchor.self,
            from: Data(#"{"kind":"customNormalized","xMilli":250,"yMilli":750,"growDownward":true}"#.utf8)
        )
        #expect(anchor == .customNormalized(xMilli: 250, yMilli: 750, growDownward: true))

        let quiet = try decoder.decode(QuietMode.self, from: Data(#"{"mode":"timed","untilSecs":1700001000}"#.utf8))
        #expect(quiet == .timed(untilSecs: 1_700_001_000))

        let preparing = try decoder.decode(
            PlaybackPhase.self,
            from: Data(#"{"preparing":{"report_id":"r1","generation":2}}"#.utf8)
        )
        #expect(preparing == .preparing(reportId: "r1", generation: 2))

        let paused = try decoder.decode(PlaybackPhase.self, from: Data(#"{"paused":{"pending_count":4}}"#.utf8))
        #expect(paused == .paused(pendingCount: 4))

        let failed = try decoder.decode(
            PlaybackPhase.self,
            from: Data(#"{"failed":{"report_id":"r2","reason_code":"timeout"}}"#.utf8)
        )
        #expect(failed == .failed(reportId: "r2", reasonCode: "timeout"))
    }

    @Test("Localized enum titles are non-raw-value user-facing strings")
    func localizedEnumTitles() {
        #expect(StatusFilterId.all.title == "全部")
        #expect(StatusFilterId.inconsistent.title == "不一致")
        #expect(StatusFilterId.overLimit.title == "超限")
        #expect(StatusFilterId.unknown.title == "未知")

        #expect(PrefixMode.speakerName.title == "说话者名称")
        #expect(PrefixMode.platformProject.title == "平台 + 项目")
        #expect(PrefixMode.custom.title == "自定义前缀")

        #expect(OnboardingStep.sources.title == "1. 连接来源")
        #expect(OnboardingStep.voice.title == "2. 选择声音")
        #expect(OnboardingStep.report.title == "3. 接收首条回报")
    }

    @Test("Atomic navigation, search focus clear, keyWindow sync, and drawer isolation work end-to-end")
    func navigationFocusAndDrawerIsolation() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }
        let delegate = AppDelegate(
            bridge: bridge,
            activationPolicySink: RecordingActivationPolicySink(),
            installStatusItem: false,
            showWindowsOnScreen: false
        )

        try bridge.dispatch(.openLineupTo(platformId: "antigravity"))
        #expect(bridge.snapshot.visibleWindows.contains(.lineup))
        #expect(bridge.snapshot.lineupWall.selectedPlatformId == "antigravity")
        #expect(bridge.snapshot.keyWindow == .lineup)

        try bridge.dispatch(.triggerShortcut(.search))
        #expect(bridge.snapshot.lineupWall.isSearchFocused)
        try bridge.dispatch(.clearSearchFocus)
        #expect(!bridge.snapshot.lineupWall.isSearchFocused)

        let sessionSpeaker = SpeakerIdentity(source: "codex", sessionId: "session-alpha")
        try bridge.dispatch(.selectLineupSpeaker(sessionSpeaker))
        #expect(bridge.settingsStore.value.isVoiceDrawerOpen)
        #expect(bridge.settingsStore.value.voiceDrawerTarget == sessionSpeaker)
        #expect(bridge.settingsStore.value.voiceDrawerTarget != .platformSpeaker("codex"))

        try bridge.dispatch(.previewSpeaker(SpeakerIdentity.platformSpeaker("antigravity")))

        try bridge.dispatch(.openSettingsTo(tab: .platforms, platformId: "codex"))
        #expect(bridge.snapshot.visibleWindows.contains(.settings))
        #expect(bridge.snapshot.settings.activeTab == .platforms)
        #expect(bridge.snapshot.settings.platforms.inspectedPlatformId == "codex")
        #expect(bridge.snapshot.keyWindow == .settings)

        let lineupWindow = try #require(delegate.shellWindows[.lineup])
        delegate.windowDidBecomeKey(Notification(name: NSWindow.didBecomeKeyNotification, object: lineupWindow))
        #expect(bridge.snapshot.keyWindow == .lineup)
    }

    @Test("BulletinPanel 32pt drag switches notchBadge to cornerStack and CapsulePanel cancels auto-dismiss")
    func bulletinDragSurfaceSwitchAndCapsuleCancel() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true}"#)
        defer { bridge.shutdown() }
        try bridge.dispatch(.setBroadcastMode(.silentBulletin))
        try bridge.dispatch(.setPlatformEnabled(platformId: "codex", enabled: true))
        try bridge.dispatch(
            .ingestReport(
                reportId: "drag-rep-1",
                speaker: SpeakerIdentity(source: "codex", sessionId: "sess-drag"),
                isOpening: false,
                bodyText: "拖拽切换测试",
                occurredAtSecs: 1_700_003_000
            )
        )

        let bulletin = BulletinPanel(bridge: bridge)
        let metrics = ScreenDisplayMetrics(
            fullFrame: NSRect(x: 0, y: 0, width: 1512, height: 982),
            visibleFrame: NSRect(x: 0, y: 0, width: 1512, height: 944),
            safeTopInset: 38,
            auxLeftMaxX: 660,
            auxRightMinX: 852
        )
        bulletin.apply(snapshot: bridge.snapshot.bulletin, metrics: metrics, showOnScreen: false)
        #expect(bridge.snapshot.bulletin.surface == .notchBadge)

        bulletin.handleDragEnded(translation: CGSize(width: 40, height: 40))
        #expect(bridge.snapshot.bulletin.surface == .cornerStack)

        var dismissCount = 0
        let capsule = CapsulePanel(onDismissRequested: { dismissCount += 1 })
        capsule.apply(
            state: CapsulePanelState(
                isVisible: true,
                speakerTitle: "Codex",
                text: "Hello",
                sourcePlatform: "codex",
                dismissalGeneration: 1,
                shownAtSecs: 1_700_003_000
            ),
            visibleFrame: NSRect(x: 0, y: 0, width: 1200, height: 800),
            showOnScreen: false
        )
        capsule.apply(state: CapsulePanelState(isVisible: false), visibleFrame: nil, showOnScreen: false)
        #expect(!capsule.currentState.isVisible)
        #expect(dismissCount == 0)
    }

    @Test("OnboardingViewModel exposes previewSpeaker and canonical voiceTargetSpeaker")
    func onboardingViewModelPreviewSpeaker() throws {
        let bridge = try SonoriBridge(cliJson: #"{"uiSmokeTest":true,"onboardingPreview":true}"#)
        defer { bridge.shutdown() }

        let vm = OnboardingViewModel(workbench: bridge.snapshot)
        #expect(vm.previewSpeaker == bridge.snapshot.onboarding.previewSpeaker)
        #expect(vm.voiceTargetSpeaker == .platformSpeaker("codex"))

        try bridge.dispatch(.setSpeakerVoice(speaker: vm.voiceTargetSpeaker, voiceId: "openai:marin"))
        #expect(bridge.onboardingStore.value.model.selectedVoiceId == "openai:marin")
    }
}
