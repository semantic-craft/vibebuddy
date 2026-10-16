import Foundation
import Combine

public enum InboxFailure: Error { case unsupportedVersion, invalidProfile, conflict, missingAgent, missingReport, queueFull }

/// One writer per application; an atomic manifest commits metadata and immutable report bodies.
@MainActor public final class InboxStore: ObservableObject {
    @Published public private(set) var snapshot: InboxSnapshot
    public var preferredNewSourceVoice: (() -> VoiceProfile?)?
    public var defaultVoice = VoiceProfile(voiceID: "system-default", language: "zh-CN")
    public let contentStyle: ContentStyleStore
    private let url: URL
    /// The v4 manifest location; the health self-check sizes it with its body files (#141).
    public var fileURL: URL { url }
    let persistence: InboxPersistence
    /// Storage backend for updates; tests inject a writer to observe or block commits (#136).
    var writer: InboxWriting
    /// Modification date of the store file when it was opened (nil for a new store).
    public private(set) var loadedFileDate: Date?
    public init(url: URL) throws {
        self.url = url
        contentStyle = ContentStyleStore(url: url.deletingLastPathComponent().appendingPathComponent("content-style.json"))
        persistence = InboxPersistence(url: url)
        writer = BackgroundInboxWriter(persistence: persistence)
        var needsMigration = false
        if FileManager.default.fileExists(atPath: url.path) {
            loadedFileDate = (try? FileManager.default.attributesOfItem(atPath: url.path))?[.modificationDate] as? Date
            let loaded = try persistence.load()
            snapshot = loaded.0
            needsMigration = loaded.1
            guard [1, 2, 3].contains(snapshot.version) else { throw InboxFailure.unsupportedVersion }
            needsMigration = needsMigration || snapshot.version < 3
            snapshot.version = 3
            for i in snapshot.agents.indices {
                snapshot.agents[i].voice = snapshot.agents[i].voice.binding(snapshot.agents[i].catalogVoice)
            }
            for i in snapshot.queue.indices {
                snapshot.queue[i].voice = snapshot.queue[i].voice.binding(snapshot.queue[i].catalogVoice)
            }
        } else { snapshot = InboxSnapshot() }
        // One-time backlog fold: history imported on attach got receivedAt = attach time, which
        // kept every old session "recent" for the 7/30-day cleanup. Date it by its source time.
        // Idempotent, so it simply runs on every load.
        for i in snapshot.reports.indices where snapshot.reports[i].sourceTimeUnknown != true && snapshot.reports[i].isLiveReceipt != true && snapshot.reports[i].occurredAt < snapshot.reports[i].receivedAt {
            snapshot.reports[i].receivedAt = snapshot.reports[i].occurredAt; needsMigration = true
        }
        let previousChimes = snapshot.agents.map(\.chime)
        ProgressChime.assign(in: &snapshot.agents, preferences: snapshot.sourcePreferences)
        needsMigration = needsMigration || previousChimes != snapshot.agents.map(\.chime)
        // Interrupted speech is resumable only after explicit user action.
        if !snapshot.queue.isEmpty {
            snapshot.paused = true
            for i in snapshot.reports.indices where snapshot.reports[i].playback == .playing {
                snapshot.reports[i].playback = .queued
            }
            try persistNow(snapshot)
        } else if needsMigration { try persistNow(snapshot) }
    }
    /// Synchronous commit for load-time migration; a throw leaves memory unchanged.
    private func persistNow(_ value: InboxSnapshot) throws {
        writer.submit(value)
        try writer.commitNow()
    }
    /// Installed by the App after loading its isolated or user pin preferences.
    public var retentionPins: (() -> Set<AgentIdentity>)?
    /// Applies `change`, publishes the new snapshot and hands it to the background
    /// writer. Returns the change set this update produced; an empty one triggers
    /// no write at all (the existing "empty change, no write" semantics).
    @discardableResult public func update(_ change: (inout InboxSnapshot) throws -> Void) throws -> InboxChangeSet {
        var next = snapshot
        try change(&next)
        let previous = Dictionary(uniqueKeysWithValues: snapshot.agents.map { ($0.id, $0) })
        for i in next.agents.indices {
            guard let old = previous[next.agents[i].id] else { continue }
            let new = next.agents[i]
            if old.retainsSession == true || new.hasOverrides || old.name != new.name || old.avatar != new.avatar
                || old.department != new.department || old.automatic != new.automatic {
                next.agents[i].retainsSession = true
                next.agents[i].sessionEnded = false
            }
        }
        ProgressChime.assign(in: &next.agents, preferences: next.sourcePreferences)
        if let retentionPins { Self.pruneHistory(&next, now: .now, pinned: retentionPins()) }
        let changeSet = InboxChangeSet.diff(snapshot, next)
        guard !changeSet.isEmpty else { return changeSet }
        guard persistDelay > 0 else {
            writer.submit(next)
            // A failed commit throws before the snapshot swap, so memory and disk
            // keep the previous generation (LiteStorage failure semantics).
            try writer.commitNow()
            snapshot = next
            return changeSet
        }
        // Coalesce bursts (attach, cleanup, playback state) into one write of the multi-MB store.
        snapshot = next
        writer.submit(next)
        guard pendingPersist == nil else { return changeSet }
        // The window commits on the writer queue without waiting (#136 review):
        // the main thread never blocks on a scheduled write.
        let work = DispatchWorkItem { [weak self] in MainActor.assumeIsolated { self?.commitWindow() } }
        pendingPersist = work
        DispatchQueue.main.asyncAfter(deadline: .now() + persistDelay, execute: work)
        return changeSet
    }
    /// Seconds to coalesce writes; 0 writes synchronously (tests, CLI checks).
    public var persistDelay: TimeInterval = 0
    private var pendingPersist: DispatchWorkItem?
    public private(set) var persistFailure: String?
    /// Orders commit outcomes: only the latest requested commit may set
    /// `persistFailure`, so a late background result never overwrites a newer flush.
    private var commitTicket = 0
    /// Writer metrics for the health self-check (#141).
    /// Lock-protected in `InboxPersistence`; a commit still in flight on the
    /// writer is not counted yet.
    public var commitCount: Int { persistence.manifestWrites }
    public var writtenBytes: Int { persistence.bytesWritten }
    /// Writes any pending change now and waits for it (quit, system sleep, hook
    /// acknowledgement). Always offers the current snapshot so a retry after a
    /// failed commit uses the latest memory; an unchanged snapshot commits
    /// nothing (digest match). Queues behind any background commit in flight.
    public func flush() {
        pendingPersist?.cancel(); pendingPersist = nil
        commitTicket += 1
        do {
            writer.submit(snapshot)
            try writer.commitNow()
            persistFailure = nil
        } catch { persistFailure = "\(error)" }
    }
    /// Coalescing window elapsed (cooperative mode): hand the latest snapshot to
    /// the writer queue and return at once. The outcome comes back to the main
    /// thread and lands in `persistFailure`; a failed generation stays staged
    /// and is retried by the next window or flush.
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
            if profile.id.usesPlatformSpeaker, state.agents.contains(where: \.id.isPlatformSpeaker),
               !state.agents.contains(where: { $0.id == profile.id.speaker }) {
                state.agents.append(Self.platformSpeakerProfile(profile.id.source, voice: defaultVoice))
            }
        }
    }
    /// Returns false for an exact retry. Conflicting native IDs never overwrite evidence.
    @discardableResult public func receive(_ report: Report, historical: Bool) throws -> Bool {
        try receive([report], historical: { _ in historical }) > 0
    }
    /// One source read is one atomic receipt transaction. Index once, publish and persist
    /// once, including retention; a conflicting batch leaves the previous snapshot intact.
    @discardableResult public func receive(_ reports: [Report], historical: (Report) -> Bool) throws -> Int {
        guard !reports.isEmpty else { return 0 }
        var existing = Dictionary(uniqueKeysWithValues: snapshot.reports.map { ($0.id, $0) })
        let profiles = Dictionary(uniqueKeysWithValues: snapshot.agents.map { ($0.id, $0) })
        let legacy = Dictionary(grouping: snapshot.reports.filter { $0.nativeID.hasPrefix("line:") || $0.nativeID.hasPrefix("msg:") }, by: \.agent)
        var aliases = snapshot.sourceReportAliases ?? [:]
        var aliased = Set(aliases.values)
        var additions: [(Report, Bool)] = []
        func hookSession(_ report: Report) -> String { report.agent.source + "\u{0}" + report.agent.stableAgentID }
        let needsHookIndex = snapshot.reports.contains { $0.hookReceipt != nil } || reports.contains { $0.hookReceipt != nil }
        var hookCandidates = needsHookIndex ? Dictionary(grouping: snapshot.reports, by: hookSession) : [:]
        for report in reports {
            if let target = aliases[report.id], let old = existing[target] {
                if old.hookReceipt != nil || report.hookReceipt != nil {
                    guard old.text == report.text else { throw InboxFailure.conflict }
                }
                continue
            }
            let isHistorical = historical(report)
            if isHistorical, report.nativeID.hasPrefix("byte:"),
               let old = legacy[report.agent]?.last(where: { $0.text == report.text && !aliased.contains($0.id) }) {
                aliases[report.id] = old.id; aliased.insert(old.id); continue
            }
            if let old = existing[report.id] {
                if old.hookReceipt != nil || report.hookReceipt != nil {
                    guard old.text == report.text else { throw InboxFailure.conflict }
                    continue
                }
                // Older Cursor readers substituted file creation time. An unknown-time reread
                // of the exact same native ID must not conflict or rewrite that historical record.
                let legacyCursorTime = report.agent.source == "cursor" && report.sourceTimeUnknown == true
                    && old.sourceTimeUnknown == nil && old.occurredAt.timeIntervalSince1970 > 0
                    && (report.nativeID.hasPrefix("byte:") || report.nativeID.hasPrefix("line:"))
                guard old.text == report.text, old.occurredAt == report.occurredAt || legacyCursorTime,
                      old.sourceStatus == report.sourceStatus else { throw InboxFailure.conflict }
                continue
            }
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
                let platformEnabled = SourceKind(rawValue: report.agent.source).map { (state.sourcePreferences ?? SourcePreferences()).isEnabled($0) } ?? true
                if !isHistorical && platformEnabled && report.automaticEligible != false && state.automatic && profile.automatic && !state.isQuiet(at: .now) && state.queue.count < 10 {
                    state.queue.append(SpeechJob(report: report, profile: effective, textService: state.textService, automatic: true, defaultReading: state.milestoneReading)); value.playback = .queued
                }
                state.reports.append(value)
            }
        }
        return additions.count
    }
    /// Only profiles/display metadata change. Connections and source files remain untouched.
    public func cleanUpSessions(now: Date = .now, pinned: Set<AgentIdentity> = []) throws {
        let latest = Dictionary(grouping: snapshot.reports, by: \.agent).mapValues { $0.map(\.receivedAt).max()! }
        var ended = Set<AgentIdentity>(), removed = Set<AgentIdentity>(), initialize = Set<AgentIdentity>()
        for profile in snapshot.agents {
            guard SourceKind(rawValue: profile.id.source)?.isShortLived == true else { continue }
            if profile.hasOverrides || profile.retainsSession == true || pinned.contains(profile.id) { continue }
            let activity = latest[profile.id] ?? profile.joinedAt ?? now
            if latest[profile.id] == nil && profile.joinedAt == nil { initialize.insert(profile.id) }
            let age = now.timeIntervalSince(activity)
            if age >= 30 * 24 * 60 * 60 { removed.insert(profile.id) }
            else if age >= 7 * 24 * 60 * 60 { ended.insert(profile.id) }
        }
        guard !removed.isEmpty || !initialize.isEmpty || snapshot.agents.contains(where: { ($0.sessionEnded == true) != ended.contains($0.id) }) else { return }
        try update { state in
            let names = Dictionary(uniqueKeysWithValues: state.agents.map { ($0.id, $0.name) })
            for i in state.reports.indices where removed.contains(state.reports[i].agent) {
                state.reports[i].speakerName = names[state.reports[i].agent]
            }
            state.agents.removeAll { removed.contains($0.id) }
            for i in state.agents.indices {
                state.agents[i].sessionEnded = ended.contains(state.agents[i].id)
                if initialize.contains(state.agents[i].id) { state.agents[i].joinedAt = now }
            }
        }
    }
    public func historicalName(for identity: AgentIdentity) -> String {
        snapshot.reports.last(where: { $0.agent == identity && $0.speakerName != nil })?.speakerName
            ?? "#" + identity.stableAgentID.suffix(6)
    }
    public func enqueue(_ id: String) throws {
        guard let report = snapshot.reports.first(where: { $0.id == id }) else { throw InboxFailure.missingReport }
        // Cleaned-up sessions remain replayable without returning to the lineup.
        let profile = snapshot.agents.first(where: { $0.id == report.agent })
            ?? newProfile(id: report.agent, name: historicalName(for: report.agent), availableVoices: [])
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
    public func markRead(_ id: String, _ value: Bool) throws {
        try update { state in
            guard let i = state.reports.firstIndex(where: { $0.id == id }) else { throw InboxFailure.missingReport }
            state.reports[i].isRead = value
        }
    }
    /// Marks every stored report, independent of history pagination and filters.
    public func markAllRead() throws {
        guard snapshot.reports.contains(where: { !$0.isRead }) else { return }
        try update { state in
            for i in state.reports.indices { state.reports[i].isRead = true }
        }
    }
    public func started(_ job: SpeechJob, fallback: String? = nil) throws {
        try update { state in
            guard let i = state.reports.firstIndex(where: { $0.id == job.reportID }) else { throw InboxFailure.missingReport }
            state.reports[i].playback = .playing; state.reports[i].actualVoice = job.tier == .cue ? nil : job.voice; state.reports[i].voiceFallback = fallback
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
