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
            step = store.snapshot.onboarding?.agent == nil ? .sources : .report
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
    var firstNewReport: Report? { store.snapshot.onboarding?.firstNewReport(in: store.snapshot.reports) }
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
    enum State: Equatable { case plugin, missing, installed }
    let platform: Platform
    let state: State
    let enabled: Bool
    var id: String { platform.id }
    var label: String {
        switch state {
        case .plugin: enabled ? "由 dsh 插件接入" : "未启用"
        case .missing: "未安装 Hook"
        case .installed: enabled ? "Hook 已安装" : "Hook 已安装 · 接收已关闭"
        }
    }
    var isReady: Bool { state == .installed && enabled || state == .plugin && enabled }

    @MainActor static func scan(model: AppModel) -> [Self] {
        Platform.all.map { platform in
            let state: State = HookInstaller.hookFile(for: platform.id) == nil ? .plugin : model.hookInstalled(platform.id) ? .installed : .missing
            return Self(platform: platform, state: state, enabled: model.sourceEnabled(platform.id))
        }
    }
    /// A neutral speaker for auditioning a system voice before any platform reported.
    static let previewIdentity = AgentIdentity(source: "onboarding-preview", accountScope: "local", stableAgentID: "preview")
}
