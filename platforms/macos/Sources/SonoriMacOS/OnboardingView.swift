import SwiftUI

public struct OnboardingViewModel: Equatable, Sendable {
    public let windowSize: CGSize = CalmNativeTheme.Size.onboardingWindow
    public let currentStep: OnboardingStep
    public let stepTitle: String
    public let steps: [OnboardingStep]
    public let sources: [OnboardingSourceRowSnapshot]
    public let selectedVoiceId: String
    public let hasReadySource: Bool
    public let hasReceivedReport: Bool
    public let reportStatusIcon: String
    public let reportStatusHeadline: String
    public let reportStatusDetail: String
    public let showsCautionBanner: Bool
    public let isCompleted: Bool
    public let isDeferred: Bool

    public init(workbench: WorkbenchSnapshot) {
        self.init(
            snapshot: workbench.onboarding,
            nowPlaying: workbench.nowPlaying,
            recentDeliveries: workbench.recentDeliveries
        )
    }

    public init(
        snapshot: OnboardingSnapshot,
        nowPlaying: NowPlayingSnapshot? = nil,
        recentDeliveries: [RecentDeliverySnapshot] = []
    ) {
        self.currentStep = snapshot.currentStep
        self.stepTitle = snapshot.stepTitle
        self.steps = snapshot.steps
        self.sources = snapshot.sources
        self.selectedVoiceId = snapshot.selectedVoiceId
        self.hasReadySource = snapshot.hasReadySource
        self.hasReceivedReport = snapshot.hasReceivedReport
        let (icon, headline, detail) = Self.describeReportStatus(
            hasReceivedReport: snapshot.hasReceivedReport,
            nowPlaying: nowPlaying,
            latestDelivery: recentDeliveries.first
        )
        self.reportStatusIcon = icon
        self.reportStatusHeadline = headline
        self.reportStatusDetail = detail
        self.showsCautionBanner = snapshot.currentStep == .sources
        self.isCompleted = snapshot.isCompleted
        self.isDeferred = snapshot.isDeferred
    }

    private static func describeReportStatus(
        hasReceivedReport: Bool,
        nowPlaying: NowPlayingSnapshot?,
        latestDelivery: RecentDeliverySnapshot?
    ) -> (String, String, String) {
        guard hasReceivedReport else {
            return (
                "waveform.badge.magnifyingglass",
                "等待或注入首条示例智能体回报",
                "点击下方按钮可立即触发一条测试回报，检验通知胶囊与语音朗读是否工作正常。"
            )
        }
        if case .failed(_, let reason) = nowPlaying?.phase {
            return (
                "exclamationmark.triangle.fill",
                "已收到首条智能体回报，但播报失败",
                "播报失败原因：\(reason)"
            )
        }
        if case .speaking = nowPlaying?.phase {
            return (
                "speaker.wave.2.fill",
                "已收到首条智能体回报，正在播报",
                "测试回报已入队并开始语音播报，可留意通知胶囊与音频输出。"
            )
        }
        if case .preparing = nowPlaying?.phase {
            return (
                "waveform.badge.magnifyingglass",
                "已收到首条智能体回报，正在准备播报",
                "回报已进入收件箱，正在合成语音，请稍候。"
            )
        }
        if case .paused = nowPlaying?.phase {
            return (
                "pause.circle.fill",
                "已收到首条智能体回报（当前已暂停播报）",
                "回报已收到并暂存在播报队列，恢复播报后将继续朗读。"
            )
        }
        switch latestDelivery?.playbackState {
        case .played:
            return (
                "checkmark.seal.fill",
                "已收到首条智能体回报并完成播报",
                "回报已接收且完成语音播报，播报链路已验证。"
            )
        case .playing:
            return (
                "speaker.wave.2.fill",
                "已收到首条智能体回报，正在播报",
                "测试回报已开始语音播报，可留意通知胶囊与音频输出。"
            )
        case .failed:
            return (
                "exclamationmark.triangle.fill",
                "已收到首条智能体回报，但播报失败",
                "回报已进入收件箱，请检查语音服务商配置或系统状态页错误提示。"
            )
        case .skipped:
            return (
                "bell.badge.fill",
                "已收到首条智能体回报（本次未朗读）",
                "回报已进入收件箱，但因当前静音、勿扰或跳过策略未执行语音朗读。"
            )
        case .queued, .none:
            return (
                "tray.and.arrow.down.fill",
                "已收到首条智能体回报（待播报）",
                "回报已写入收件箱，等待语音引擎开始并完成播报。"
            )
        }
    }
}

