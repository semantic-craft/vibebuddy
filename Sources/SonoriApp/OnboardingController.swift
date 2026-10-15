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
            guard store.snapshot.connections.contains(where: { $0.identity == profile.id }) else {
                message = "请先确认此说话者的来源。"; return false
            }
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

/// First-run view of where each platform keeps its sessions, so a new user can see
/// why nothing is connected yet instead of facing an empty list.
struct OnboardingSourceStatus: Identifiable, Equatable {
    enum State: Equatable { case missing, empty, detected(Int) }
    let kind: SourceKind
    let path: String
    let state: State
    var id: String { kind.rawValue }
    var label: String {
        switch state {
        case .missing: "未检测到会话 · 目录不存在"
        case .empty: "未检测到会话"
        case .detected(let count): "已检测到 \(count) 个会话"
        }
    }
    var isDetected: Bool { if case .detected = state { true } else { false } }

    static func scan(roots: SourceRoots, sessionCounts: [String: Int], fileManager: FileManager = .default) -> [Self] {
        SourceKind.allCases.map { kind in
            let directory = roots.directory(kind)
            var isDirectory: ObjCBool = false
            let exists = fileManager.fileExists(atPath: directory.path, isDirectory: &isDirectory) && isDirectory.boolValue
            let count = sessionCounts[kind.rawValue] ?? 0
            let state: State = count > 0 ? .detected(count) : exists ? .empty : .missing
            return Self(kind: kind, path: displayPath(directory, home: roots.home), state: state)
        }
    }
    static func displayPath(_ url: URL, home: URL) -> String {
        let path = url.path, homePath = home.path
        return path.hasPrefix(homePath + "/") ? "~" + path.dropFirst(homePath.count) : path
    }
    /// A neutral speaker for auditioning a system voice before any platform is connected.
    static let previewIdentity = AgentIdentity(source: "onboarding-preview", accountScope: "local", stableAgentID: "preview")
}
