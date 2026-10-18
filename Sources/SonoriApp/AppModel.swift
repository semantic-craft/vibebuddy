import AppKit
import SonoriCore
import Combine

@MainActor final class AppModel: ObservableObject {
    let capsule = CapsuleController()
    @Published private(set) var scheduledDoNotDisturb = false
    @Published var manualDoNotDisturb = false {
        didSet { player.doNotDisturb = manualDoNotDisturb; if manualDoNotDisturb { capsule.hide() } }
    }
    let store: InboxStore
    var statusDashboard: StatusDashboard?
    var hookListener: HookListener?
    @Published var hookStatus = "Hook 接收未启动"
    let onboarding: OnboardingController
    let loginItem: LoginItemController
    let voiceDirectory: VoiceDirectory
    let voiceServices: VoiceServices
    let player: PlaybackController
    private(set) lazy var quota = QuotaMonitor(home: sourceRoots.home)
    @Published var notice = "连接一个 Codex 会话，开始接收回报。"
    private let sourceMonitor: FileSourceMonitor
    private var sourceSubscriptions = Set<AnyCancellable>()
    var sourceStates: [String: SourceConnectionState] { sourceMonitor.sourceStates }
    var sessionDisplayNames: [AgentIdentity: String] { sourceMonitor.sessionDisplayNames }
    var candidates: [SourceCandidate] { sourceMonitor.candidates }
    var discoveryNotices: [String] { sourceMonitor.discoveryNotices }
    var discovering: Bool { sourceMonitor.discovering }
    var pendingZCode: [String: Task<Void, Never>] = [:]
    let sourceRoots: SourceRoots
    private var task: Task<Void, Never>?
    init(store: InboxStore, startMonitoring: Bool = true, voiceServices: VoiceServices = VoiceServices(), voiceDirectory: VoiceDirectory = .shared,
         sourceRoots: SourceRoots = SourceRoots(home: FileManager.default.homeDirectoryForCurrentUser),
         sourceRead: @escaping @Sendable (SourceConnection, Date) throws -> CodexBatch = { try SourceReader.read($0, now: $1) },
         sourceFingerprint: @escaping @Sendable (SourceConnection) -> String = { SourceReader.fingerprint($0) },
         sourceScan: @escaping @Sendable (SourceRoots, SourcePreferences) -> SourceDiscoveryResult = { SourceDiscovery.scan(roots: $0, preferences: $1) },
         sourceAttach: (@Sendable (URL, String, AgentIdentity?, Date, String?) throws -> CodexBatch)? = nil) {
        self.voiceDirectory = voiceDirectory
        self.onboarding = OnboardingController(store: store, voiceDirectory: voiceDirectory)
        self.loginItem = LoginItemController.live()
        self.store = store; self.voiceServices = voiceServices; player = HookPipelineFixture.enabled ? HookPipelineFixture.player(store: store) : PlaybackController(store: store, services: voiceServices)
        self.sourceRoots = sourceRoots
        sourceMonitor = FileSourceMonitor(store: store, sourceRoots: sourceRoots,
            availableVoices: { voiceDirectory.snapshot.entries.map { store.defaultVoice.binding($0.binding) } },
            canCreateProfile: { PlaybackController.defaultVoice != nil || store.preferredNewSourceVoice?() != nil },
            confirmYobiru: { batch in
                let alert = NSAlert(); alert.messageText = "确认 Yobiru 声音身份"
                alert.informativeText = "绑定：\(batch.displayName ?? batch.identity.stableAgentID)；仅接收此已认证主机的此发送者。发送者自行填写的名称不是额外身份认证。首次及离线补收静默，不执行消息内容。"
                alert.addButton(withTitle: "绑定并接入"); alert.addButton(withTitle: "取消")
                return alert.runModal() == .alertFirstButtonReturn
            }, sourceRead: sourceRead, sourceFingerprint: sourceFingerprint, sourceScan: sourceScan, sourceAttach: sourceAttach)
        voiceDirectory.objectWillChange.sink { [weak self] in self?.objectWillChange.send() }.store(in: &sourceSubscriptions)
        sourceMonitor.objectWillChange.sink { [weak self] in
            self?.lineupCacheValid = false
            self?.objectWillChange.send()
        }.store(in: &sourceSubscriptions)
        sourceMonitor.$notice.dropFirst().sink { [weak self] in self?.notice = $0 }.store(in: &sourceSubscriptions)
        scheduledDoNotDisturb = store.snapshot.isQuiet(at: .now)
        store.availableVoices = { voiceDirectory.snapshot.entries.map { store.defaultVoice.binding($0.binding) } }
        // Pinning a project speaker keeps its sessions' history, as pinning a platform speaker does.
        store.retentionPins = { [weak store] in
            guard let store else { return [] }
            let speakers = store.speakerMap()
            return Set(store.snapshot.agents.filter { ShellPreferences.shared.isPinned($0.id)
                || ($0.id.usesPlatformSpeaker && speakers[$0.id].map { $0.isProjectSpeaker && ShellPreferences.shared.isPinned($0) } == true) }.map(\.id))
        }
        perform { try store.cleanUpHistory(pinned: store.retentionPins?() ?? []) }
        // Migration: one speaker per platform (Grok Bot keeps one per bot). Session profiles stay stored.
        try? store.ensurePlatformSpeakers()
        player.onReportPlayback = { [weak self] job in
            guard let self, !self.manualDoNotDisturb, !self.store.snapshot.isQuiet(at: .now),
                  ShellPreferences.runtimeDefaults.object(forKey: "showTopCapsule") as? Bool ?? true else { return }
            let voiceName = job.catalogVoice?.name ?? LineupCatalog.voiceName(job.voice)
            self.capsule.show(name: "\(job.name) · \(job.tier == .cue ? "提示音" : voiceName)", text: (job.tier == .cue ? "" : "里程碑 · ") + (self.store.snapshot.reports.first(where: { $0.id == job.reportID })?.title ?? "新回报"), source: self.store.snapshot.reports.first(where: { $0.id == job.reportID })?.agent.source, player: self.player)
        }
        if !store.snapshot.connections.isEmpty {
            notice = "已恢复 \(store.snapshot.reports.count) 条回报；离线补收静默进行。" + (store.snapshot.paused ? "队列已暂停，点击继续恢复。" : "新回报按朗读偏好处理。")
        }
        guard startMonitoring else { return }
        // File sources poll on their own activity-paced loop (#140); this loop keeps playback,
        // quota and quiet-hour housekeeping on its existing 3 s cadence.
        sourceMonitor.startMonitoring()
        task = Task { [weak self] in
            while !Task.isCancelled {
                if let self {
                    let quiet = self.store.snapshot.isQuiet(at: .now)
                    if self.scheduledDoNotDisturb != quiet { self.scheduledDoNotDisturb = quiet }
                    if quiet { self.capsule.hide() }
                    self.player.pump()
                    self.quota.tick(now: .now, quiet: quiet || self.manualDoNotDisturb)
                }
                try? await Task.sleep(for: .seconds(3))
            }
        }
    }
    func monitorSources(now: Date = .now) async { await sourceMonitor.monitorSources(now: now) }
    /// p95 of recent poll-round durations; nil before the first round (#141).
    var pollP95: TimeInterval? { sourceMonitor.pollDurations.p95 }
    static func failureMessage(_ error: Error) -> String { FileSourceMonitor.failureMessage(error) }
    func perform(_ action: () throws -> Void) {
        do { try action() } catch { notice = "操作未保存：\(Self.failureMessage(error))" }
    }
    var sourcePreferences: SourcePreferences { sourceMonitor.sourcePreferences }
    func sourceEnabled(_ source: String) -> Bool { sourceMonitor.sourceEnabled(source) }
    /// Speakers shown in the lineup: members of disabled or never-enabled platforms are hidden
    /// everywhere (「全部」, groups, search) and not counted. Their data is kept.
    /// Speakers only: merged sessions appear under their platform speaker.
    func lineupAgents() -> [AgentProfile] {
        store.snapshot.agents.filter { sourceEnabled($0.id.source) && !$0.id.usesPlatformSpeaker }
    }
    func awaitsOptIn(_ source: String) -> Bool { sourceMonitor.awaitsOptIn(source) }
    func connectionState(_ connection: SourceConnection) -> SourceConnectionState { sourceMonitor.connectionState(connection) }
    func setSourceEnabled(_ kind: SourceKind, _ enabled: Bool) { sourceMonitor.setSourceEnabled(kind, enabled) }
    func setPlatformEnabled(_ source: String, _ enabled: Bool) { sourceMonitor.setPlatformEnabled(source, enabled) }
    func setAutoReceive(_ kind: SourceKind, _ enabled: Bool) { sourceMonitor.setAutoReceive(kind, enabled) }
    func setAutomaticDiscovery(_ enabled: Bool) { sourceMonitor.setAutomaticDiscovery(enabled) }
    func refreshCandidates() async { await sourceMonitor.refreshCandidates() }
    func confirmCandidates(_ identities: Set<AgentIdentity>) async { await sourceMonitor.confirmCandidates(identities) }
    func connect(source: String = "codex") {
        guard sourceEnabled(source) else { notice = "请先开启该来源。"; return }
        let panel = makeSourcePanel(source: source)
        panel.begin { [weak self] response in
            guard response == .OK, let url = panel.url else { return }
            Task { @MainActor in await self?.attach(url, source: source) }
        }
    }
    func makeSourcePanel(source: String) -> NSOpenPanel {
        let panel = NSOpenPanel()
        panel.title = "连接 \(sourceLabel(source))"
        panel.message = source == "grok-bot-cache" ? "选择直接会话缓存；固定此账号范围，不跟随账号切换。首次补收静默。" : "只读所选会话；首次、恢复与离线补收静默。Cursor 请选择会话记录文件夹中的记录。"
        panel.allowedContentTypes = [.init(filenameExtension: source == "codex" || source == "cursor" || source == "grok-build" ? "jsonl" : source == "antigravity" ? "db" : source == "yobiru" ? "json" : "blob") ?? .data]
        panel.canChooseDirectories = false; panel.allowsMultipleSelection = false
        if let kind = SourceKind(rawValue: source) { panel.directoryURL = sourceRoots.directory(kind) }
        if source == "yobiru" {
            panel.message = "选择 Yobiru 收件箱中的已认证回报，再确认主机和发送者。只读取回报，不更改接收设置；批量和静默回报不自动出声。"
            panel.directoryURL = sourceRoots.home.appendingPathComponent(".tailmsg/inbox")
        }
        return panel
    }
    func attach(_ url: URL, source: String = "codex", expectedIdentity: AgentIdentity? = nil, now: Date = .now, automatically: Bool = false) async {
        await sourceMonitor.attach(url, source: source, expectedIdentity: expectedIdentity, now: now, automatically: automatically)
    }
    func resetGrokScope() { sourceMonitor.resetGrokScope() }
    func pruneMonitorState() { sourceMonitor.pruneMonitorState() }
    func disconnect(_ connection: SourceConnection) { sourceMonitor.disconnect(connection) }
    func isConnected(_ profile: AgentProfile) -> Bool { sourceMonitor.isConnected(profile) }
    func sourceLabel(_ source: String) -> String { PlatformInfo.info(for: source).name }
    func poll(now: Date = .now) async { await sourceMonitor.poll(now: now) }
    func displayName(_ profile: AgentProfile) -> String {
        refreshLineupCache()
        return displayNames[profile.id] ?? LineupCatalog.displayName(of: profile, agents: store.snapshot.agents, bases: displayNameBases)
    }
    /// Session speakers count as active only with a report in the last few hours;
    /// long-lived bots, pinned and customised sessions always stay visible.
    static let activeSessionWindow = FileSourceMonitor.activeSessionWindow
    func isActive(_ profile: AgentProfile, pinned: Bool, now: Date = .now) -> Bool {
        guard SourceKind(rawValue: profile.id.source)?.isShortLived == true, !profile.id.isPlatformSpeaker, !profile.id.isProjectSpeaker else { return true }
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
            hasher.combine(agent.name); hasher.combine(agent.retainsSession); hasher.combine(sessionDisplayNames[agent.id])
            hasher.combine(reports.count); hasher.combine(reports.last?.id)
            let key = hasher.finalize()
            let base = baseEntries[agent.id].flatMap { $0.key == key ? $0.base : nil }
                ?? LineupCatalog.baseName(of: agent, reports: reports, sourceName: sessionDisplayNames[agent.id])
            bases[agent.id] = base; nextEntries[agent.id] = (key, base)
        }
        baseEntries = nextEntries
        displayNameBases = bases
        let groups = Dictionary(grouping: snapshot.agents) { bases[$0.id] ?? "" }
        displayNames = Dictionary(snapshot.agents.map { ($0.id, LineupCatalog.displayName(of: $0, base: bases[$0.id] ?? "", peers: groups[bases[$0.id] ?? ""] ?? [$0])) }, uniquingKeysWith: { first, _ in first })
        var latest = byAgent.compactMapValues { $0.max { $0.orderingDate < $1.orderingDate } }
        // A platform or project speaker shows the newest report of all sessions merged under it.
        let speakerOf = store.speakerMap()
        for (agent, report) in latest where agent.usesPlatformSpeaker {
            let speaker = speakerOf[agent] ?? agent.speaker
            guard speaker != agent, speakerOf[speaker] != nil else { continue }
            if let current = latest[speaker], current.orderingDate >= report.orderingDate { continue }
            latest[speaker] = report
        }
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

/// One platform's connections reduced to a status. A single failing session no longer
/// turns the whole platform into an error while others are still connected.
struct PlatformHealth: Equatable {
    var connected = 0, failed = 0, pending = 0, ended = 0, total = 0
    init(_ states: [SourceConnectionState]) {
        total = states.count
        for state in states {
            if state.isConnected { connected += 1 } else if state.isFailed { failed += 1 }
            else if state == .pending { pending += 1 } else if state == .ended { ended += 1 }
        }
    }
    /// Every live (non-ended) connection failed.
    var isFailing: Bool { failed > 0 && connected == 0 && pending == 0 }
}
