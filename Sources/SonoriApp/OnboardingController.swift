import Foundation
import Combine
import SonoriCore

@MainActor final class OnboardingController: ObservableObject {
    enum Step: Int, CaseIterable { case sources, voice, report }
    @Published var step: Step = .sources
    @Published private(set) var message = ""
    private var offered = false
    let store: InboxStore
    private let voiceDirectory: VoiceDirectory
    init(store: InboxStore, voiceDirectory: VoiceDirectory = .shared) {
        self.store = store; self.voiceDirectory = voiceDirectory
    }
    func claimAutomaticPresentation() -> Bool {
        guard !offered, store.snapshot.shouldOfferOnboarding else { return false }
        offered = true; return true
    }
    func begin() {
        do {
            if store.snapshot.onboarding == nil { try store.update { $0.onboarding = OnboardingProgress() } }
            step = store.snapshot.onboarding?.agent == nil && store.snapshot.onboarding?.source == nil ? .sources : .report
        } catch { message = "引导状态未保存，请检查数据目录权限。" }
    }
    func isCompatible(_ profile: AgentProfile) -> Bool {
        let profile = store.resolvedProfile(profile)
        let voice = profile.voice.binding(profile.catalogVoice)
        let reading = (profile.reading ?? store.snapshot.milestoneReading ?? ReadingSettings()).resolved(for: voice.language)
        return reading.language != .voice && reading.language.accepts(voice.language, provider: voice.provider)
    }
    func confirmVoice(_ profile: AgentProfile) -> Bool {
        guard isCompatible(profile) else { message = "所选声音与朗读语言不兼容，请选择同语言声音，或先在摘要设置中调整默认朗读语言。"; return false }

        do {
            try voiceDirectory.ensureAvailable([LineupCatalog.voice(of: profile)])
            try store.update {
                guard let i = $0.agents.firstIndex(where: { $0.id == profile.id }) else { throw InboxFailure.missingAgent }
                $0.agents[i] = profile
                var progress = OnboardingProgress(); progress.agent = profile.id
                progress.baselineReportIDs = Set($0.reports.map(\.id)); $0.onboarding = progress
            }
            step = .report; message = ""; return true
        } catch { message = "声音和引导状态未保存。"; return false }
    }
    func confirmPlatformVoice(_ voice: VoiceProfile, source: String) -> Bool {
        guard Platform.named(source) != nil else { message = "请选择已接入的平台。"; return false }
        do {
            try voiceDirectory.ensureAvailable([LineupCatalog.voice(of: AgentProfile(id: .platformSpeaker(source), name: source, voice: voice))])
            try store.update { state in
                if state.sourcePreferences == nil { state.sourcePreferences = SourcePreferences() }
                if state.sourcePreferences?.defaults == nil { state.sourcePreferences?.defaults = [:] }
                var defaults = state.sourcePreferences?.defaults?[source] ?? PlatformDefaults()
                var standardVoice = voice; standardVoice.style = nil
                defaults.voice = standardVoice
                // The first audible report must use the voice the user just auditioned.
                defaults.automaticallySeparateVoices = false
                var reading = ReadingSettings(); reading.language = .original
                defaults.reading = reading
                var rule = MilestoneRule(); rule.announcement = .all; defaults.milestoneRule = rule
                state.sourcePreferences?.defaults?[source] = defaults
                var progress = OnboardingProgress(); progress.source = source
                progress.baselineReportIDs = Set(state.reports.map(\.id)); state.onboarding = progress
            }
            step = .report; message = ""; return true
        } catch { message = "声音和引导状态未保存。"; return false }
    }
    var firstNewReport: Report? { store.snapshot.onboarding?.firstNewReport(in: store.snapshot.reports, speaker: store.speaker(of:)) }
    var playbackStatus: String {
        guard let report = firstNewReport else { return "等待回报" }
        return switch report.playback {
        case .unplayed: "尚未播放"
        case .queued: "等待播放"
        case .playing: "正在播放"
        case .played: "播放已完成，请确认是否听到"
        case .skipped: "已跳过，请检查播报开关或静音设置"
        case .failed: "播放失败：" + (report.failure ?? "请检查声音设置")
        }
    }
    func finish() -> Bool {
        guard firstNewReport != nil else { message = "尚未收到所选说话者的新回报。"; return false }
        do { try store.update { $0.onboarding?.completed = true }; return true }
        catch { message = "完成状态未保存。"; return false }
    }
    func deferSetup() -> Bool {
        do { try store.update { if $0.onboarding == nil { $0.onboarding = OnboardingProgress() }; $0.onboarding?.deferred = true }; return true }
        catch { message = "稍后设置未保存。"; return false }
    }
}

/// First-run view of each platform's hook, so a new user sees why nothing arrives yet.
struct OnboardingHookStatus: Identifiable, Equatable {
    enum State: Equatable { case listener, missing, installed, pluginWaiting, pluginReceived }
    let platform: Platform
    let state: State
    let enabled: Bool
    var id: String { platform.id }
    var label: String {
        switch state {
        case .listener: enabled ? "只读监听新任务完成" : "未启用"
        case .missing: "未安装 Hook"
        case .installed: enabled ? "Hook 已安装" : "Hook 已安装 · 接收已关闭"
        case .pluginWaiting: enabled ? "等待 Cindy 回报" : "未启用"
        case .pluginReceived: enabled ? "已收到 Cindy 回报" : "接收已关闭"
        }
    }
    var isReady: Bool { enabled && (state == .installed || state == .listener || state == .pluginReceived) }
    var connectionHint: String {
        if platform.id == CindyHook.source { return "在 Cindy 导入 Sonori 插件" }
        return HookInstaller.hookFile(for: platform.id).map { "~/" + $0 } ?? "只读会话监听"
    }

    @MainActor static func scan(model: AppModel) -> [Self] {
        Platform.all.map { platform in
            let state: State
            if platform.id == CindyHook.source {
                state = model.store.snapshot.reports.contains { $0.agent.source == CindyHook.source } ? .pluginReceived : .pluginWaiting
            } else {
                state = HookInstaller.hookFile(for: platform.id) == nil ? .listener : model.hookInstalled(platform.id) ? .installed : .missing
            }
            return Self(platform: platform, state: state, enabled: model.sourceEnabled(platform.id))
        }
    }
    /// A neutral speaker for auditioning a system voice before any platform reported.
    static let previewIdentity = AgentIdentity(source: "onboarding-preview", accountScope: "local", stableAgentID: "preview")
}
