import SwiftUI

public struct OnboardingViewModel: Equatable, Sendable {
    public let windowSize: CGSize = CalmNativeTheme.Size.onboardingWindow
    public let currentStep: OnboardingStep
    public let stepTitle: String
    public let steps: [OnboardingStep]
    public let previewSpeaker: SpeakerIdentity
    public let voiceTargetSpeaker: SpeakerIdentity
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
        self.previewSpeaker = snapshot.previewSpeaker
        if snapshot.previewSpeaker.source != "onboarding-preview" {
            self.voiceTargetSpeaker = snapshot.previewSpeaker
        } else {
            let preferredId = snapshot.sources.first(where: { $0.platformId == "codex" })?.platformId
                ?? snapshot.sources.first?.platformId
                ?? "codex"
            self.voiceTargetSpeaker = .platformSpeaker(preferredId)
        }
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
    @Environment(\.colorScheme) private var colorScheme

    public init(bridge: SonoriBridge) {
        self.bridge = bridge
    }

    public var body: some View {
        let surface = bridge.onboardingStore.value
        let vm = surface.model
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.lg) {
            if let errorMessage = bridge.lastErrorStore.value {
                BridgeErrorBanner(message: errorMessage) {
                    bridge.clearError()
                }
            }
            OnboardingWizardHeader(bridge: bridge, vm: vm)
            Divider().opacity(CalmNativeTheme.Opacity.border)
            ScrollView {
                VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
                    switch vm.currentStep {
                    case .sources:
                        OnboardingSourcesStepView(bridge: bridge, vm: vm)
                    case .voice:
                        OnboardingVoiceStepView(bridge: bridge, vm: vm, items: surface.voiceItems)
                    case .report:
                        OnboardingReportStepView(bridge: bridge, vm: vm)
                    }
                }
            }
            Divider().opacity(CalmNativeTheme.Opacity.border)
            OnboardingWizardFooter(bridge: bridge, currentStep: vm.currentStep)
        }
        .padding(CalmNativeTheme.Space.xl)
        .frame(minWidth: vm.windowSize.width, minHeight: vm.windowSize.height)
        .background(CalmNativeTheme.Surface.canvas(colorScheme))
    }
}
