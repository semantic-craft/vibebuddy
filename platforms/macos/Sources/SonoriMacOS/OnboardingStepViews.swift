import SwiftUI

struct OnboardingWizardHeader: View {
    let bridge: SonoriBridge
    let vm: OnboardingViewModel

    var body: some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.sm) {
            HStack(spacing: 12) {
                ForEach(vm.steps, id: \.self) { step in
                    Button {
                        bridge.send(.advanceOnboardingStep(step))
                    } label: {
                        HStack(spacing: 6) {
                            Image(systemName: vm.currentStep == step ? "checkmark.circle.fill" : "circle")
                                .font(.system(size: 12))
                            Text(step.title)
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
}

struct OnboardingSourcesStepView: View {
    let bridge: SonoriBridge
    let vm: OnboardingViewModel
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
            if vm.showsCautionBanner {
                HStack(spacing: 8) {
                    Image(systemName: "exclamationmark.triangle.fill")
                        .foregroundStyle(.orange)
                        .accessibilityHidden(true)
                    Text("将修改本机智能体 Hook 配置。安装前会自动备份原配置，可随时一键卸载还原。")
                        .font(.system(size: 12))
                        .accessibilityIdentifier("sonori.onboarding.cautionBanner")
                }
                .padding(10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(
                    RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.base)
                        .fill(CalmNativeTheme.Surface.caution(colorScheme).opacity(0.16))
                )
            }

            ForEach(vm.sources, id: \.platformId) { row in
                HStack(spacing: 12) {
                    BrandTileView(spec: row.brandTile, size: 28)
                    Text(row.platformName)
                        .font(.system(size: 13, weight: .semibold))
                        .frame(width: CalmNativeTheme.Size.onboardingSourceLabelWidth, alignment: .leading)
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
                    .accessibilityIdentifier("sonori.onboarding.enable.\(row.platformId)")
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
            }
        }
    }
}

struct OnboardingVoiceStepView: View {
    let bridge: SonoriBridge
    let vm: OnboardingViewModel
    let items: [VoiceCatalogItemSnapshot]
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
            HStack {
                Text("当前已选默认音色：\(vm.selectedVoiceId)")
                    .font(.system(size: 13, weight: .medium))
                Spacer()
                Button("试听音色") {
                    bridge.send(.previewSpeaker(vm.voiceTargetSpeaker))
                }
                .controlSize(.small)
                .accessibilityIdentifier("sonori.onboarding.previewVoice")
            }
            ForEach(items, id: \.voiceId) { item in
                Button {
                    bridge.send(.setSpeakerVoice(speaker: vm.voiceTargetSpeaker, voiceId: item.voiceId))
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
}

struct OnboardingReportStepView: View {
    let bridge: SonoriBridge
    let vm: OnboardingViewModel
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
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
                        speaker: vm.voiceTargetSpeaker,
                        isOpening: false,
                        bodyText: "VibeBuddy 首次引导已完成，语音播报工作正常。",
                        occurredAtSecs: 1_760_000_999
                    )
                )
            }
            .controlSize(.regular)
            .accessibilityIdentifier("sonori.onboarding.injectSample")
        }
    }
}

struct OnboardingWizardFooter: View {
    let bridge: SonoriBridge
    let currentStep: OnboardingStep

    var body: some View {
        HStack {
            Button("稍后再说") {
                bridge.send(.deferOnboarding)
            }
            .accessibilityIdentifier("sonori.onboarding.later")

            Spacer()

            switch currentStep {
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
