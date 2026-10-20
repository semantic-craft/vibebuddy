import Foundation
import Combine
import OSLog

public enum InboxFailure: Error { case unsupportedVersion, invalidProfile, conflict, missingAgent, missingReport, queueFull }

/// One writer per application. Speakers, connections and settings persist in the state
/// file; reports and the playback queue are memory only (`LiveRetention`): Sonori reads
/// progress live and keeps no history.
@MainActor public final class InboxStore: ObservableObject {
    @Published public private(set) var snapshot: InboxSnapshot { didSet { speakerCache = nil } }
    /// `speakers` for the current snapshot; cleared on every snapshot change.
    var speakerCache: SpeakerDirectory?
    public var preferredNewSourceVoice: (() -> VoiceProfile?)?
    /// Installed voices offered to a new project speaker so it can sound different (#176).
    public var availableVoices: (() -> [VoiceProfile])?
    public var defaultVoice = VoiceProfile(voiceID: "system-default", language: "zh-CN")
    public let contentStyle: ContentStyleStore
    public let url: URL
    private let persistence: InboxPersistence
    private let writer: BackgroundInboxWriter
    /// Every report ID received in this process, including those trimmed from memory, so a
    /// re-read source tail or a retried hook never speaks the same report twice.
    private(set) var seenReportIDs = Set<String>()
    /// When this process opened the store. A file report dated before it happened while Sonori
    /// was not listening and is history, never live progress (`IntakeOrigin.poll`).
    public let launchedAt: Date
    /// Modification date of the state file when it was opened (nil for a new store): a source
    /// file older than this changed nothing since the last run and needs no parse at launch.
    public private(set) var loadedFileDate: Date?

