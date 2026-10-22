import AppKit
import SonoriCore
import Combine

@MainActor final class AppModel: ObservableObject {
    let capsule = CapsuleController()
    @Published private(set) var scheduledDoNotDisturb = false
    @Published var manualDoNotDisturb = false {
        didSet {
            player.doNotDisturb = manualDoNotDisturb
            if manualDoNotDisturb { capsule.hide() } else { muteTask?.cancel(); muteUntil = nil }
        }
    }
    /// When the menu bar's timed mute (「静音 15 分钟」) lifts; nil while 勿扰 is off or untimed.
    @Published private(set) var muteUntil: Date?
    private var muteTask: Task<Void, Never>?
    static let temporaryMute: TimeInterval = 15 * 60
    var quietMode: QuietMode { manualDoNotDisturb ? muteUntil.map { .timed(until: $0) } ?? .manual : .off }
    /// 勿扰 for a fixed while: reports keep arriving and queue, nothing plays until it lifts.
    /// 勿扰 switched on by hand has no end, and the timed mute must not quietly give it one (#306).
    func muteTemporarily(for duration: TimeInterval = AppModel.temporaryMute, now: Date = .now) {
        guard quietMode != .manual else { return }
        muteTask?.cancel()
        let until = now.addingTimeInterval(duration)
        manualDoNotDisturb = true
        muteUntil = until
        muteTask = Task { [weak self] in
            try? await Task.sleep(for: .seconds(duration))
            guard !Task.isCancelled, let self, self.muteUntil == until else { return }
            self.manualDoNotDisturb = false
        }
    }
    func endTemporaryMute() { manualDoNotDisturb = false }
    let store: InboxStore
    var statusDashboard: StatusDashboard?
    var hookListener: HookListener?
    var grokBotWatcher: GrokBotWatcher?
    var herdrWatcher: HerdrWatcher?

