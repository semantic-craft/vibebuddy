import AppKit

@MainActor
func sourceStep(_ vm: OnboardingViewModel, bridge: SonoriBridge) -> [NSView] {
    var views: [NSView] = []
    if vm.showsCautionBanner {
        let caution = CalmNativeTheme.Surface.caution
        let warning = row([
            symbol("exclamationmark.triangle.fill", color: caution),
            label("将修改本机智能体 Hook 配置。安装前会自动备份原配置，可随时一键卸载还原。", lines: 0,
                  id: "sonori.onboarding.cautionBanner")
        ], inset: 10)
        warning.decorate(caution.withAlphaComponent(0.16))
        views.append(warning)
    }
    for item in vm.sources {
        let id = item.platformId
        let enable = toggle("启用", item.enabled, "sonori.onboarding.enable.\(id)") {
            bridge.send(.setPlatformEnabled(platformId: id, enabled: $0))
        }
        enable.setAccessibilityLabel("启用 \(item.platformName)")
        let hook = button(item.hookState == .installed ? "已安装 Hook" : "安装 Hook", "sonori.onboarding.hook.\(id)") {
            bridge.send(.installPlatformHook(platformId: id))
        }
        views.append(card([row([
            BrandTileView(spec: item.brandTile, size: 28),
            heading(item.platformName, 13).sized(width: CalmNativeTheme.Size.onboardingSourceLabelWidth),
            detail(item.hookStateLabel), spring(), enable, hook
        ], gap: 12)]))
    }
    return views
}

@MainActor
func voiceStep(_ vm: OnboardingViewModel, items: [VoiceCatalogItemSnapshot], bridge: SonoriBridge) -> [NSView] {
    let speaker = vm.voiceTargetSpeaker
    let preview = button("试听音色", "sonori.onboarding.previewVoice") { bridge.send(.previewSpeaker(speaker)) }
    var views: [NSView] = [row([label("当前已选默认音色：\(vm.selectedVoiceId)"), spring(), preview])]
    for item in items {
        let voice = voiceChoice(item, selected: vm.selectedVoiceId == item.voiceId, id: "sonori.onboarding.voice.\(item.voiceId)") {
            bridge.send(.setSpeakerVoice(speaker: speaker, voiceId: item.voiceId))
        }
        views.append(card([voice], inset: 6))
    }
    return views
}

@MainActor
func reportStep(_ vm: OnboardingViewModel, bridge: SonoriBridge) -> [NSView] {
    let message = column([heading(vm.reportStatusHeadline, 14), detail(vm.reportStatusDetail)])
    let sample = button("发送示例回报并试听", "sonori.onboarding.injectSample") {
        bridge.send(.ingestReport(reportId: "onboarding-sample-1", speaker: vm.voiceTargetSpeaker, isOpening: false,
                                  bodyText: "VibeBuddy 首次引导已完成，语音播报工作正常。", occurredAtSecs: 1_760_000_999))
    }
    return [card([row([symbol(vm.reportStatusIcon, size: 22), message])], inset: 14), row([sample, spring()])]
}

@MainActor
func wizardActions(_ step: OnboardingStep, bridge: SonoriBridge) -> [NSView] {
    let later = button("稍后再说", "sonori.onboarding.later") { bridge.send(.deferOnboarding) }
    let next: NSButton
    switch step {
    case .sources:
        next = button("下一步：选声音", "sonori.onboarding.nextVoice") { bridge.send(.advanceOnboardingStep(.voice)) }
    case .voice:
        next = button("下一步：等待首条回报", "sonori.onboarding.waitReport") { bridge.send(.advanceOnboardingStep(.report)) }
    case .report:
        next = button("完成引导并打开阵容墙", "sonori.onboarding.finish") { bridge.send(.completeOnboarding) }
    }
    next.keyEquivalent = "\r"
    return [later, spring(), next]
}