    public init(url: URL, launchedAt: Date = .now) throws {
        self.url = url
        self.launchedAt = launchedAt
        contentStyle = ContentStyleStore(url: url.deletingLastPathComponent().appendingPathComponent("content-style.json"))
        persistence = InboxPersistence(url: url)
        writer = BackgroundInboxWriter(persistence: persistence)
        var needsSave = false
        if FileManager.default.fileExists(atPath: url.path) {
            loadedFileDate = (try? FileManager.default.attributesOfItem(atPath: url.path))?[.modificationDate] as? Date
            snapshot = try persistence.load()
            for i in snapshot.agents.indices {
                snapshot.agents[i].voice = snapshot.agents[i].voice.binding(snapshot.agents[i].catalogVoice)
            }
        } else { snapshot = InboxSnapshot() }
        needsSave = Self.dropRetiredPlatforms(&snapshot)
        let previousChimes = snapshot.agents.map(\.chime)
        ProgressChime.assign(in: &snapshot.agents, preferences: snapshot.sourcePreferences)
        needsSave = needsSave || previousChimes != snapshot.agents.map(\.chime)
        if needsSave { try persistNow(snapshot) }
    }
    /// Platforms this build no longer knows (Yobiru, retired 2026-10-20). Their connections
    /// would poll into read failures and their speakers would show as 「其他平台」, so the
    /// whole trace goes; nothing else can produce these identities again.
    static let retiredPlatforms: Set<String> = ["yobiru"]
    static func dropRetiredPlatforms(_ snapshot: inout InboxSnapshot) -> Bool {
        let retired = retiredPlatforms
        let before = snapshot
        snapshot.connections.removeAll { retired.contains($0.kind) }
        snapshot.agents.removeAll { retired.contains($0.id.source) }
        snapshot.reports.removeAll { retired.contains($0.agent.source) }
        snapshot.queue.removeAll { $0.source.map(retired.contains) == true }
        snapshot.sourcePreferences?.disconnectedSessions?.removeAll { retired.contains($0.source) }
        for key in retired { snapshot.sourcePreferences?.defaults?[key] = nil }
        return snapshot != before
    }
    /// Synchronous commit for load-time migration; a throw leaves memory unchanged.
    private func persistNow(_ value: InboxSnapshot) throws {
        writer.submit(value)
        try writer.commitNow()
    }
    /// Whether the user pinned a speaker or session; installed by the App from its isolated or
    /// user pin preferences. Pinned speakers keep their reports and stay in the lineup.
    public var isPinned: ((AgentIdentity) -> Bool)?
    /// Profiles kept as if pinned: pinned ones, and sessions whose project speaker is pinned
    /// (a pinned platform speaker is honoured by `LiveRetention` itself).
    public var retentionPins: Set<AgentIdentity> { isPinned.map { speakers.retentionPins($0) } ?? [] }
    /// How many reports stay in memory (`LiveRetention.Limits.live`); tests that count receipts lift it.
    public var retention = LiveRetention.Limits.live
    /// Applies `change`, trims memory to the live rule, publishes the new snapshot and hands
    /// the stored part to the background writer when it changed.
    public func update(_ change: (inout InboxSnapshot) throws -> Void) throws {
        try update(now: .now, change)
    }
    func update(now: Date, _ change: (inout InboxSnapshot) throws -> Void) throws {
        var next = snapshot
        try change(&next)
        let previous = Dictionary(uniqueKeysWithValues: snapshot.agents.map { ($0.id, $0) })
        for i in next.agents.indices {
            let new = next.agents[i]
            if let old = previous[new.id] {
                if old.retainsSession == true || new.hasOverrides
                    || old.name != new.name || old.avatar != new.avatar
                    || old.department != new.department || old.automatic != new.automatic
                    || old.voice != new.voice || old.catalogVoice != new.catalogVoice
                    || old.reading != new.reading || old.milestoneRule != new.milestoneRule {
                    next.agents[i].retainsSession = true
                    next.agents[i].sessionEnded = false
                }
            } else if new.overridesDefaults == true || !new.automatic
                || (new.voice != defaultVoice && new.voice != AgentProfile.defaultSystemVoice)
                || new.catalogVoice != nil || new.reading != nil || new.milestoneRule != MilestoneRule() {
                next.agents[i].retainsSession = true
                next.agents[i].sessionEnded = false
            }
        }
        ProgressChime.assign(in: &next.agents, preferences: next.sourcePreferences)
        LiveRetention.apply(to: &next, now: now, pinned: retentionPins, limits: retention)
        guard next != snapshot else { return }
        guard InboxPersistence.stored(next) != InboxPersistence.stored(snapshot) else { snapshot = next; return }
        guard persistDelay > 0 else {
            writer.submit(next)
            // A failed commit throws before the snapshot swap, so memory and disk
            // keep the previous generation.
            try writer.commitNow()
            snapshot = next
            return
        }
        // Coalesce bursts (attach, cleanup, speaker edits) into one write.
        snapshot = next
        writer.submit(next)
        guard pendingPersist == nil else { return }
        // The window commits on the writer queue without waiting (#136 review):
        // the main thread never blocks on a scheduled write.
        let work = DispatchWorkItem { [weak self] in MainActor.assumeIsolated { self?.commitWindow() } }
        pendingPersist = work
        DispatchQueue.main.asyncAfter(deadline: .now() + persistDelay, execute: work)
    }
    /// Seconds to coalesce writes; 0 writes synchronously (tests, CLI checks).
    public var persistDelay: TimeInterval = 0
    private var pendingPersist: DispatchWorkItem?
    public private(set) var persistFailure: String?
    /// Orders commit outcomes: only the latest requested commit may set
    /// `persistFailure`, so a late background result never overwrites a newer flush.
    private var commitTicket = 0
    /// Writes any pending change now and waits for it (quit, system sleep). Always offers
    /// the current snapshot so a retry after a failed commit uses the latest memory; an
    /// unchanged document writes nothing.
    public func flush() {
        pendingPersist?.cancel(); pendingPersist = nil
        commitTicket += 1
        do {
            writer.submit(snapshot)
            try writer.commitNow()
            persistFailure = nil
        } catch { persistFailure = "\(error)" }
    }
    /// Writes any pending change now and suspends until the writer committed it, without
    /// blocking the main thread (hook acknowledgement). Returns the commit failure, or nil.
    public func commitDurably() async -> String? {
        guard persistDelay > 0 else { flush(); return persistFailure }
        pendingPersist?.cancel(); pendingPersist = nil
        commitTicket += 1
        let ticket = commitTicket
        writer.submit(snapshot)
        let failure = await withCheckedContinuation { (continuation: CheckedContinuation<String?, Never>) in
            writer.commitInBackground { continuation.resume(returning: $0) }
        }
        finishBackgroundCommit(ticket, failure: failure)
        return failure
    }
    private func commitWindow() {
        pendingPersist = nil
        commitTicket += 1
        let ticket = commitTicket
        writer.submit(snapshot)
        writer.commitInBackground { [weak self] failure in
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated { self?.finishBackgroundCommit(ticket, failure: failure) }
            }
        }
    }
    private func finishBackgroundCommit(_ ticket: Int, failure: String?) {
        guard ticket == commitTicket else { return }
        persistFailure = failure
    }
    public func save(_ profile: AgentProfile) throws {
        guard !profile.id.source.isEmpty, !profile.id.accountScope.isEmpty, !profile.id.stableAgentID.isEmpty,
              !profile.voice.voiceID.isEmpty, (0...1).contains(profile.voice.rate), (0...1).contains(profile.voice.volume) else { throw InboxFailure.invalidProfile }
        let suggested = !snapshot.agents.contains(where: { $0.id.source == profile.id.source })
            && snapshot.sourcePreferences?.defaults?[profile.id.source] == nil ? preferredNewSourceVoice?() : nil
        try update { state in
            if let suggested {
                var defaults = PlatformDefaults(); defaults.voice = suggested
                var reading = ReadingSettings(); reading.summary = true; reading.language = .ja
                defaults.reading = state.milestoneReading ?? reading
                if state.sourcePreferences == nil { state.sourcePreferences = SourcePreferences() }
                if state.sourcePreferences?.defaults == nil { state.sourcePreferences?.defaults = [:] }
                state.sourcePreferences?.defaults?[profile.id.source] = defaults
            }
            if let i = state.agents.firstIndex(where: { $0.id == profile.id }) { state.agents[i] = profile }
            else { state.agents.append(profile) }
            if profile.id.isMergedSession, state.agents.contains(where: \.id.isPlatformSpeaker),
               !state.agents.contains(where: { $0.id == profile.id.platformSpeakerID }) {
                state.agents.append(Self.platformSpeakerProfile(profile.id.source, voice: defaultVoice))
            }
        }
    }
    /// Returns false for an exact retry. Conflicting native IDs never overwrite evidence.
    @discardableResult public func receive(_ report: Report, historical: Bool) throws -> Bool {
        try receive([report], historical: { _ in historical }) > 0
    }
    /// One source read is one atomic receipt. A report seen before in this process, whether
    /// still in memory or already trimmed, is never taken again; a conflicting batch leaves
    /// the previous snapshot intact.
    @discardableResult public func receive(_ reports: [Report], historical: (Report) -> Bool) throws -> Int {
        guard !reports.isEmpty else { return 0 }
        var existing = Dictionary(uniqueKeysWithValues: snapshot.reports.map { ($0.id, $0) })
        let profiles = Dictionary(uniqueKeysWithValues: snapshot.agents.map { ($0.id, $0) })
        var aliases = snapshot.sourceReportAliases ?? [:]
        var aliased = Set(aliases.values)
        var additions: [(Report, Bool)] = []
        func hookSession(_ report: Report) -> String { report.agent.source + "\u{0}" + report.agent.stableAgentID }
        let needsHookIndex = snapshot.reports.contains { $0.hookReceipt != nil } || reports.contains { $0.hookReceipt != nil }
        var hookCandidates = needsHookIndex ? Dictionary(grouping: snapshot.reports, by: hookSession) : [:]
        for report in reports {
            if let target = aliases[report.id] {
                if let old = existing[target], old.hookReceipt != nil || report.hookReceipt != nil {
                    guard old.text == report.text else { throw InboxFailure.conflict }
                }
                continue
            }
            let isHistorical = historical(report)
            if let old = existing[report.id] {
                if old.hookReceipt != nil || report.hookReceipt != nil {
                    guard old.text == report.text else { throw InboxFailure.conflict }
                    continue
                }
                // Older Cursor readers substituted file creation time. An unknown-time reread
                // of the exact same native ID must not conflict or rewrite that record.
                let legacyCursorTime = report.agent.source == "cursor" && report.sourceTimeUnknown == true
                    && old.sourceTimeUnknown == nil && old.occurredAt.timeIntervalSince1970 > 0
                    && (report.nativeID.hasPrefix("byte:") || report.nativeID.hasPrefix("line:"))
                guard old.text == report.text, old.occurredAt == report.occurredAt || legacyCursorTime,
                      old.sourceStatus == report.sourceStatus else { throw InboxFailure.conflict }
                continue
            }
            // Trimmed from memory: a re-read tail or a retried delivery, not news.
            if seenReportIDs.contains(report.id) { continue }
            // Cross-transport aliases are one-to-one. Native Codex turns are exact;
            // Cursor uses a verified transcript byte-offset ID. Equal text across two file turns
            // or two hook generations is never sufficient.
            if let old = hookCandidates[hookSession(report)]?.first(where: { old in
                guard (old.hookReceipt != nil) != (report.hookReceipt != nil),
                      old.agent.source == report.agent.source, old.agent.stableAgentID == report.agent.stableAgentID,
                      old.agent.accountScope.components(separatedBy: ":").prefix(3) == report.agent.accountScope.components(separatedBy: ":").prefix(3),
                      old.text == report.text, !aliased.contains(old.id) else { return false }
                if report.agent.source == "codex" { return old.nativeID == report.nativeID }
                if report.agent.source == "cursor", let native = (old.hookReceipt ?? report.hookReceipt)?.fileNativeID {
                    return native == (old.hookReceipt == nil ? old.nativeID : report.nativeID)
                }
                return false
            }) {
                aliases[report.id] = old.id; aliased.insert(old.id); continue
            }
            guard profiles[report.agent] != nil else { throw InboxFailure.missingAgent }
            existing[report.id] = report; additions.append((report, isHistorical))
            if needsHookIndex { hookCandidates[hookSession(report), default: []].append(report) }
        }
        guard !additions.isEmpty || aliases != (snapshot.sourceReportAliases ?? [:]) else { return 0 }
        var resolved: [AgentIdentity: AgentProfile] = [:]
        for id in Set(additions.map { $0.0.agent }) { resolved[id] = profiles[id].map { resolvedProfile($0) } }
        try update { state in
            if !aliases.isEmpty { state.sourceReportAliases = aliases }
            let active = Set(additions.map { $0.0.agent })
            for index in state.agents.indices where active.contains(state.agents[index].id) { state.agents[index].sessionEnded = false }
            for (report, isHistorical) in additions {
                guard let profile = profiles[report.agent], let effective = resolved[report.agent] else { throw InboxFailure.missingAgent }
                var value = report
                value.speakerName = profile.name; value.isLiveReceipt = !isHistorical
                value.tier = effective.milestoneRule.tier(for: report.text)
                let platformEnabled = (state.sourcePreferences ?? SourcePreferences()).isEnabled(platform: report.agent.source)
                if !isHistorical && platformEnabled && report.automaticEligible != false && state.automatic && profile.automatic && !state.isQuiet(at: .now) && state.queue.count < 10 {
                    state.queue.append(SpeechJob(report: report, profile: effective, textService: state.textService, automatic: true, defaultReading: state.milestoneReading)); value.playback = .queued
                }
                state.reports.append(value)
            }
        }
        for (report, _) in additions { seenReportIDs.insert(report.id) }
        return additions.count
    }
    /// Trims memory to the live rule with an explicit clock (the minute cleanup and tests).
    public func trim(now: Date = .now) throws {
        try update(now: now) { _ in }
    }
    /// Short-lived session cleanup (#139). A session profile leaves the lineup once it was never
    /// customized, has no active or warm connection, and has no report left in memory for
    /// `SourceActivityPolicy.warmWindow` since it joined (the lineup is for live progress);
    /// after seven days without a report it is marked ended. Session IDs the user pinned stay.
    public func cleanUpSessions(now: Date = .now, pinned: Set<AgentIdentity> = [], activeConnections: Set<AgentIdentity> = []) throws {
        let effectivePinned = pinned.union(retentionPins)
        let latest = Dictionary(grouping: snapshot.reports, by: \.agent).mapValues { $0.map(\.receivedAt).max()! }
        var liveConnections = activeConnections
        for connection in snapshot.connections {
            if let created = connection.createdAt,
               SourceActivityPolicy.schedule(lastChange: created, now: now).tier <= .warm {
                liveConnections.insert(connection.identityValue)
            }
        }
        var ended = Set<AgentIdentity>(), removed = Set<AgentIdentity>(), initialize = Set<AgentIdentity>(), retainSticky = Set<AgentIdentity>()
        for profile in snapshot.agents {
            guard Self.isShortLivedSession(profile.id) else { continue }
            if pinned.contains(profile.id) || profile.hasSavedChoices(defaultVoice: defaultVoice, reports: snapshot.reports) {
                if profile.retainsSession != true { retainSticky.insert(profile.id) }
                continue
            }
            if LiveRetention.isProtected(profile.id, pinned: effectivePinned) { continue }
            let latestReport = latest[profile.id]
            let activity = latestReport ?? profile.joinedAt ?? now
            if latestReport == nil && profile.joinedAt == nil { initialize.insert(profile.id) }
            if liveConnections.contains(profile.id) { continue }
            let age = now.timeIntervalSince(activity)
            if age >= LiveRetention.maxAge || (latestReport == nil && age >= SourceActivityPolicy.warmWindow) {
                removed.insert(profile.id)
            } else if age >= 7 * 24 * 60 * 60 { ended.insert(profile.id) }
        }
        // A project speaker has no reports of its own; it goes with its last session (#176).
        let liveProjects = Set(snapshot.agents.filter { !removed.contains($0.id) }.compactMap { profile in
            profile.project.map { AgentIdentity.projectSpeaker(profile.id.source, project: $0) }
        })
        for profile in snapshot.agents where profile.id.isProjectSpeaker && !liveProjects.contains(profile.id) {
            if effectivePinned.contains(profile.id) || profile.hasSavedChoices(defaultVoice: defaultVoice, reports: snapshot.reports) { continue }
            removed.insert(profile.id)
        }
        guard !removed.isEmpty || !initialize.isEmpty || !retainSticky.isEmpty
            || snapshot.agents.contains(where: { ($0.sessionEnded == true) != ended.contains($0.id) }) else { return }
        do {
            try update(now: now) { state in
                let names = Dictionary(uniqueKeysWithValues: state.agents.map { ($0.id, $0.name) })
                for i in state.reports.indices where removed.contains(state.reports[i].agent) {
                    state.reports[i].speakerName = names[state.reports[i].agent]
                }
                state.agents.removeAll { removed.contains($0.id) }
                for i in state.agents.indices {
                    let id = state.agents[i].id
                    if retainSticky.contains(id) {
                        state.agents[i].retainsSession = true
                        state.agents[i].sessionEnded = false
                    } else {
                        state.agents[i].sessionEnded = ended.contains(id)
                    }
                    if initialize.contains(id) { state.agents[i].joinedAt = now }
                }
            }
        } catch {
            persistFailure = "\(error)"
            Logger(subsystem: "Sonori", category: "Inbox").error("Session cleanup failed: \(String(describing: error), privacy: .private)")
            throw error
        }
    }
    private static func isShortLivedSession(_ id: AgentIdentity) -> Bool {
        !id.isPlatformSpeaker && !id.isProjectSpeaker && Platform.named(id.source)?.isShortLived == true
    }
    public func historicalName(for identity: AgentIdentity) -> String {
        snapshot.reports.last(where: { $0.agent == identity && $0.speakerName != nil })?.speakerName
            ?? "#" + identity.stableAgentID.suffix(6)
    }
    /// The newest reports in history order (the menu bar's recent list).
    public func recentReports(_ count: Int) -> [Report] {
        Array(LiveRetention.ordered(snapshot.reports).prefix(count))
    }
    public func enqueue(_ id: String) throws {
        guard let report = snapshot.reports.first(where: { $0.id == id }) else { throw InboxFailure.missingReport }
        try enqueue(report)
    }
    /// Replays a report still in memory.
    public func enqueue(_ report: Report) throws {
        let id = report.id
        guard snapshot.reports.contains(where: { $0.id == id }) else { throw InboxFailure.missingReport }
        // Cleaned-up sessions remain replayable without returning to the lineup.
        let profile = snapshot.agents.first(where: { $0.id == report.agent })
            ?? newProfile(id: report.agent, name: report.speakerName ?? historicalName(for: report.agent), availableVoices: [])
        if snapshot.queue.contains(where: { $0.reportID == id }) { return }
        guard snapshot.queue.count < 10 else { throw InboxFailure.queueFull }
        try update { state in
            state.queue.append(SpeechJob(report: report, profile: resolvedProfile(profile), textService: state.textService, defaultReading: state.milestoneReading))
            let i = state.reports.firstIndex { $0.id == id }!
            state.reports[i].playback = .queued; state.reports[i].failure = nil; state.reports[i].actualVoice = nil; state.reports[i].voiceFallback = nil
        }
    }
    public func prepared(_ job: SpeechJob, result: ProcessedText?, text: String, failure: String? = nil) throws {
        try update { state in
            guard let q = state.queue.firstIndex(where: { $0.id == job.id }),
                  let r = state.reports.firstIndex(where: { $0.id == job.reportID }) else { throw InboxFailure.missingReport }
            state.queue[q].preparedText = text
            state.reports[r].textFailure = failure
            state.reports[r].processed = result
            state.reports[r].summary = result?.settings.summary == true ? result?.text : nil
        }
    }
    public func started(_ job: SpeechJob, fallback: String? = nil) throws {
        try update { state in
            guard let i = state.reports.firstIndex(where: { $0.id == job.reportID }) else { throw InboxFailure.missingReport }
            state.reports[i].playback = .playing; state.reports[i].actualVoice = job.tier == .cue ? nil : job.voice; state.reports[i].voiceFallback = fallback
        }
    }
    /// Undoes `started` when the audio never began (the player refused to start): the job
    /// stays queued and the report forgets the voice it was about to use.
    public func notStarted(_ job: SpeechJob) throws {
        try update { state in
            guard let i = state.reports.firstIndex(where: { $0.id == job.reportID }) else { throw InboxFailure.missingReport }
            state.reports[i].actualVoice = nil; state.reports[i].voiceFallback = nil; state.reports[i].playback = .queued
        }
    }
    public func finish(_ job: SpeechJob, state result: PlaybackState, failure: String? = nil) throws {
        try update { state in
            state.queue.removeAll { $0.id == job.id }
            guard let i = state.reports.firstIndex(where: { $0.id == job.reportID }) else { throw InboxFailure.missingReport }
            state.reports[i].playback = result; state.reports[i].failure = failure
        }
    }
    public func removePending(except activeID: UUID?) throws {
        try update { state in
            let removed = state.queue.filter { $0.id != activeID }.map(\.reportID)
            state.queue.removeAll { $0.id != activeID }
            for i in state.reports.indices where removed.contains(state.reports[i].id) { state.reports[i].playback = .unplayed }
        }
    }
}