    var dshReception: DSHFileReception?
    var dshReceptionAllowed = false
    var dshReceptionGeneration = UUID()
    @Published var dshStatus = "未启用只读监听"
    @Published var hookStatus = "Hook 接收未启动"
    /// Platforms whose hook file holds Sonori's entries, published so 设置 › 平台 and the panel redraw on
    /// install and removal (#310). `refreshInstalledHooks()` is the only writer and reads the disk.
    @Published private(set) var installedHooks: Set<String> = []
    let onboarding: OnboardingController
    let loginItem: LoginItemController
    let voiceDirectory: VoiceDirectory
    let voiceServices: VoiceServices
    let player: PlaybackController
    /// An action's outcome, shown where the action happened for `noticeLifetime` and then cleared
    /// (#322), so every surface falls back to its standing state; the receive standing has its own
    /// places (`PlatformLink`). Replacing it restarts the clock.
    @Published var notice = "" { didSet { expireNotice() } }
    var noticeLifetime: Duration = .seconds(6)
    private var noticeExpiry: Task<Void, Never>?
    private func expireNotice() {
        noticeExpiry?.cancel()
        guard !notice.isEmpty else { return }
        noticeExpiry = Task { [weak self, lifetime = noticeLifetime] in
            guard (try? await Task.sleep(for: lifetime)) != nil else { return }
            self?.notice = ""
        }
    }
    private var subscriptions = Set<AnyCancellable>()
    var hookPreviewObserver: AnyCancellable?
    var lastHookPreviewResult = "listener"
    /// Isolated hook preview only: the prefix or introduction each played report opened with.
    var hookPreviewSpoken: [[String: Any]] = []
    /// Where the agents keep their hook files; isolated instances point it at a fixture folder.
    let sourceRoots: SourceRoots
    private var task: Task<Void, Never>?
    /// `housekeeping` runs the 3 s loop (playback pump, quiet hours, session cleanup); tests that
    /// drive the store themselves turn it off.
    init(store: InboxStore, housekeeping: Bool = true, voiceServices: VoiceServices = VoiceServices(), voiceDirectory: VoiceDirectory = .shared,
         sourceRoots: SourceRoots = SourceRoots(home: FileManager.default.homeDirectoryForCurrentUser)) {
        self.voiceDirectory = voiceDirectory
        self.onboarding = OnboardingController(store: store, voiceDirectory: voiceDirectory)
        self.loginItem = LoginItemController.live()
        self.store = store; self.voiceServices = voiceServices; player = HookPipelineFixture.enabled ? HookPipelineFixture.player(store: store) : PlaybackController(store: store, services: voiceServices)
        self.sourceRoots = sourceRoots
        voiceDirectory.objectWillChange.sink { [weak self] in self?.objectWillChange.send() }.store(in: &subscriptions)
        voiceServices.ledger = store
        voiceServices.personaCatalog = PersonaLibrary.shared.catalog; store.personas = PersonaLibrary.shared.catalog
        PersonaLibrary.shared.$catalog.dropFirst().sink { [weak voiceServices, weak store] in voiceServices?.personaCatalog = $0; store?.personas = $0 }.store(in: &subscriptions)
        scheduledDoNotDisturb = store.snapshot.isQuiet(at: .now)
        store.availableVoices = { voiceDirectory.snapshot.entries.map { store.defaultVoice.binding($0.binding) } }
        // Pinning a project speaker keeps its sessions' reports, as pinning a platform speaker does.
        store.isPinned = { ShellPreferences.shared.isPinned($0) }
        // Migration: one speaker per platform. Session profiles stay stored.
        try? store.ensurePlatformSpeakers()
        // `$snapshot` publishes before the store changes, so the new value is passed along.
        store.$snapshot.map { ($0.sourcePreferences ?? SourcePreferences()).isEnabled(platform: GrokBotCache.source) }.removeDuplicates()
            .sink { [weak self] in self?.syncGrokBotWatcher(enabled: $0) }.store(in: &subscriptions)
        store.$snapshot.map { ($0.sourcePreferences ?? SourcePreferences()).isEnabled(platform: HerdrFeed.source) }.removeDuplicates()
            .sink { [weak self] in self?.syncHerdrWatcher(enabled: $0) }.store(in: &subscriptions)
        player.onReportPlayback = { [weak self] job in
            guard let self, !self.manualDoNotDisturb, !self.store.snapshot.isQuiet(at: .now),
                  ShellPreferences.runtimeDefaults.object(forKey: "showTopCapsule") as? Bool ?? true else { return }
            let voiceName = job.catalogVoice?.name ?? LineupCatalog.voiceName(job.voice)
            self.capsule.show(name: "\(job.name) · \(job.tier == .cue ? "提示音" : voiceName)", text: (job.tier == .cue ? "" : "里程碑 · ") + (self.store.snapshot.reports.first(where: { $0.id == job.reportID })?.title ?? "新回报"), source: self.store.snapshot.reports.first(where: { $0.id == job.reportID })?.agent.source, player: self.player)
        }
        guard housekeeping else { return }
        task = Task { [weak self] in
            var lastCleanup = Date.distantPast
            while !Task.isCancelled {
                if let self {
                    let now = Date.now
                    let quiet = self.store.snapshot.isQuiet(at: now)
                    if self.scheduledDoNotDisturb != quiet { self.scheduledDoNotDisturb = quiet }
                    if quiet { self.capsule.hide() }
                    self.player.pump()
                    // Day-scale lifecycle: once a minute is plenty.
                    if now.timeIntervalSince(lastCleanup) >= 60 {
                        lastCleanup = now
                        self.cleanUp(now: now)
                    }
                }
                try? await Task.sleep(for: .seconds(3))
            }
        }
    }
    /// Trims memory to the live rule and lets finished sessions leave the lineup.
    func cleanUp(now: Date = .now) {
        perform {
            try store.trim(now: now)
            try store.cleanUpSessions(now: now, pinned: store.retentionPins)
        }
    }
    static func failureMessage(_ error: Error) -> String {
        switch error {
        case InboxFailure.conflict: "回报与已有记录冲突"
        case InboxFailure.queueFull: "待播队列已满（10 条）"
        case InboxFailure.missingAgent, InboxFailure.missingReport: "说话者或回报已不存在"
        case InboxFailure.invalidProfile: "说话者设置无效"
        case let error as LineupFailure: error.localizedDescription
        default: String(describing: type(of: error))
        }
    }
    func perform(_ action: () throws -> Void) {
        do { try action() } catch { notice = "操作未保存：\(Self.failureMessage(error))" }
    }
    func refreshInstalledHooks() { installedHooks = Set(Platform.all.map(\.id).filter { hookInstalled($0) }) }
    var sourcePreferences: SourcePreferences { store.snapshot.sourcePreferences ?? SourcePreferences() }
    func sourceEnabled(_ source: String) -> Bool { sourcePreferences.isEnabled(platform: source) }
    func awaitsOptIn(_ source: String) -> Bool { Platform.named(source)?.awaitsOptIn(in: sourcePreferences) ?? false }
    func setPlatformEnabled(_ source: String, _ enabled: Bool) {
        perform {
            try store.update { state in
                var prefs = state.sourcePreferences ?? SourcePreferences()
                prefs.setEnabled(platform: source, enabled)
                state.sourcePreferences = prefs
            }
        }
        if source == "deepseek-harness" { updateDSHReception() }
    }
    /// Speakers shown in the lineup: members of disabled or never-enabled platforms are hidden
    /// everywhere (「全部」, groups, search) and not counted. Their data is kept.
    /// Speakers only: merged sessions appear under their platform speaker.
    func lineupAgents() -> [AgentProfile] {
        store.snapshot.agents.filter { sourceEnabled($0.id.source) && !$0.id.isMergedSession }
    }
    func sourceLabel(_ source: String) -> String { Platform.display(source).name }
    func displayName(_ profile: AgentProfile) -> String {
        refreshLineupCache()
        return displayNames[profile.id] ?? LineupCatalog.displayName(of: profile, agents: store.snapshot.agents, bases: displayNameBases)
    }
    /// Session speakers count as active only with a report in the last few hours;
    /// pinned and customised sessions always stay visible.
    static let activeSessionWindow: TimeInterval = 6 * 60 * 60
    func isActive(_ profile: AgentProfile, pinned: Bool, now: Date = .now) -> Bool {
        guard !profile.id.isPlatformSpeaker, !profile.id.isProjectSpeaker else { return true }
        if pinned || profile.hasSavedChoices(defaultVoice: store.defaultVoice, reports: store.snapshot.reports) { return true }
        guard profile.sessionEnded != true else { return false }
        let activity = latestReportDate(profile.id) ?? profile.joinedAt ?? .distantPast
        return now.timeIntervalSince(activity) < Self.activeSessionWindow
    }
    func latestReportDate(_ identity: AgentIdentity) -> Date? {
        refreshLineupCache()
        return latestReportDates[identity]
    }
    /// Lineup rows read names and dates hundreds of times per render; rebuild only
    /// when speakers, names or reports change.
    private func refreshLineupCache() {
        if lineupCacheObserver == nil {
            lineupCacheObserver = store.$snapshot.sink { [weak self] _ in self?.lineupCacheValid = false }
        }
        guard !lineupCacheValid else { return }
        lineupCacheValid = true
        let snapshot = store.snapshot
        let byAgent = Dictionary(grouping: snapshot.reports, by: \.agent)
        // Incremental: a speaker's title is recomputed only when its own inputs change.
        var bases: [AgentIdentity: String] = [:]
        var nextEntries: [AgentIdentity: (key: Int, base: String)] = [:]
        for agent in snapshot.agents where bases[agent.id] == nil {
            let reports = byAgent[agent.id] ?? []
            var hasher = Hasher()
            hasher.combine(agent.name); hasher.combine(agent.retainsSession)
            hasher.combine(reports.count); hasher.combine(reports.last?.id)
            let key = hasher.finalize()
            let base = baseEntries[agent.id].flatMap { $0.key == key ? $0.base : nil }
                ?? LineupCatalog.baseName(of: agent, reports: reports)
            bases[agent.id] = base; nextEntries[agent.id] = (key, base)
        }
        baseEntries = nextEntries
        displayNameBases = bases
        let groups = Dictionary(grouping: snapshot.agents) { bases[$0.id] ?? "" }
        displayNames = Dictionary(snapshot.agents.map { ($0.id, LineupCatalog.displayName(of: $0, base: bases[$0.id] ?? "", peers: groups[bases[$0.id] ?? ""] ?? [$0])) }, uniquingKeysWith: { first, _ in first })
        // A platform or project speaker shows the newest report of all sessions merged under it.
        let latest = store.speakers.rollUp(byAgent.compactMapValues { $0.max { $0.orderingDate < $1.orderingDate } })
        latestReports = latest
        latestReportDates = latest.mapValues(\.orderingDate)
    }
    /// Newest report for a speaker; a platform speaker includes its merged sessions.
    func latestReport(_ identity: AgentIdentity) -> Report? {
        refreshLineupCache()
        return latestReports[identity]
    }
    private var latestReports: [AgentIdentity: Report] = [:]
    /// Row subtitle: the newest report's summary or first line (a platform speaker spans its sessions).
    func latestReportSubtitle(_ identity: AgentIdentity) -> String? {
        guard let report = latestReport(identity) else { return nil }
        let text = (report.summary?.isEmpty == false ? report.summary! : report.title).trimmingCharacters(in: .whitespacesAndNewlines)
        return text.isEmpty ? nil : text
    }
    private var baseEntries: [AgentIdentity: (key: Int, base: String)] = [:]
    private var lineupCacheValid = false
    private var lineupCacheObserver: AnyCancellable?
    private var displayNameBases: [AgentIdentity: String] = [:]
    private var displayNames: [AgentIdentity: String] = [:]
    private var latestReportDates: [AgentIdentity: Date] = [:]
}
