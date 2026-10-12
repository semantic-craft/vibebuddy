import AppKit
import SonoriCore
import Combine
import OSLog

@MainActor final class AppModel: ObservableObject {
    let capsule = CapsuleController()
    @Published private(set) var scheduledDoNotDisturb = false
    @Published var manualDoNotDisturb = false {
        didSet { player.doNotDisturb = manualDoNotDisturb; if manualDoNotDisturb { capsule.hide() } }
    }
    let store: InboxStore
    let onboarding: OnboardingController
    let loginItem: LoginItemController
    let voiceServices: VoiceServices
    let player: PlaybackController
    @Published var notice = "连接一个 Codex 会话，开始接收回报。"
    @Published var sourceStates: [String: SourceConnectionState] = [:]
    @Published private(set) var sessionDisplayNames: [AgentIdentity: String] = [:] { didSet { lineupCacheValid = false } }
    @Published private(set) var candidates: [SourceCandidate] = []
    @Published private(set) var discoveryNotices: [String] = []
    @Published private(set) var discovering = false
    let sourceRoots: SourceRoots
    private let sourceRead: @Sendable (SourceConnection, Date) throws -> CodexBatch
    private let sourceFingerprint: @Sendable (SourceConnection) -> String
    private let sourceScan: @Sendable (SourceRoots, SourcePreferences) -> SourceDiscoveryResult
    private let sourceAttach: @Sendable (URL, String, AgentIdentity?, Date, String?) throws -> CodexBatch
    private var discoveryRefreshTask: Task<Void, Never>?
    private var task: Task<Void, Never>?
    private var baselinedPaths = Set<String>()
    private var lastPoll: [String: Date] = [:]
    private var stamps: [String: String] = [:]
    private var cursorRetryAfter: [String: Date] = [:]
    private var sourceGeneration = 0
    private var attachingGrok = false
    private var polling = false
    private var lastDiscovery: Date = .distantPast
    private var discoveryTask: Task<SourceDiscoveryResult, Never>?
    init(store: InboxStore, startMonitoring: Bool = true, voiceServices: VoiceServices = VoiceServices(),
         sourceRoots: SourceRoots = SourceRoots(home: FileManager.default.homeDirectoryForCurrentUser),
         sourceRead: @escaping @Sendable (SourceConnection, Date) throws -> CodexBatch = { try SourceReader.read($0, now: $1) },
         sourceFingerprint: @escaping @Sendable (SourceConnection) -> String = { SourceReader.fingerprint($0) },
         sourceScan: @escaping @Sendable (SourceRoots, SourcePreferences) -> SourceDiscoveryResult = { SourceDiscovery.scan(roots: $0, preferences: $1) },
         sourceAttach: (@Sendable (URL, String, AgentIdentity?, Date, String?) throws -> CodexBatch)? = nil) {
        self.onboarding = OnboardingController(store: store)
        self.loginItem = LoginItemController.live()
        self.store = store; self.voiceServices = voiceServices; player = PlaybackController(store: store, services: voiceServices)
        self.sourceRoots = sourceRoots; self.sourceRead = sourceRead; self.sourceFingerprint = sourceFingerprint
        self.sourceScan = sourceScan
        self.sourceAttach = sourceAttach ?? { url, source, expected, now, scope in
            try SourceReader.readSelected(url, source: source, roots: sourceRoots, expectedIdentity: expected, now: now, allowedGrokScope: scope)
        }
        scheduledDoNotDisturb = store.snapshot.isQuiet(at: .now)
        player.onReportPlayback = { [weak self] job in
            guard let self, !self.manualDoNotDisturb, !self.store.snapshot.isQuiet(at: .now),
                  ShellPreferences.runtimeDefaults.object(forKey: "showTopCapsule") as? Bool ?? true else { return }
            let voiceName = job.catalogVoice?.name ?? LineupCatalog.voiceName(job.voice)
            self.capsule.show(name: "\(job.name) · \(job.tier == .cue ? "提示音" : voiceName)", text: (job.tier == .cue ? "" : "里程碑 · ") + (self.store.snapshot.reports.first(where: { $0.id == job.reportID })?.title ?? "新回报"))
        }
        if !store.snapshot.connections.isEmpty {
            notice = "已恢复 \(store.snapshot.reports.count) 条回报；离线补收静默进行。" + (store.snapshot.paused ? "队列已暂停，点击继续恢复。" : "新回报按朗读偏好处理。")
        }
        guard startMonitoring else { return }
        task = Task { [weak self] in
            while !Task.isCancelled {
                if let self {
                    let quiet = self.store.snapshot.isQuiet(at: .now)
                    if self.scheduledDoNotDisturb != quiet { self.scheduledDoNotDisturb = quiet }
                    if quiet { self.capsule.hide() }
                    self.player.pump()
                    await self.monitorSources()
                }
                try? await Task.sleep(for: .seconds(3))
            }
        }
    }
    func monitorSources(now: Date = .now) async {
        await poll(now: now)
        perform { try store.cleanUpSessions(now: now, pinned: Set(store.snapshot.agents.filter { ShellPreferences.shared.isPinned($0.id) }.map(\.id))) }
        guard sourcePreferences.needsDiscovery, !discovering, discoveryRefreshTask == nil,
              now.timeIntervalSince(lastDiscovery) >= 10 else { return }
        lastDiscovery = now
        discoveryRefreshTask = Task { [weak self] in
            await self?.refreshCandidates()
            self?.discoveryRefreshTask = nil
        }
    }
    static func failureMessage(_ error: Error) -> String {
        Logger(subsystem: "Sonori", category: "Sources").error("Source operation failed: \(String(describing: error), privacy: .private)")
        switch error {
        case CodexSourceFailure.changedIdentity, CursorSource.Failure.changedIdentity, BotCacheSource.Failure.changedIdentity:
            return "来源身份已变化，请重新确认"
        default: return "来源暂不可用或无法保存，请检查文件及访问权限"
        }
    }
    func perform(_ action: () throws -> Void) {
        do { try action() } catch { notice = "操作未保存：\(Self.failureMessage(error))" }
    }
    var sourcePreferences: SourcePreferences { store.snapshot.sourcePreferences ?? SourcePreferences() }
    func sourceEnabled(_ source: String) -> Bool {
        SourceKind(rawValue: source).map { sourcePreferences.isEnabled($0) } ?? (source == "yobiru" && sourcePreferences.yobiruEnabled != false)
    }
    func connectionState(_ connection: SourceConnection) -> SourceConnectionState {
        guard sourceEnabled(connection.kind) else { return .disabled }
        return sourceStates[connection.path] ?? .pending
    }
    func setSourceEnabled(_ kind: SourceKind, _ enabled: Bool) {
        setPlatformEnabled(kind.rawValue, enabled)
    }
    func setPlatformEnabled(_ source: String, _ enabled: Bool) {
        guard SourceKind(rawValue: source) != nil || source == "yobiru" else { return }
        do {
            var prefs = sourcePreferences
            if let kind = SourceKind(rawValue: source) {
                if enabled { prefs.disabledSources.remove(kind) } else { prefs.disabledSources.insert(kind) }
            } else { prefs.yobiruEnabled = enabled }
            try store.update { $0.sourcePreferences = prefs }
            sourceGeneration += 1; discoveryTask?.cancel()
            candidates.removeAll { $0.identity.source == source }
            for connection in store.snapshot.connections where connection.kind == source {
                clearBaseline(connection.path)
                setSourceState(connection.path, enabled ? .pending : .disabled)
            }
            lastDiscovery = .distantPast
        } catch { notice = "来源开关保存失败：\(Self.failureMessage(error))" }
    }
    func setAutoReceive(_ kind: SourceKind, _ enabled: Bool) {
        guard kind.isShortLived else { return }
        do {
            var prefs = sourcePreferences
            var values = prefs.autoReceive ?? [:]; values[kind.rawValue] = enabled; prefs.autoReceive = values
            try store.update { $0.sourcePreferences = prefs }
            sourceGeneration += 1; discoveryTask?.cancel(); lastDiscovery = .distantPast
        } catch { notice = "自动接收设置未保存：\(Self.failureMessage(error))" }
    }
    func setAutomaticDiscovery(_ enabled: Bool) {
        do {
            var prefs = sourcePreferences; prefs.automaticDiscovery = enabled
            try store.update { $0.sourcePreferences = prefs }
            sourceGeneration += 1; discoveryTask?.cancel(); candidates = []; discoveryNotices = []; lastDiscovery = .distantPast
        } catch { notice = "自动发现设置未保存：\(Self.failureMessage(error))" }
    }
    func refreshCandidates() async {
        guard sourcePreferences.needsDiscovery, !discovering else { return }
        discovering = true
        defer { discovering = false }
        let generation = sourceGeneration
        let roots = sourceRoots
        var prefs = sourcePreferences
        prefs.grokScope = effectiveGrokScope
        let scanner = sourceScan
        let scan = Task.detached { scanner(roots, prefs) }
        discoveryTask = scan
        let result = await scan.value
        discoveryTask = nil
        guard generation == sourceGeneration, sourcePreferences.needsDiscovery else { return }
        lastDiscovery = .now
        candidates = result.candidates
        discoveryNotices = result.notices
        // Short-lived platforms opt in by default; Grok/Yobiru still require confirmation.
        for candidate in result.candidates {
            guard generation == sourceGeneration else { return }
            guard let kind = SourceKind(rawValue: candidate.identity.source), sourceEnabled(kind.rawValue),
                  sourcePreferences.automaticallyReceives(kind),
                  !(sourcePreferences.disconnectedSessions ?? []).contains(candidate.identity),
                  !store.snapshot.connections.contains(where: { $0.identity == candidate.identity }) else { continue }
            await attach(candidate.url, source: kind.rawValue, expectedIdentity: candidate.identity, automatically: true)
        }
        guard generation == sourceGeneration else { return }
        // Follow rotations without re-creating a cleaned-up profile.
        for candidate in candidates {
            guard let connection = store.snapshot.connections.first(where: { $0.identity == candidate.identity }), connection.path != candidate.url.path else { continue }
            do {
                try store.update { state in
                    state.connections.removeAll { $0.identity == candidate.identity }
                    state.connections.append(SourceConnection(path: candidate.url.path, scope: candidate.identity.accountScope, sessionID: candidate.identity.stableAgentID, source: candidate.identity.source))
                }
                clearBaseline(connection.path)
                sourceStates.removeValue(forKey: connection.path)
            } catch { notice = "会话文件更新未保存：\(Self.failureMessage(error))" }
        }
    }
    func confirmCandidates(_ identities: Set<AgentIdentity>) async {
        let selected = candidates.filter { identities.contains($0.identity) }
        let missing = identities.subtracting(selected.map(\.identity)).count
        defer { if missing > 0 { notice += "；\(missing) 个所选会话已不在候选中，请刷新后重新选择。" } }
        for candidate in selected {
            // Freeze the user's chosen identity and URL for this operation. A background
            // refresh changing mtime/name must not silently drop later selected sessions.
            guard sourcePreferences.automaticDiscovery, sourceEnabled(candidate.identity.source) else {
                notice = "候选确认已停止：自动发现或所选来源已关闭。"; break
            }
            await attach(candidate.url, source: candidate.identity.source, expectedIdentity: candidate.identity)
        }
    }
    private var effectiveGrokScope: String? {
        if let scope = sourcePreferences.grokScope { return scope }
        let scopes = Set(store.snapshot.connections.filter { $0.kind == "grok-bot-cache" }.map(\.scope))
        return scopes.count == 1 ? scopes.first : nil
    }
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
        panel.allowedContentTypes = [.init(filenameExtension: source == "codex" || source == "cursor" ? "jsonl" : source == "antigravity" ? "db" : source == "yobiru" ? "json" : "blob") ?? .data]
        panel.canChooseDirectories = false; panel.allowsMultipleSelection = false
        if let kind = SourceKind(rawValue: source) { panel.directoryURL = sourceRoots.directory(kind) }
        if source == "yobiru" {
            panel.message = "选择 Yobiru 收件箱中的已认证回报，再确认主机和发送者。只读取回报，不更改接收设置；批量和静默回报不自动出声。"
            panel.directoryURL = sourceRoots.home.appendingPathComponent(".tailmsg/inbox")
        }
        return panel
    }
    func attach(_ url: URL, source: String = "codex", expectedIdentity: AgentIdentity? = nil, now: Date = .now, automatically: Bool = false) async {
        guard sourceEnabled(source) else { return }
        // Serialize account selection so two unpinned attachments cannot read different accounts.
        if source == "grok-bot-cache" {
            guard !attachingGrok else { notice = "Grok 正在接入，请稍后重试。"; return }
            attachingGrok = true
        }
        defer { if source == "grok-bot-cache" { attachingGrok = false } }
        let generation = sourceGeneration
        let allowedGrokScope = effectiveGrokScope
        do {
            let reader = sourceAttach
            let batch = try await Task.detached { try reader(url, source, expectedIdentity, now, allowedGrokScope) }.value
            guard generation == sourceGeneration, sourceEnabled(source) else { return }
            if let expectedIdentity, batch.identity != expectedIdentity { throw CodexSourceFailure.changedIdentity }
            if source == "grok-bot-cache", let scope = effectiveGrokScope, scope != batch.identity.accountScope {
                notice = "Grok 已固定另一账号范围。不会跨账号接入；请先断开原账号的全部连接并重置范围。"; return
            }
            if source == "codex" { setSessionDisplayName(batch.identity, batch.displayName) }
            if source == "yobiru" {
                let alert = NSAlert(); alert.messageText = "确认 Yobiru 声音身份"
                alert.informativeText = "绑定：\(batch.displayName ?? batch.identity.stableAgentID)；仅接收此已认证主机的此发送者。发送者自行填写的名称不是额外身份认证。首次及离线补收静默，不执行消息内容。"
                alert.addButton(withTitle: "绑定并接入"); alert.addButton(withTitle: "取消")
                guard alert.runModal() == .alertFirstButtonReturn else { return }
            }
            if !store.snapshot.agents.contains(where: { $0.id == batch.identity }) {
                guard PlaybackController.defaultVoice != nil else { notice = "未检测到系统声音，请先配置可用声音。"; return }
                var profile = store.newProfile(id: batch.identity, name: batch.displayName ?? "\(SourceKind(rawValue: source)?.title ?? "Yobiru（可选）") · \(batch.identity.stableAgentID.suffix(6))",
                    availableVoices: LineupCatalog.entries.map { store.defaultVoice.binding($0.binding) })
                profile.joinedAt = now
                profile.isNewSession = automatically
                if let department = batch.department, !department.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { profile.department = department }
                try store.save(profile)
            }
            let connection = SourceConnection(path: url.path, scope: batch.identity.accountScope, sessionID: batch.identity.stableAgentID, source: source)
            if let existing = store.snapshot.connections.first(where: { $0.path == url.path }), existing.identity != connection.identity { throw CodexSourceFailure.changedIdentity }
            var count = 0
            for report in batch.reports { if try store.receive(report, historical: true) { count += 1 } }
            try store.update { state in
                state.connections.removeAll { $0.identity == connection.identity }
                state.connections.append(connection)
                if !automatically {
                    state.sourcePreferences?.disconnectedSessions?.removeAll { $0 == connection.identity }
                }
                if source == "grok-bot-cache" {
                    var prefs = state.sourcePreferences ?? SourcePreferences(); prefs.grokScope = batch.identity.accountScope; state.sourcePreferences = prefs
                }
            }
            if source == "grok-bot-cache" {
                sourceGeneration += 1; discoveryTask?.cancel()
                candidates.removeAll { $0.identity.source == source && $0.identity.accountScope != batch.identity.accountScope }
            }
            clearBaseline(connection.path); setSourceState(connection.path, .pending)
            notice = "已接入，补收 \(count) 条（不自动播放）。"
        } catch { notice = "无法接入：\(Self.failureMessage(error))。文件可能不支持、无权限或身份已变化。" }
    }
    func resetGrokScope() {
        guard !store.snapshot.connections.contains(where: { $0.kind == "grok-bot-cache" }) else { return }
        perform {
            var prefs = sourcePreferences; prefs.grokScope = nil
            try store.update { $0.sourcePreferences = prefs }
            sourceGeneration += 1; discoveryTask?.cancel(); candidates.removeAll { $0.identity.source == "grok-bot-cache" }
        }
    }
    private func clearBaseline(_ path: String) {
        baselinedPaths.remove(path); stamps.removeValue(forKey: path); lastPoll.removeValue(forKey: path); cursorRetryAfter.removeValue(forKey: path)
    }
    func disconnect(_ connection: SourceConnection) {
        do {
            try store.update { state in
                state.connections.removeAll { $0.path == connection.path }
                if SourceKind(rawValue: connection.kind)?.isShortLived == true {
                    var prefs = state.sourcePreferences ?? SourcePreferences()
                    var excluded = prefs.disconnectedSessions ?? []
                    if !excluded.contains(connection.identity) { excluded.append(connection.identity) }
                    prefs.disconnectedSessions = excluded; state.sourcePreferences = prefs
                }
            }
            sourceGeneration += 1; discoveryTask?.cancel(); clearBaseline(connection.path); sourceStates.removeValue(forKey: connection.path)
        } catch { notice = "断开未保存：\(Self.failureMessage(error))" }
    }
    func isConnected(_ profile: AgentProfile) -> Bool {
        store.snapshot.connections.contains { $0.identity == profile.id && connectionState($0).isConnected }
    }
    func sourceLabel(_ source: String) -> String { PlatformInfo.info(for: source).name }
    /// Polling touches hundreds of sources; publish only real changes so the lineup
    /// does not re-render on every unchanged poll.
    private func setSourceState(_ path: String, _ state: SourceConnectionState) {
        if sourceStates[path] != state { sourceStates[path] = state }
    }
    private func setSessionDisplayName(_ identity: AgentIdentity, _ name: String?) {
        if sessionDisplayNames[identity] != name { sessionDisplayNames[identity] = name }
    }
    func displayName(_ profile: AgentProfile) -> String {
        refreshLineupCache()
        return displayNames[profile.id] ?? LineupCatalog.displayName(of: profile, agents: store.snapshot.agents, bases: displayNameBases)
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
        displayNameBases = LineupCatalog.baseNames(agents: snapshot.agents, reports: snapshot.reports, sourceNames: sessionDisplayNames)
        displayNames = Dictionary(snapshot.agents.map { ($0.id, LineupCatalog.displayName(of: $0, agents: snapshot.agents, bases: displayNameBases)) }, uniquingKeysWith: { first, _ in first })
        latestReportDates = snapshot.reports.reduce(into: [:]) { dates, report in
            if dates[report.agent].map({ $0 < report.occurredAt }) ?? true { dates[report.agent] = report.occurredAt }
        }
    }
    private var lineupCacheValid = false
    private var lineupCacheObserver: AnyCancellable?
    private var displayNameBases: [AgentIdentity: String] = [:]
    private var displayNames: [AgentIdentity: String] = [:]
    private var latestReportDates: [AgentIdentity: Date] = [:]
    func poll(now: Date = .now) async {
        guard !polling else { return }
        polling = true; defer { polling = false }
        for connection in store.snapshot.connections {
            guard sourceEnabled(connection.kind), store.snapshot.connections.contains(where: { $0.path == connection.path && $0.identity == connection.identity }) else { continue }
            if connection.kind == "grok-bot-cache", effectiveGrokScope != connection.scope {
                setSourceState(connection.path, .failed("账号范围未确认")); continue
            }
            let generation = sourceGeneration
            do {
                let resumed = lastPoll[connection.path].map { now.timeIntervalSince($0) > 15 } ?? false
                lastPoll[connection.path] = now
                let read = sourceRead; let fingerprint = sourceFingerprint
                let oldStamp = stamps[connection.path]
                let retryDue = cursorRetryAfter[connection.path].map { now >= $0 } ?? false
                let canSkip = !resumed && (connection.kind == "cursor" ? oldStamp != nil && !retryDue : baselinedPaths.contains(connection.path))
                let stamp = await Task.detached { fingerprint(connection) }.value
                // Re-check after each I/O stage: switching off during metadata reads must
                // not start a subsequent transcript read from the stale poll snapshot.
                guard generation == sourceGeneration, sourceEnabled(connection.kind), store.snapshot.connections.contains(where: { $0.path == connection.path && $0.identity == connection.identity }) else { continue }
                if canSkip && oldStamp == stamp { continue }
                let batch = try await Task.detached { try read(connection, now) }.value
                guard generation == sourceGeneration, sourceEnabled(connection.kind), store.snapshot.connections.contains(where: { $0.path == connection.path && $0.identity == connection.identity }) else { continue }
                guard batch.identity == connection.identity else { throw CodexSourceFailure.changedIdentity }
                if connection.kind == "codex" { setSessionDisplayName(batch.identity, batch.displayName) }
                // A retained connection must not resurrect a removed profile for duplicate history.
                if !store.snapshot.agents.contains(where: { $0.id == batch.identity }),
                   batch.reports.contains(where: { report in !store.snapshot.reports.contains(where: { $0.id == report.id }) }) {
                    var profile = store.newProfile(id: batch.identity, name: batch.displayName ?? store.historicalName(for: batch.identity),
                        availableVoices: LineupCatalog.entries.map { store.defaultVoice.binding($0.binding) })
                    profile.joinedAt = now; profile.isNewSession = true
                    try store.save(profile)
                }
                let historical = resumed || !baselinedPaths.contains(connection.path)
                var added = 0
                for report in batch.reports { if try store.receive(report, historical: historical || (["grok-bot-cache", "yobiru"].contains(connection.kind) && now.timeIntervalSince(connection.kind == "yobiru" ? report.receivedAt : report.occurredAt) > 30)) { added += 1 } }
                if connection.kind == "cursor", batch.reports.isEmpty {
                    // Do not turn an unsettled initial attachment into a live completion at t+30.
                    if resumed { baselinedPaths.remove(connection.path) }
                    setSourceState(connection.path, .waiting)
                } else {
                    baselinedPaths.insert(connection.path)
                    setSourceState(connection.path, .connected(batch.reports.count))
                }
                stamps[connection.path] = stamp
                cursorRetryAfter[connection.path] = batch.retryAfter
                if added > 0 { notice = historical ? "离线补收 \(added) 条，未自动朗读。" : "收到 \(added) 条新回报。" }
            } catch {
                guard generation == sourceGeneration, sourceEnabled(connection.kind) else { continue }
                // Retain the successful baseline across transient parse/I/O failures.
                if connection.kind != "codex" { clearBaseline(connection.path) }
                else if case CodexSourceFailure.changedIdentity = error { clearBaseline(connection.path) }
                else {
                    let failure = error as NSError
                    if (failure.domain == NSCocoaErrorDomain && [CocoaError.fileNoSuchFile.rawValue, CocoaError.fileReadNoSuchFile.rawValue].contains(failure.code)) ||
                        (failure.domain == NSPOSIXErrorDomain && failure.code == Int(ENOENT)) { clearBaseline(connection.path) }
                }
                setSourceState(connection.path, .failed(Self.failureMessage(error)))
            }
        }
    }
}

extension SourceConnection {
    var identity: AgentIdentity { AgentIdentity(source: kind, accountScope: scope, stableAgentID: sessionID) }
}

enum SourceConnectionState: Equatable {
    case pending, waiting, connected(Int), disabled, failed(String)
    var isConnected: Bool {
        switch self { case .waiting, .connected: true; case .pending, .disabled, .failed: false }
    }
    var label: String {
        switch self {
        case .pending: "等待读取（首次静默）"
        case .waiting: "已连接 · 等待 assistant 结束且静止 30 秒"
        case .connected(let count): "已连接 · \(count) 条来源回报"
        case .disabled: "已暂停读取"
        case .failed(let reason): "读取失败：\(reason)；等待重试"
        }
    }
}
