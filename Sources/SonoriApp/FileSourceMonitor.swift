import Foundation
import Combine
import OSLog
import SonoriCore

/// File-source lifecycle: discovery, approved connections, polling and silent recovery.
/// Transient state belongs here; InboxStore remains the owner of durable receipts.
@MainActor final class FileSourceMonitor: ObservableObject {
    @Published private(set) var notice = ""
    @Published private(set) var sourceStates: [String: SourceConnectionState] = [:]
    @Published private(set) var sessionDisplayNames: [AgentIdentity: String] = [:]
    @Published private(set) var candidates: [SourceCandidate] = []
    @Published private(set) var discoveryNotices: [String] = []
    @Published private(set) var discovering = false
    private let sourceRead: @Sendable (SourceConnection, Date) throws -> CodexBatch
    private let sourceFingerprint: @Sendable (SourceConnection) -> String
    private let sourceScan: @Sendable (SourceRoots, SourcePreferences) -> SourceDiscoveryResult
    private let sourceAttach: @Sendable (URL, String, AgentIdentity?, Date, String?) throws -> CodexBatch
    private var discoveryRefreshTask: Task<Void, Never>?
    private var baselinedPaths = Set<String>()
    private var everBaselinedPaths = Set<String>()
    private var lastPoll: [String: Date] = [:]
    /// Next fingerprint check per path, from `SourceActivityPolicy` at the last check (#140).
    private var nextCheck: [String: Date] = [:]
    private var lastCleanup: Date?
    /// Last observed fingerprint change (or read of a changed file) per path.
    private var lastChange: [String: Date] = [:]
    /// Activity known when the baseline was taken (file modification time), before any change is observed.
    private var activitySeed: [String: Date] = [:]
    /// Dormant paths and the discovery modification time they went dormant with. Dormant paths
    /// read no fingerprints; discovery seeing a different time (or no file) brings them back.
    private var dormant: [String: Date] = [:]
    /// Modification times from the latest discovery, by path; only paths discovery can see may sleep.
    private var discoveredModified: [String: Date] = [:]
    /// A gap since a connection's last round beyond this means the monitor was not running
    /// (system sleep): that read is recovery and stays silent. Follows the planned loop sleep.
    private var resumeGrace: TimeInterval = FileSourceMonitor.resumeAllowance
    static let resumeAllowance: TimeInterval = 15
    /// Kinds whose session file is exactly what discovery lists, so discovery can see it change.
    /// Antigravity follows WAL/transcript files discovery does not stat; Yobiru is not discovered.
    static let dormancyKinds: Set<String> = ["codex", "cursor", "grok-build", "grok-bot-cache"]
    private var loopTask: Task<Void, Never>?
    private var loopSleep: Task<Void, Never>?
    private var maintenanceScheduler: NSBackgroundActivityScheduler?
    private var attachAttempts: [String: String] = [:]
    private var codexSizes: [String: UInt64] = [:]
    private var antigravityOwnStamps: [String: String] = [:]
    private var antigravityWatchUntil: [String: Date] = [:]
    private var stamps: [String: String] = [:]
    private var cursorRetryAfter: [String: Date] = [:]
    private var fingerprintTask: Task<[String: String], Never>?
    private var sourceGeneration = 0
    private var attachingGrok = false
    private var polling = false
    /// Recent poll-round durations for the runtime health p95 (#141).
    private(set) var pollDurations = DurationWindow()
    private var lastDiscovery: Date = .distantPast
    private var discoveryTask: Task<SourceDiscoveryResult, Never>?
    /// Owns file-source observation and receipt. It never creates windows, players or credentials.
    /// The caller supplies platform voice availability and the explicit Yobiru confirmation UI.
    init(store: InboxStore, sourceRoots: SourceRoots,
         availableVoices: @escaping () -> [VoiceProfile] = { [] },
         canCreateProfile: @escaping () -> Bool = { true },
         confirmYobiru: @escaping (CodexBatch) -> Bool = { _ in false },
         sourceRead: @escaping @Sendable (SourceConnection, Date) throws -> CodexBatch = { try SourceReader.read($0, now: $1) },
         sourceFingerprint: @escaping @Sendable (SourceConnection) -> String = { SourceReader.fingerprint($0) },
         sourceScan: @escaping @Sendable (SourceRoots, SourcePreferences) -> SourceDiscoveryResult = { SourceDiscovery.scan(roots: $0, preferences: $1) },
         sourceAttach: (@Sendable (URL, String, AgentIdentity?, Date, String?) throws -> CodexBatch)? = nil) {
        self.store = store; self.sourceRoots = sourceRoots
        self.availableVoices = availableVoices; self.canCreateProfile = canCreateProfile; self.confirmYobiru = confirmYobiru
        self.sourceRead = sourceRead; self.sourceFingerprint = sourceFingerprint; self.sourceScan = sourceScan
        self.sourceAttach = sourceAttach ?? { url, source, expected, now, scope in
            try SourceReader.readSelected(url, source: source, roots: sourceRoots, expectedIdentity: expected, now: now, allowedGrokScope: scope)
        }
        storeObserver = store.$snapshot.sink { [weak self] _ in
            self?.connectionKeys = nil; self?.reportDates = nil
        }
    }
    private let store: InboxStore
    let sourceRoots: SourceRoots
    private let availableVoices: () -> [VoiceProfile]
    private let canCreateProfile: () -> Bool
    private let confirmYobiru: (CodexBatch) -> Bool
    private var storeObserver: AnyCancellable?
    private var connectionKeys: Set<String>?
    private var reportDates: [AgentIdentity: Date]?
    private func latestReportDate(_ identity: AgentIdentity) -> Date? {
        if reportDates == nil {
            reportDates = store.snapshot.reports.reduce(into: [:]) { result, report in
                result[report.agent] = max(result[report.agent] ?? .distantPast, report.orderingDate)
            }
        }
        return reportDates?[identity]
    }
    static let activeSessionWindow: TimeInterval = 6 * 60 * 60
    /// One poll plus the minute-gated cleanup and discovery (direct callers and tests).
    /// The running app uses `startMonitoring()`: an activity-paced poll loop, with cleanup
    /// and discovery on the system background activity scheduler.
    func monitorSources(now: Date = .now) async {
        await poll(now: now)
        if lastCleanup.map({ now.timeIntervalSince($0) >= 60 }) ?? true { cleanUp(now: now) }
        if now.timeIntervalSince(lastDiscovery) >= 60 { startDiscovery(now: now) }
    }
    /// Background-scheduler entry: session cleanup and source discovery, without a minute gate
    /// (the scheduler already spaces runs 60 s apart with 30 s tolerance).
    func performMaintenance(now: Date = .now) {
        cleanUp(now: now)
        startDiscovery(now: now)
    }
    /// Day-scale lifecycle: once a minute is plenty.
    private func cleanUp(now: Date) {
        lastCleanup = now
        let active = activeConnections(at: now)
        perform {
            let pinned = store.retentionPins?() ?? []
            try store.cleanUpHistory(now: now, pinned: pinned)
            try store.cleanUpSessions(now: now, pinned: pinned, activeConnections: active)
        }
        pruneMonitorState()
    }
    private func activeConnections(at now: Date) -> Set<AgentIdentity> {
        var result = Set<AgentIdentity>()
        for connection in store.snapshot.connections where sourceEnabled(connection.kind) && dormant[connection.path] == nil {
            if activitySchedule(connection, now: now).tier <= .warm {
                result.insert(connection.identity)
            }
        }
        return result
    }
    /// A directory scan of every source root; new sessions are rare enough for 60 s.
    private func startDiscovery(now: Date) {
        guard sourcePreferences.needsDiscovery, !discovering, discoveryRefreshTask == nil else { return }
        lastDiscovery = now
        discoveryRefreshTask = Task { [weak self] in
            await self?.refreshCandidates()
            self?.discoveryRefreshTask = nil
        }
    }
    /// Starts the app's monitoring: the poll loop sleeps until the earliest connection is due
    /// (at most 3 s while one is active, with 10% tolerance), and cleanup plus discovery run
    /// from `NSBackgroundActivityScheduler` every 60 s with 30 s tolerance.
    func startMonitoring() {
        guard loopTask == nil else { return }
        let scheduler = NSBackgroundActivityScheduler(identifier: (Bundle.main.bundleIdentifier ?? "Sonori") + ".source-maintenance")
        scheduler.repeats = true
        scheduler.interval = 60
        scheduler.tolerance = 30
        scheduler.qualityOfService = .utility
        // Explicitly @Sendable: the scheduler calls this on its own queue, never the main actor.
        scheduler.schedule { @Sendable [weak self] completion in
            let monitor = self
            Task { @MainActor in monitor?.performMaintenance(now: .now) }
            completion(.finished)
        }
        maintenanceScheduler = scheduler
        loopTask = Task { [weak self] in
            while !Task.isCancelled {
                guard let monitor = self else { return }
                await monitor.poll(now: .now)
                monitor.runRequestedMaintenance(now: .now)
                await monitor.sleepUntilNextPoll(monitor.nextPollDelay(now: .now))
            }
        }
    }
    /// Cleanup that has never run and discovery a settings change asked for do not wait for
    /// the scheduler's first slot.
    private func runRequestedMaintenance(now: Date) {
        if lastCleanup == nil { cleanUp(now: now) }
        if lastDiscovery == .distantPast { startDiscovery(now: now) }
    }
    static let minimumLoopDelay: TimeInterval = 0.5
    /// Sleeps `delay` seconds, waking anywhere in its last 10% (the tolerance lets the system
    /// coalesce timers without ever pushing a check past its due time). `wakeLoop()` ends it early.
    private func sleepUntilNextPoll(_ delay: TimeInterval) async {
        let target = max(delay, Self.minimumLoopDelay)
        let sleeper = Task {
            _ = try? await Task.sleep(for: .seconds(target * 0.9), tolerance: .seconds(target * 0.1), clock: .continuous)
        }
        loopSleep = sleeper
        await sleeper.value
        loopSleep = nil
    }
    /// Ends the current loop sleep: a connection needs a read before its scheduled time.
    private func wakeLoop() { loopSleep?.cancel() }
    /// Seconds until the earliest polled connection is due: at most 3 s while any connection is
    /// active or still needs its baseline read, at most 60 s otherwise. Dormant ones do not count.
    func nextPollDelay(now: Date) -> TimeInterval {
        var delay = SourceActivityTier.idle.interval ?? 60
        let active = SourceActivityTier.active.interval ?? 3
        for connection in store.snapshot.connections where sourceEnabled(connection.kind) && dormant[connection.path] == nil
            && (connection.kind != "grok-bot-cache" || effectiveGrokScope == connection.scope) {
            guard baselinedPaths.contains(connection.path), activitySchedule(connection, now: now).tier != .active else {
                delay = min(delay, active); continue
            }
            guard let next = nextCheck[connection.path] else { return 0 }
            delay = min(delay, max(0, next.timeIntervalSince(now)))
        }
        return delay
    }
    /// Latest known activity: an observed change, the baseline's file time, or a received report.
    private func lastActivity(_ connection: SourceConnection, now: Date) -> Date {
        [lastChange[connection.path], activitySeed[connection.path], latestReportDate(connection.identity)].compactMap { $0 }.max() ?? now
    }
    private func activitySchedule(_ connection: SourceConnection, now: Date) -> SourceActivitySchedule {
        SourceActivityPolicy.schedule(lastChange: lastActivity(connection, now: now), now: now)
    }
    /// Whether a baselined connection's fingerprint is read this round. Active connections are
    /// read every round (the loop runs ≤ 3 s apart, and direct polls keep reacting at once);
    /// warm/idle ones when their next check is reached, accepting the 10% early-wake window.
    /// A connection past 24 h that discovery cannot watch keeps the idle cadence instead of sleeping.
    private func isDue(_ connection: SourceConnection, now: Date) -> Bool {
        guard baselinedPaths.contains(connection.path) else { return true }
        guard dormant[connection.path] == nil else { return false }
        let tier = activitySchedule(connection, now: now).tier
        guard tier != .active, let next = nextCheck[connection.path] else { return true }
        let interval = tier.interval ?? SourceActivityTier.idle.interval ?? 60
        return now >= next.addingTimeInterval(-interval * 0.1)
    }
    /// After a round, each checked connection gets its next check from the activity known after
    /// its read (a first baseline is scheduled from its file time). Connections quiet for over
    /// 24 h go dormant, but only when the latest discovery lists their file; others keep 60 s.
    private func finishRound(checked: Set<String>, now: Date) {
        for connection in store.snapshot.connections where checked.contains(connection.path) {
            let schedule = activitySchedule(connection, now: now)
            nextCheck[connection.path] = schedule.nextCheck ?? now.addingTimeInterval(SourceActivityTier.idle.interval ?? 60)
            guard schedule.tier == .dormant, dormant[connection.path] == nil, baselinedPaths.contains(connection.path),
                  Self.dormancyKinds.contains(connection.kind), cursorRetryAfter[connection.path] == nil,
                  connectionState(connection).isConnected,
                  let seen = discoveredModified[connection.path] else { continue }
            dormant[connection.path] = seen
        }
    }
    /// Discovery listed a dormant file with another modification time, or no longer lists it:
    /// back to the active tier, keeping the baseline so only new reports are received live.
    private func wakeChangedDormant(now: Date) {
        var woke = false
        for (path, seen) in dormant where discoveredModified[path] != seen {
            dormant.removeValue(forKey: path); nextCheck.removeValue(forKey: path)
            lastChange[path] = now; woke = true
        }
        if woke { wakeLoop() }
    }
    private static var logLimiter = SourceLogLimiter()
    static func failureMessage(_ error: Error) -> String {
        if logLimiter.shouldLog(String(reflecting: type(of: error)), now: .now) {
            Logger(subsystem: "Sonori", category: "Sources").error("Source operation failed: \(String(describing: error), privacy: .private)")
        }
        switch error {
        case CodexSourceFailure.changedIdentity, CursorSource.Failure.changedIdentity, BotCacheSource.Failure.changedIdentity:
            return "来源身份已变化，请重新确认"
        default: return "来源暂不可用或无法保存，请检查文件及访问权限（\(errorKind(error))）"
        }
    }
    /// A short, non-sensitive error type (no paths or contents) so failures are diagnosable from the UI.
    private static func errorKind(_ error: Error) -> String {
        let failure = error as NSError
        if [NSCocoaErrorDomain, NSPOSIXErrorDomain, NSOSStatusErrorDomain].contains(failure.domain) { return "\(failure.domain) \(failure.code)" }
        return String(reflecting: error).replacingOccurrences(of: "SonoriCore.", with: "")
    }
    private func perform(_ action: () throws -> Void) {
        do { try action() } catch { notice = "操作未保存：\(Self.failureMessage(error))" }
    }
    var sourcePreferences: SourcePreferences { store.snapshot.sourcePreferences ?? SourcePreferences() }
    func sourceEnabled(_ source: String) -> Bool {
        SourceKind(rawValue: source).map { sourcePreferences.isEnabled($0) } ?? (SourcePreferences.hookSources.contains(source) ? sourcePreferences.hookIsEnabled(source) : (source == "yobiru" && sourcePreferences.yobiruEnabled != false))
    }
    /// Stop the remaining metadata reads as well as rejecting their eventual results.
    private func invalidateReads() {
        sourceGeneration += 1
        discoveryTask?.cancel()
        fingerprintTask?.cancel()
        wakeLoop()
    }
    /// A preference change can alter what discovery sees: dormant connections resume polling
    /// until the next discovery lists them again.
    private func resumeDormantPolling() {
        for path in dormant.keys { nextCheck.removeValue(forKey: path) }
        dormant.removeAll(); discoveredModified.removeAll()
    }
    /// A new platform the user has never enabled (as opposed to one they paused).
    func awaitsOptIn(_ source: String) -> Bool {
        if SourcePreferences.optInHooks.contains(source) {
            return sourcePreferences.hookEnabledSources?.contains(source) != true
                && sourcePreferences.hookDisabledSources?.contains(source) != true
        }
        guard let kind = SourceKind(rawValue: source), kind.requiresOptIn else { return false }
        return sourcePreferences.enabledSources?.contains(kind) != true && !sourcePreferences.disabledSources.contains(kind)
    }
    func connectionState(_ connection: SourceConnection) -> SourceConnectionState {
        guard sourceEnabled(connection.kind) else { return .disabled }
        return pendingSourceStates?[connection.path] ?? sourceStates[connection.path] ?? .pending
    }
    func setSourceEnabled(_ kind: SourceKind, _ enabled: Bool) {
        setPlatformEnabled(kind.rawValue, enabled)
    }
    func setPlatformEnabled(_ source: String, _ enabled: Bool) {
        guard SourceKind(rawValue: source) != nil || source == "yobiru" || SourcePreferences.hookSources.contains(source) else { return }
        do {
            var prefs = sourcePreferences
            if let kind = SourceKind(rawValue: source) {
                prefs.setEnabled(kind, enabled)
            } else if source == "yobiru" { prefs.yobiruEnabled = enabled }
            else {
                prefs.setHookEnabled(source, enabled)
            }
            try store.update { $0.sourcePreferences = prefs }
            invalidateReads(); resumeDormantPolling()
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
            invalidateReads(); resumeDormantPolling(); lastDiscovery = .distantPast
        } catch { notice = "自动接收设置未保存：\(Self.failureMessage(error))" }
    }
    func setAutomaticDiscovery(_ enabled: Bool) {
        do {
            var prefs = sourcePreferences; prefs.automaticDiscovery = enabled
            try store.update { $0.sourcePreferences = prefs }
            invalidateReads(); resumeDormantPolling(); candidates = []; discoveryNotices = []; lastDiscovery = .distantPast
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
        guard !Task.isCancelled, generation == sourceGeneration, sourcePreferences.needsDiscovery else { return }
        lastDiscovery = .now
        candidates = result.candidates
        discoveredModified = Dictionary(result.candidates.map { ($0.url.path, $0.modifiedAt) }, uniquingKeysWith: { max($0, $1) })
        wakeChangedDormant(now: .now)
        let liveCandidates = Set(candidates.map { $0.url.path })
        attachAttempts = attachAttempts.filter { liveCandidates.contains($0.key) }
        discoveryNotices = result.notices
        // Short-lived platforms opt in by default; Grok/Yobiru still require confirmation.
        for candidate in result.candidates {
            guard !Task.isCancelled, generation == sourceGeneration else { return }
            guard let kind = SourceKind(rawValue: candidate.identity.source), sourceEnabled(kind.rawValue),
                  sourcePreferences.automaticallyReceives(kind),
                  !(sourcePreferences.disconnectedSessions ?? []).contains(candidate.identity),
                  !store.snapshot.connections.contains(where: { $0.identity == candidate.identity }) else { continue }
            // A candidate that attached nothing (no settled turn yet, unreadable) is retried
            // only after its file changes, not re-parsed on every scan.
            let revision = SourceReader.revision(candidate.url) ?? ""
            if attachAttempts[candidate.url.path] == revision { continue }
            attachAttempts[candidate.url.path] = revision
            await attach(candidate.url, source: kind.rawValue, expectedIdentity: candidate.identity, automatically: true)
        }
        guard !Task.isCancelled, generation == sourceGeneration else { return }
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
            // A Codex size is taken before the read: bytes appended in between are re-checked
            // by the next quiet test instead of being marked as seen. Off the main actor.
            let (batch, codexSize) = try await Task.detached {
                let size = source == "codex" ? Self.fileSize(url.path) : nil
                return (try reader(url, source, expectedIdentity, now, allowedGrokScope), size)
            }.value
            guard !Task.isCancelled, generation == sourceGeneration, sourceEnabled(source) else { return }
            if let expectedIdentity, batch.identity != expectedIdentity { throw CodexSourceFailure.changedIdentity }
            if source == "grok-bot-cache", let scope = effectiveGrokScope, scope != batch.identity.accountScope {
                notice = "Grok 已固定另一账号范围。不会跨账号接入；请先断开原账号的全部连接并重置范围。"; return
            }
            if source == "codex" { setSessionDisplayName(batch.identity, batch.displayName) }
            if source == "yobiru" {
                guard confirmYobiru(batch) else { return }
                guard !Task.isCancelled, generation == sourceGeneration, sourceEnabled(source) else { return }
            }
            let revived = automatically && everBaselinedPaths.contains(url.path)
            let referenceNow = max(now, batch.reports.map(\.orderingDate).max() ?? now)
            let incoming: [Report]
            if revived {
                let cutoff = referenceNow.addingTimeInterval(-InboxRetention.coldAge)
                incoming = batch.reports.filter { $0.orderingDate >= cutoff }
            } else {
                incoming = batch.reports
            }
            if !store.snapshot.agents.contains(where: { $0.id == batch.identity }) {
                guard canCreateProfile() else { notice = "未检测到系统声音，请先配置可用声音。"; return }
                var profile = store.newProfile(id: batch.identity, name: batch.displayName ?? "\(SourceKind(rawValue: source)?.title ?? "Yobiru（可选）") · \(batch.identity.stableAgentID.suffix(6))",
                    availableVoices: availableVoices())
                profile.joinedAt = now
                profile.isNewSession = automatically
                if let department = batch.department, !department.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { profile.department = department }
                try store.save(profile)
            }
            try store.assignProject(workingDirectory: batch.workingDirectory, to: batch.identity)
            var connection = SourceConnection(path: url.path, scope: batch.identity.accountScope, sessionID: batch.identity.stableAgentID, source: source)
            connection.createdAt = now
            if let existing = store.snapshot.connections.first(where: { $0.path == url.path }), existing.identity != connection.identity { throw CodexSourceFailure.changedIdentity }
            let count = try store.receive(incoming, historical: { _ in !revived })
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
                invalidateReads()
                candidates.removeAll { $0.identity.source == source && $0.identity.accountScope != batch.identity.accountScope }
            }
            if revived {
                baselinedPaths.insert(connection.path); everBaselinedPaths.insert(connection.path)
                stamps[connection.path] = sourceFingerprint(connection)
                if source == "codex" { codexSizes[connection.path] = codexSize }
                setSourceState(connection.path, .connected(batch.reports.count))
                notice = count > 0 ? "收到 \(count) 条新回报。" : "已接入，补收 0 条（不自动播放）。"
            } else {
                clearBaseline(connection.path); setSourceState(connection.path, .pending)
                notice = "已接入，补收 \(count) 条（不自动播放）。"
            }
        } catch { notice = "无法接入：\(Self.failureMessage(error))。文件可能不支持、无权限或身份已变化。" }
    }
    func resetGrokScope() {
        guard !store.snapshot.connections.contains(where: { $0.kind == "grok-bot-cache" }) else { return }
        perform {
            var prefs = sourcePreferences; prefs.grokScope = nil
            try store.update { $0.sourcePreferences = prefs }
            invalidateReads(); resumeDormantPolling(); candidates.removeAll { $0.identity.source == "grok-bot-cache" }
        }
    }
    private static func isMissingFile(_ error: Error) -> Bool {
        let failure = error as NSError
        return (failure.domain == NSCocoaErrorDomain && [CocoaError.fileNoSuchFile.rawValue, CocoaError.fileReadNoSuchFile.rawValue].contains(failure.code)) ||
            (failure.domain == NSPOSIXErrorDomain && failure.code == Int(ENOENT))
    }
    /// Rewrites a connection's path in place (same identity); the next poll reads the new file.
    private func relocate(_ connection: SourceConnection, to path: String) {
        do {
            try store.update { state in
                guard let index = state.connections.firstIndex(where: { $0.path == connection.path }),
                      !state.connections.contains(where: { $0.path == path }) else { return }
                state.connections[index] = SourceConnection(path: path, scope: connection.scope, sessionID: connection.sessionID, source: connection.kind)
            }
            setSourceState(connection.path, .ended)
        } catch { setSourceState(connection.path, .failed(Self.failureMessage(error))) }
    }
    private func clearBaseline(_ path: String) {
        baselinedPaths.remove(path); stamps.removeValue(forKey: path); lastPoll.removeValue(forKey: path); cursorRetryAfter.removeValue(forKey: path)
        nextCheck.removeValue(forKey: path); activitySeed.removeValue(forKey: path); dormant.removeValue(forKey: path)
        wakeLoop() // A baseline read is due now, not at the sleeping loop's next wake.
    }
    /// Lifecycle cleanup removes only ephemeral observations for detached paths.
    /// Saved disconnections and per-Bot choices remain in the store.
    func pruneMonitorState() {
        let paths = Set(store.snapshot.connections.map(\.path))
        baselinedPaths.formIntersection(paths)
        stamps = stamps.filter { paths.contains($0.key) }
        lastPoll = lastPoll.filter { paths.contains($0.key) }
        nextCheck = nextCheck.filter { paths.contains($0.key) }
        lastChange = lastChange.filter { paths.contains($0.key) }
        activitySeed = activitySeed.filter { paths.contains($0.key) }
        dormant = dormant.filter { paths.contains($0.key) }
        codexSizes = codexSizes.filter { paths.contains($0.key) }
        cursorRetryAfter = cursorRetryAfter.filter { paths.contains($0.key) }
        antigravityOwnStamps = antigravityOwnStamps.filter { paths.contains($0.key) }
        antigravityWatchUntil = antigravityWatchUntil.filter { paths.contains($0.key) }
        sourceStates = sourceStates.filter { paths.contains($0.key) }
        let identities = Set(store.snapshot.agents.map(\.id))
        sessionDisplayNames = sessionDisplayNames.filter { identities.contains($0.key) }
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
            everBaselinedPaths.remove(connection.path)
            invalidateReads(); clearBaseline(connection.path); sourceStates.removeValue(forKey: connection.path)
        } catch { notice = "断开未保存：\(Self.failureMessage(error))" }
    }
    func isConnected(_ profile: AgentProfile) -> Bool {
        store.snapshot.connections.contains { $0.identity == profile.id && connectionState($0).isConnected }
    }
    /// Polling touches hundreds of sources; publish only real changes so the lineup
    /// does not re-render on every unchanged poll.
    private func setSourceState(_ path: String, _ state: SourceConnectionState) {
        if pendingSourceStates != nil { pendingSourceStates![path] = state; return }
        if sourceStates[path] != state { sourceStates[path] = state }
    }
    /// During a poll, state changes are collected and published once: one publish per
    /// connection re-rendered the whole lineup hundreds of times at launch.
    private var pendingSourceStates: [String: SourceConnectionState]?
    private func flushSourceStates() {
        guard let pending = pendingSourceStates else { return }
        pendingSourceStates = nil
        var next = sourceStates
        next.merge(pending) { $1 }
        if next != sourceStates { sourceStates = next }
    }
    private func setSessionDisplayName(_ identity: AgentIdentity, _ name: String?) {
        guard let name else { return } // A bounded tail cannot replace a known title with missing head metadata.
        if sessionDisplayNames[identity] != name { sessionDisplayNames[identity] = name }
    }
    private static func connectionKey(_ connection: SourceConnection) -> String {
        "\(connection.path)\u{1}\(connection.kind)\u{1}\(connection.scope)\u{1}\(connection.sessionID)"
    }
    /// O(1) membership; rebuilt only after the store changes.
    private func isConnected(_ connection: SourceConnection) -> Bool {
        if connectionKeys == nil { connectionKeys = Set(store.snapshot.connections.map(Self.connectionKey)) }
        return connectionKeys!.contains(Self.connectionKey(connection))
    }
    private nonisolated static func codexAppendIsQuiet(_ path: String, from offset: UInt64) -> (quiet: Bool, size: UInt64)? {
        guard let handle = FileHandle(forReadingAtPath: path) else { return nil }
        defer { try? handle.close() }
        guard let size = try? handle.seekToEnd(), size > offset, size - offset < 16_000_000 else { return nil }
        guard (try? handle.seek(toOffset: offset)) != nil, let data = try? handle.read(upToCount: Int(size - offset)),
              let text = String(data: data, encoding: .utf8) else { return nil }
        let markers = ["task_complete", "turn_aborted", "\"user_message\"", "thread_name", "session_meta"]
        return (!markers.contains { text.contains($0) }, size)
    }
    /// Every Antigravity session shares conversation_summaries.db. Only sessions whose own
    /// database or transcript changed in the last 10 minutes still follow that shared file;
    /// the rest would otherwise all re-read whenever any one conversation moves.
    private func antigravityPollStamp(_ path: String, _ stamp: String, now: Date, watchInitially: Bool = false) -> String {
        let parts = stamp.components(separatedBy: "|")
        guard parts.count == 5 else { return stamp }
        let own = [parts[0], parts[1], parts[4]].joined(separator: "|")
        if antigravityOwnStamps[path] != own {
            // The first observation is a baseline, not a change worth following.
            if antigravityOwnStamps[path] != nil || watchInitially { antigravityWatchUntil[path] = now.addingTimeInterval(600) }
            antigravityOwnStamps[path] = own
        }
        return (antigravityWatchUntil[path].map { now < $0 } ?? false) ? stamp : own
    }
    private lazy var storedReportCounts: [AgentIdentity: Int] = store.snapshot.reports.reduce(into: [:]) { $0[$1.agent, default: 0] += 1 }
    /// The connection's stamp when none of its own files changed in the 30 s before the
    /// store was last written; nil means it must be read.
    private func unchangedSinceLastRun(_ connection: SourceConnection) async -> String? {
        guard ["codex", "antigravity"].contains(connection.kind), let saved = store.loadedFileDate,
              store.snapshot.agents.contains(where: { $0.id == connection.identity }) else { return nil }
        let generation = sourceGeneration
        let fingerprint = sourceFingerprint
        let result: (String, Date?, UInt64?, String?) = await Task.detached {
            let url = URL(fileURLWithPath: connection.path)
            var own = [url]
            if connection.kind == "antigravity" {
                let root = url.deletingLastPathComponent().deletingLastPathComponent()
                own += [URL(fileURLWithPath: url.path + "-wal"), root.appendingPathComponent("brain/\(connection.sessionID)/.system_generated/logs/transcript_full.jsonl")]
            }
            let dates = own.compactMap { try? $0.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate }
            let size = (try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize).flatMap { $0 }.map(UInt64.init)
            let title = connection.kind == "codex" ? CodexSource.displayName(url: url, scope: connection.scope, expectedSession: connection.sessionID) : nil
            return (fingerprint(connection), dates.isEmpty ? nil : dates.max(), size, title)
        }.value
        guard !Task.isCancelled, generation == sourceGeneration, sourceEnabled(connection.kind), isConnected(connection),
              let latest = result.1, latest < saved.addingTimeInterval(-30) else { return nil }
        activitySeed[connection.path] = latest
        var stamp = result.0
        if connection.kind == "codex" {
            codexSizes[connection.path] = result.2
            // Adopted sessions still need their readable title (otherwise 项目 · 会话).
            setSessionDisplayName(connection.identity, result.3)
        }
        if connection.kind == "antigravity" { stamp = antigravityPollStamp(connection.path, stamp, now: .distantPast) }
        return stamp
    }
    func poll(now: Date = .now) async {
        guard !polling else { return }
        polling = true; pendingSourceStates = [:]
        let started = ContinuousClock.now
        var checked = Set<String>()
        defer {
            polling = false; flushSourceStates()
            resumeGrace = Self.resumeAllowance + nextPollDelay(now: now)
            // Wall time of the whole round, including off-main reads (#141 poll p95).
            let elapsed = (ContinuousClock.now - started).components
            pollDurations.record(TimeInterval(elapsed.seconds) + TimeInterval(elapsed.attoseconds) / 1e18)
        }
        // One worker hop per established batch, instead of one hop per file. Initial
        // baselines keep their existing recovery path. Recheck generation after I/O.
        let scanGeneration = sourceGeneration
        let fingerprint = sourceFingerprint
        let due = store.snapshot.connections.filter { c in
            sourceEnabled(c.kind) && baselinedPaths.contains(c.path)
                && (c.kind != "grok-bot-cache" || effectiveGrokScope == c.scope)
                && isDue(c, now: now)
        }
        let fingerprints: [String: String]
        if due.isEmpty { fingerprints = [:] }
        else {
            let scan = Task.detached {
                var result: [String: String] = [:]
                for connection in due {
                    guard !Task.isCancelled else { break }
                    result[connection.path] = fingerprint(connection)
                }
                return result
            }
            fingerprintTask = scan
            fingerprints = await withTaskCancellationHandler {
                await scan.value
            } onCancel: {
                scan.cancel()
            }
            fingerprintTask = nil
        }
        guard !Task.isCancelled, scanGeneration == sourceGeneration else { return }
        for connection in store.snapshot.connections {
            guard sourceEnabled(connection.kind), isConnected(connection) else { continue }
            if connection.kind == "grok-bot-cache", effectiveGrokScope != connection.scope {
                setSourceState(connection.path, .failed("账号范围未确认")); continue
            }
            // Back off by activity tier (#140): a shared Antigravity database or directory change
            // otherwise re-reads hundreds of idle transcripts every 3 s. Dormant ones read nothing.
            if !isDue(connection, now: now) {
                lastPoll[connection.path] = now; continue
            }
            checked.insert(connection.path)
            if stamps[connection.path] == nil, !baselinedPaths.contains(connection.path),
               let stamp = await unchangedSinceLastRun(connection), isConnected(connection) {
                // Nothing was written since Sonori last saved: adopt the stored reports as the
                // baseline instead of re-parsing hundreds of transcripts at launch.
                stamps[connection.path] = stamp; baselinedPaths.insert(connection.path); everBaselinedPaths.insert(connection.path); lastPoll[connection.path] = now
                setSourceState(connection.path, .connected(storedReportCounts[connection.identity] ?? 0))
                continue
            }
            guard !Task.isCancelled, scanGeneration == sourceGeneration, sourceEnabled(connection.kind), isConnected(connection) else { return }
            let generation = sourceGeneration
            do {
                let resumed = lastPoll[connection.path].map { now.timeIntervalSince($0) > resumeGrace } ?? false
                lastPoll[connection.path] = now
                let read = sourceRead; let fingerprint = sourceFingerprint
                let oldStamp = stamps[connection.path]
                let retryDue = cursorRetryAfter[connection.path].map { now >= $0 } ?? false
                let canSkip = !resumed && (connection.kind == "cursor" ? oldStamp != nil && !retryDue : baselinedPaths.contains(connection.path))
                var stamp: String
                if let cached = fingerprints[connection.path] { stamp = cached }
                else { stamp = await Task.detached { fingerprint(connection) }.value }
                if connection.kind == "antigravity" { stamp = antigravityPollStamp(connection.path, stamp, now: now, watchInitially: activitySchedule(connection, now: now).tier == .active) }
                // Re-check after each I/O stage: switching off during metadata reads must
                // not start a subsequent transcript read from the stale poll snapshot.
                guard !Task.isCancelled, generation == sourceGeneration, sourceEnabled(connection.kind), isConnected(connection) else { continue }
                if oldStamp != nil, oldStamp != stamp { lastChange[connection.path] = now }
                if canSkip && oldStamp == stamp { continue }
                // Codex transcripts only grow; skip the full re-parse while appended lines
                // carry no completion, abort or title event.
                if connection.kind == "codex", canSkip, let offset = codexSizes[connection.path] {
                    let path = connection.path
                    let tail = await Task.detached(operation: { Self.codexAppendIsQuiet(path, from: offset) }).value
                    guard !Task.isCancelled, generation == sourceGeneration, sourceEnabled(connection.kind), isConnected(connection) else { continue }
                    if let tail, tail.quiet {
                        codexSizes[path] = tail.size; stamps[path] = stamp; continue
                    }
                }
                // A first baseline read is not activity; its file time seeds the tier instead.
                let seeding = !baselinedPaths.contains(connection.path) && activitySeed[connection.path] == nil
                if !seeding { lastChange[connection.path] = now }
                let isCodex = connection.kind == "codex"
                let (batch, modified, codexSize) = try await Task.detached {
                    // Size before the read, as in `attach`; both stats stay off the main actor.
                    let size = isCodex ? Self.fileSize(connection.path) : nil
                    return (try read(connection, now), seeding ? Self.modificationDate(connection.path) : nil, size)
                }.value
                guard !Task.isCancelled, generation == sourceGeneration, sourceEnabled(connection.kind), isConnected(connection) else { continue }
                guard batch.identity == connection.identity else { throw CodexSourceFailure.changedIdentity }
                if seeding { activitySeed[connection.path] = modified ?? now }
                if connection.kind == "codex" { setSessionDisplayName(batch.identity, batch.displayName) }
                // A retained connection must not resurrect a removed profile for duplicate or expired history.
                let cutoff = now.addingTimeInterval(-InboxRetention.coldAge)
                let hadProfile = store.snapshot.agents.contains(where: { $0.id == batch.identity })
                let incomingReports: [Report]
                if !hadProfile {
                    let stored = Set(store.snapshot.reports.map(\.id))
                    let candidateReports = batch.reports.filter { stored.contains($0.id) || $0.orderingDate >= cutoff }
                    if candidateReports.contains(where: { !stored.contains($0.id) }) {
                        var profile = store.newProfile(id: batch.identity, name: batch.displayName ?? store.historicalName(for: batch.identity),
                            availableVoices: availableVoices())
                        profile.joinedAt = now; profile.isNewSession = true
                        try store.save(profile)
                        incomingReports = candidateReports
                    } else {
                        incomingReports = []
                    }
                } else {
                    incomingReports = batch.reports
                }
                try store.assignProject(workingDirectory: batch.workingDirectory, to: batch.identity)
                let historical = resumed || !baselinedPaths.contains(connection.path)
                let added = try store.receive(incomingReports) { report in
                    historical || (["grok-bot-cache", "yobiru"].contains(connection.kind) && now.timeIntervalSince(connection.kind == "yobiru" ? report.receivedAt : report.occurredAt) > 30)
                }
                if connection.kind == "cursor", batch.reports.isEmpty {
                    // Do not turn an unsettled initial attachment into a live completion at t+30.
                    if resumed { baselinedPaths.remove(connection.path) }
                    setSourceState(connection.path, .waiting)
                } else {
                    baselinedPaths.insert(connection.path); everBaselinedPaths.insert(connection.path)
                    setSourceState(connection.path, .connected(batch.reports.count))
                }
                stamps[connection.path] = stamp
                if isCodex { codexSizes[connection.path] = codexSize }
                cursorRetryAfter[connection.path] = batch.retryAfter
                if added > 0 { notice = historical ? "离线补收 \(added) 条，未自动朗读。" : "收到 \(added) 条新回报。" }
            } catch {
                guard !Task.isCancelled, generation == sourceGeneration, sourceEnabled(connection.kind) else { continue }
                // Retain the successful baseline across transient parse/I/O failures.
                if connection.kind != "codex" { clearBaseline(connection.path) }
                else if case CodexSourceFailure.changedIdentity = error { clearBaseline(connection.path) }
                else if Self.isMissingFile(error) {
                    clearBaseline(connection.path)
                    // Codex archives finished rollouts; follow the file instead of failing forever.
                    if let archived = sourceRoots.archivedCodexTranscript(for: connection.path) {
                        relocate(connection, to: archived.path); continue
                    }
                    setSourceState(connection.path, .ended); continue
                }
                setSourceState(connection.path, .failed(Self.failureMessage(error)))
            }
        }
        finishRound(checked: checked, now: now)
    }
    private nonisolated static func fileSize(_ path: String) -> UInt64? {
        (try? FileManager.default.attributesOfItem(atPath: path)[.size] as? NSNumber)?.uint64Value
    }
    private nonisolated static func modificationDate(_ path: String) -> Date? {
        try? URL(fileURLWithPath: path).resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate
    }
}

extension SourceConnection {
    var identity: AgentIdentity { AgentIdentity(source: kind, accountScope: scope, stableAgentID: sessionID) }
}

enum SourceConnectionState: Equatable {
    /// `ended`: the source file is gone (session finished); not an error.
    case pending, waiting, connected(Int), disabled, ended, failed(String)
    var isConnected: Bool {
        switch self { case .waiting, .connected: true; case .pending, .disabled, .ended, .failed: false }
    }
    var isFailed: Bool { if case .failed = self { return true }; return false }
    var label: String {
        switch self {
        case .pending: "等待读取（首次静默）"
        case .waiting: "已连接 · 等待 assistant 结束且静止 30 秒"
        case .connected(let count): "已连接 · \(count) 条来源回报"
        case .disabled: "已暂停读取"
        case .ended: "会话已结束（来源文件已移走）"
        case .failed(let reason): "读取失败：\(reason)；等待重试"
        }
    }
}