public struct OnboardingView: View {
    public let bridge: SonoriBridge
    @ObservedObject private var store: SurfaceStore<OnboardingSurfaceState>
    @Environment(\.colorScheme) private var colorScheme

    public init(bridge: SonoriBridge) {
        self.bridge = bridge
        self._store = ObservedObject(wrappedValue: bridge.onboardingStore)
    }

    public var body: some View {
        let vm = store.value.model
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.lg) {
            wizardHeader(vm: vm)
            Divider().opacity(CalmNativeTheme.Opacity.border)
            ScrollView {
                VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
                    switch vm.currentStep {
                    case .sources:
                        sourcesStep(vm: vm)
                    case .voice:
                        voiceStep(vm: vm)
                    case .report:
                        reportStep(vm: vm)
                    }
                }
            }
            Divider().opacity(CalmNativeTheme.Opacity.border)
            wizardFooter(vm: vm)
        }
        .padding(CalmNativeTheme.Space.xl)
        .frame(minWidth: vm.windowSize.width, minHeight: vm.windowSize.height)
        .background(CalmNativeTheme.Surface.canvas(colorScheme))
        .accessibilityIdentifier("sonori.onboarding")
    }

    private func wizardHeader(vm: OnboardingViewModel) -> some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.sm) {
            HStack(spacing: 12) {
                ForEach(vm.steps, id: \.self) { step in
                    Button {
                        bridge.send(.advanceOnboardingStep(step))
                    } label: {
                        HStack(spacing: 6) {
                            Image(systemName: vm.currentStep == step ? "checkmark.circle.fill" : "circle")
                                .font(.system(size: 12))
                            Text(step.rawValue)
                                .font(.system(size: 13, weight: vm.currentStep == step ? .semibold : .regular))
                        }
                        .padding(.horizontal, 10)
                        .padding(.vertical, 6)
                        .background(
                            Capsule()
                                .fill(Color.primary.opacity(vm.currentStep == step ? CalmNativeTheme.Opacity.selected : 0.04))
                        )
                    }
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("sonori.onboarding.step.\(step.rawValue)")
                }
                Spacer()
            }
            Text(vm.stepTitle)
                .font(.system(size: 18, weight: .semibold))
        }
    }

    private func sourcesStep(vm: OnboardingViewModel) -> some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
            if vm.showsCautionBanner {
                HStack(spacing: 8) {
                    Image(systemName: "exclamationmark.triangle.fill")
                        .foregroundStyle(.orange)
                    Text("将修改本机智能体 Hook 配置。安装前会自动备份原配置，可随时一键卸载还原。")
                        .font(.system(size: 12))
                }
                .padding(10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(
                    RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.base)
                        .fill(CalmNativeTheme.Surface.caution(colorScheme))
                )
                .accessibilityIdentifier("sonori.onboarding.cautionBanner")
            }

            ForEach(vm.sources, id: \.platformId) { row in
                HStack(spacing: 12) {
                    BrandTileView(spec: row.brandTile, size: 28)
                    Text(row.platformName)
                        .font(.system(size: 13, weight: .semibold))
                        .frame(width: 110, alignment: .leading)
                    Text(row.hookStateLabel)
                        .font(.system(size: 12))
                        .foregroundStyle(.secondary)
                    Spacer()
                    Toggle(
                        "启用",
                        isOn: Binding(
                            get: { row.enabled },
                            set: { bridge.send(.setPlatformEnabled(platformId: row.platformId, enabled: $0)) }
                        )
                    )
                    .labelsHidden()
                    Button(row.hookState == .installed ? "已安装 Hook" : "安装 Hook") {
                        bridge.send(.installPlatformHook(platformId: row.platformId))
                    }
                    .controlSize(.small)
                    .accessibilityIdentifier("sonori.onboarding.hook.\(row.platformId)")
                }
                .padding(10)
                .background(
                    RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg)
                        .fill(CalmNativeTheme.Surface.card(colorScheme))
                )
                .accessibilityIdentifier("sonori.onboarding.source.\(row.platformId)")
            }
        }
    }

    private func voiceStep(vm: OnboardingViewModel) -> some View {
        let items = store.value.voiceItems
        return VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
            HStack {
                Text("当前已选默认音色：\(vm.selectedVoiceId)")
                    .font(.system(size: 13, weight: .medium))
                Spacer()
                Button("试听音色") {
                    bridge.send(.previewAnnouncementSample)
                }
                .controlSize(.small)
                .accessibilityIdentifier("sonori.onboarding.previewVoice")
            }
            ForEach(items, id: \.voiceId) { item in
                Button {
                    bridge.send(.setSpeakerVoice(speaker: .platformSpeaker("codex"), voiceId: item.voiceId))
                } label: {
                    HStack(spacing: 10) {
                        BrandTileView(spec: item.providerTile, size: 24)
                        Text(item.displayName)
                            .font(.system(size: 13, weight: vm.selectedVoiceId == item.voiceId ? .semibold : .regular))
                        Spacer()
                        Text(item.language)
                            .font(.system(size: 11))
                            .foregroundStyle(.secondary)
                        if vm.selectedVoiceId == item.voiceId {
                            Image(systemName: "checkmark.circle.fill")
                        }
                    }
                    .padding(10)
                    .background(
                        RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg)
                            .fill(CalmNativeTheme.Surface.card(colorScheme))
                    )
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("sonori.onboarding.voice.\(item.voiceId)")
            }
        }
    }

    private func reportStep(vm: OnboardingViewModel) -> some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
            HStack(spacing: 10) {
                Image(systemName: vm.reportStatusIcon)
                    .font(.system(size: 22))
                VStack(alignment: .leading, spacing: 4) {
                    Text(vm.reportStatusHeadline)
                        .font(.system(size: 14, weight: .semibold))
                    Text(vm.reportStatusDetail)
                        .font(.system(size: 12))
                        .foregroundStyle(.secondary)
                }
            }
            .padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg)
                    .fill(CalmNativeTheme.Surface.card(colorScheme))
            )

            Button("发送示例回报并试听") {
                bridge.send(
                    .ingestReport(
                        reportId: "onboarding-sample-1",
                        speaker: .platformSpeaker("codex"),
                        isOpening: false,
                        bodyText: "Sonori 首次引导已完成，语音播报工作正常。",
                        occurredAtSecs: 1_760_000_999
                    )
                )
            }
            .controlSize(.regular)
            .accessibilityIdentifier("sonori.onboarding.injectSample")
        }
    }

    private func wizardFooter(vm: OnboardingViewModel) -> some View {
        HStack {
            Button("稍后再说") {
                bridge.send(.deferOnboarding)
            }
            .accessibilityIdentifier("sonori.onboarding.later")

            Spacer()

            switch vm.currentStep {
            case .sources:
                Button("下一步：选声音") {
                    bridge.send(.advanceOnboardingStep(.voice))
                }
                .buttonStyle(.borderedProminent)
                .accessibilityIdentifier("sonori.onboarding.nextVoice")
            case .voice:
                Button("下一步：等待首条回报") {
                    bridge.send(.advanceOnboardingStep(.report))
                }
                .buttonStyle(.borderedProminent)
                .accessibilityIdentifier("sonori.onboarding.waitReport")
            case .report:
                Button("完成引导并打开阵容墙") {
                    bridge.send(.completeOnboarding)
                }
                .buttonStyle(.borderedProminent)
                .accessibilityIdentifier("sonori.onboarding.finish")
            }
        }
    }
}
