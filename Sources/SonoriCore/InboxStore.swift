import Foundation
import Combine
import OSLog

public enum InboxFailure: Error { case unsupportedVersion, invalidProfile, conflict, missingAgent, missingReport, queueFull }

/// One writer per application. On SQLite (#137) each commit is one transaction over
/// the changed rows; on JSON an atomic manifest commits metadata and immutable report bodies.
@MainActor public final class InboxStore: ObservableObject {
    @Published public private(set) var snapshot: InboxSnapshot { didSet { speakerCache = nil } }
    /// Bumped on every published change, including cold-zone changes that leave
    /// `snapshot` alone (#138); paged history views reload on it.
    @Published public internal(set) var revision = 0
    /// The latest cold-zone trim (#138), nil until one removed something.
    @Published public internal(set) var coldTrim: InboxColdTrim?
    /// History-ordered index of `snapshot.reports` (#138).
    private(set) var hotIndex = HotIndex()
    /// Pins the hot zone was last trimmed with; a pin change re-trims.
    private var trimmedPins: Set<AgentIdentity>?
    /// `speakers` for the current snapshot; cleared on every snapshot change.
    var speakerCache: SpeakerDirectory?
    public var preferredNewSourceVoice: (() -> VoiceProfile?)?
    /// Installed voices offered to a new project speaker so it can sound different (#176).
    public var availableVoices: (() -> [VoiceProfile])?
    public var defaultVoice = VoiceProfile(voiceID: "system-default", language: "zh-CN")
    public let contentStyle: ContentStyleStore
    private let url: URL
    private let databaseURL: URL?
    /// The store file the health self-check sizes (#141): `inbox.sqlite` (with its
    /// WAL) on SQLite, otherwise the v4 manifest with its body files.
    public var fileURL: URL { database != nil ? (databaseURL ?? url) : url }
    let persistence: InboxPersistence
    /// Storage backend for updates; tests inject a writer to observe or block commits (#136).
    var writer: InboxWriting
    /// The SQLite writer when the store runs on SQLite (#137); nil on JSON.
    let database: SQLiteInboxWriter?
    /// Why the store runs on JSON although SQLite was requested (a failed v4
    /// migration, retried on the next launch). Shown in the status panel.
    public let storageNotice: String?
    public var usesDatabase: Bool { database != nil }
    /// Modification date of the store file when it was opened (nil for a new store).
    public private(set) var loadedFileDate: Date?
    /// JSON-only store (v4 manifest plus body files).
    public convenience init(url: URL) throws { try self.init(url: url, database: nil) }
    /// With `database`, the inbox lives in SQLite (#137). An existing JSON store at
    /// `url` is migrated in one verified transaction on first open and then renamed
    /// to `.migrated-<timestamp>`; if SQLite cannot take over, the store keeps
    /// running on JSON and `storageNotice` says why.
    public init(url: URL, database databaseURL: URL?) throws {
        self.url = url
        self.databaseURL = databaseURL
        contentStyle = ContentStyleStore(url: url.deletingLastPathComponent().appendingPathComponent("content-style.json"))
        persistence = InboxPersistence(url: url)
        var opened: (writer: SQLiteInboxWriter, snapshot: InboxSnapshot, date: Date?)?
        var notice: String?
        if let databaseURL {
            switch try InboxDatabaseOpening.open(database: databaseURL, legacy: persistence) {
            case let .database(writer, snapshot, date): opened = (writer, snapshot, date)
            case .json(let reason): notice = reason
            }
        }
        storageNotice = notice
        database = opened?.writer
        writer = opened?.writer ?? BackgroundInboxWriter(persistence: persistence)
        var needsMigration = false
        if let opened {
            loadedFileDate = opened.date
            snapshot = opened.snapshot
            guard [1, 2, 3].contains(snapshot.version) else { throw InboxFailure.unsupportedVersion }
            // The writer diffs against what the database holds, so an unchanged
            // snapshot commits nothing.
            needsMigration = true
            snapshot.version = 3
            for i in snapshot.agents.indices {
                snapshot.agents[i].voice = snapshot.agents[i].voice.binding(snapshot.agents[i].catalogVoice)
            }
            for i in snapshot.queue.indices {
                snapshot.queue[i].voice = snapshot.queue[i].voice.binding(snapshot.queue[i].catalogVoice)
            }
        } else if FileManager.default.fileExists(atPath: url.path) {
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
        needsMigration = Self.dropRetiredPlatforms(&snapshot) || needsMigration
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
        hotIndex = HotIndex(snapshot.reports)
        coldTrim = try? database?.database.lastColdTrim()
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
    /// user pin preferences. Until it is installed the hot zone is never trimmed.
    public var isPinned: ((AgentIdentity) -> Bool)?
    /// Live-listening retention (`InboxRetention.SessionLimits.live`, set by the App): only
    /// the newest reports of the most recent sessions are kept, and a session without a
    /// report left leaves the lineup. Nil keeps the 30-day history.
    public var sessionLimits: InboxRetention.SessionLimits?
    /// Profiles whose history is kept: pinned ones, and sessions whose project speaker is pinned
    /// (a pinned platform speaker is honoured by `InboxRetention` itself).
    public var retentionPins: Set<AgentIdentity>? { isPinned.map { speakers.retentionPins($0) } }
    /// Applies `change`, publishes the new snapshot and hands it to the background
    /// writer. Returns the change set this update produced; an empty one triggers
    /// no write at all (the existing "empty change, no write" semantics).
    @discardableResult public func update(_ change: (inout InboxSnapshot) throws -> Void) throws -> InboxChangeSet {
        try update(trimmingAt: nil, pinned: nil, change)
    }
    /// With `now`, the hot zone is trimmed with that clock and `pinned` even when
    /// nothing was added (the minute cleanup); otherwise it is trimmed only when
    /// reports were added or the installed pins changed (#138).
    @discardableResult func update(trimmingAt now: Date?, pinned explicitPins: Set<AgentIdentity>?,
                                   _ change: (inout InboxSnapshot) throws -> Void) throws -> InboxChangeSet {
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
        var changeSet = InboxChangeSet.diff(snapshot, next)
        var index = hotIndex
        index.apply(old: snapshot, new: next, change: changeSet)
        // Hot-zone retention walks the maintained index; nothing sorts every report.
        // Evicted reports go to the writer by value: one evicted in the same update
        // that added it was never committed and is inserted straight into the cold zone.
        var evicted: [Report] = []
        let pins = explicitPins ?? retentionPins
        if let pins, now != nil || !changeSet.addedReports.isEmpty || pins != trimmedPins {
            let clock = now ?? .now
            let plan = InboxRetention.hotPlan(index.reports(in: next), now: clock, pinned: pins,
                                              queued: Set(next.queue.map(\.reportID)), sessionLimits: sessionLimits)
            if !plan.evicted.isEmpty { evicted = next.reports.filter { plan.evicted.contains($0.id) } }
            if InboxRetention.apply(plan, to: &next, now: clock, pinned: pins) {
                changeSet = InboxChangeSet.diff(snapshot, next)
                index = hotIndex
                index.apply(old: snapshot, new: next, change: changeSet)
            }
        }
        guard !changeSet.isEmpty || !evicted.isEmpty else {
            if let pins { trimmedPins = pins }
            return changeSet
        }
        guard persistDelay > 0 else {
            writer.submit(next, evicting: evicted)
            // A failed commit throws before the snapshot swap, so memory and disk
            // keep the previous generation (LiteStorage failure semantics).
            try writer.commitNow()
            publish(next, index: index, pins: pins)
            return changeSet
        }
        // Coalesce bursts (attach, cleanup, playback state) into one write of the multi-MB store.
        publish(next, index: index, pins: pins)
        writer.submit(next, evicting: evicted)
        guard pendingPersist == nil else { return changeSet }
        // The window commits on the writer queue without waiting (#136 review):
        // the main thread never blocks on a scheduled write.
        let work = DispatchWorkItem { [weak self] in MainActor.assumeIsolated { self?.commitWindow() } }
        pendingPersist = work
        DispatchQueue.main.asyncAfter(deadline: .now() + persistDelay, execute: work)
        return changeSet
    }
    private func publish(_ next: InboxSnapshot, index: HotIndex, pins: Set<AgentIdentity>?) {
        snapshot = next
        hotIndex = index
        if let pins { trimmedPins = pins }
        revision &+= 1
    }
    /// Seconds to coalesce writes; 0 writes synchronously (tests, CLI checks).
    public var persistDelay: TimeInterval = 0
    private var pendingPersist: DispatchWorkItem?
    public private(set) var persistFailure: String?
    /// Orders commit outcomes: only the latest requested commit may set
    /// `persistFailure`, so a late background result never overwrites a newer flush.
    private var commitTicket = 0
    /// Writer metrics for the health self-check (#141) and the write budget (#137).
    /// Lock-protected in `InboxPersistence` / `InboxDatabase`; a commit still in
    /// flight on the writer is not counted yet. On SQLite, bytes are WAL frames.
    public var commitCount: Int { database?.commitCount ?? persistence.manifestWrites }
    public var writtenBytes: Int { database?.writtenBytes ?? persistence.bytesWritten }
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
    /// Writes any pending change now and suspends until the writer committed it,
    /// without blocking the main thread (hook acknowledgement). Returns the commit
    /// failure, or nil once the change is on disk. Synchronous persist mode has
    /// already committed inside `update`, so it only re-offers the snapshot.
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
                let platformEnabled = (state.sourcePreferences ?? SourcePreferences()).isEnabled(platform: report.agent.source)
                if !isHistorical && platformEnabled && report.automaticEligible != false && state.automatic && profile.automatic && !state.isQuiet(at: .now) && state.queue.count < 10 {
                    state.queue.append(SpeechJob(report: report, profile: effective, textService: state.textService, automatic: true, defaultReading: state.milestoneReading)); value.playback = .queued
                }
                state.reports.append(value)
            }
        }
        return additions.count
    }
    /// Short-lived session cleanup (#139). Deletes a session profile only when it was never
    /// customized, has no active or warm connection, and has no report within 30 days in the
    /// hot or cold zone; with `sessionLimits`, already once no report is left and it joined
    /// at least `warmWindow` ago (the lineup is for live progress). Cold-zone timestamps are queried on the writer queue.
    public func cleanUpSessions(now: Date = .now, pinned: Set<AgentIdentity> = [], activeConnections: Set<AgentIdentity> = []) throws {
        let effectivePinned = pinned.union(retentionPins ?? [])
        let hotLatest = Dictionary(grouping: snapshot.reports, by: \.agent).mapValues { $0.map(\.receivedAt).max()! }
        var coldCandidates = Set<AgentIdentity>()
        for profile in snapshot.agents {
            guard Self.isShortLivedSession(profile.id) else { continue }
            if pinned.contains(profile.id) || InboxRetention.isProtected(profile.id, pinned: effectivePinned)
                || profile.hasSavedChoices(defaultVoice: defaultVoice, reports: snapshot.reports) {
                continue
            }
            if let hot = hotLatest[profile.id], now.timeIntervalSince(hot) < 7 * 24 * 60 * 60 { continue }
            coldCandidates.insert(profile.id)
        }
        guard database != nil, !coldCandidates.isEmpty else {
            do {
                let removedCount = try applySessionCleanup(now: now, directPins: pinned, effectivePinned: effectivePinned,
                                                           activeConnections: activeConnections, coldLatest: [:])
                if removedCount > 0 { try recordRemovedProfiles(removedCount, now: now, pinned: effectivePinned) }
            } catch {
                recordCleanupFailure(error)
                throw error
            }
            return
        }
        let candidates = coldCandidates
        var followUpError: Error?
        try onColdZone({ (database: InboxDatabase) -> [AgentIdentity: Date] in
            try database.latestReceivedAt(for: candidates)
        }) { [weak self] result in
            guard let self else { return }
            do {
                let coldLatest = try result.get()
                if self.pendingPersist == nil { self.persistFailure = nil }
                let removedCount = try self.applySessionCleanup(now: now, directPins: pinned, effectivePinned: effectivePinned,
                                                                activeConnections: activeConnections, coldLatest: coldLatest)
                if removedCount > 0 { try self.recordRemovedProfiles(removedCount, now: now, pinned: effectivePinned) }
            } catch {
                self.recordCleanupFailure(error)
                followUpError = error
            }
        }
        if let followUpError { throw followUpError }
    }
    private func recordCleanupFailure(_ error: Error) {
        persistFailure = "\(error)"
        Logger(subsystem: "Sonori", category: "Inbox").error("Session cleanup failed: \(String(describing: error), privacy: .private)")
    }
    private static func isShortLivedSession(_ id: AgentIdentity) -> Bool {
        !id.isPlatformSpeaker && !id.isProjectSpeaker && Platform.named(id.source)?.isShortLived == true
    }
    private func applySessionCleanup(now: Date, directPins: Set<AgentIdentity>, effectivePinned: Set<AgentIdentity>,
                                     activeConnections: Set<AgentIdentity>, coldLatest: [AgentIdentity: Date]) throws -> Int {
        let hotLatest = Dictionary(grouping: snapshot.reports, by: \.agent).mapValues { $0.map(\.receivedAt).max()! }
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
            if directPins.contains(profile.id) || profile.hasSavedChoices(defaultVoice: defaultVoice, reports: snapshot.reports) {
                if profile.retainsSession != true { retainSticky.insert(profile.id) }
                continue
            }
            if InboxRetention.isProtected(profile.id, pinned: effectivePinned) { continue }
            let latestReport = [hotLatest[profile.id], coldLatest[profile.id]].compactMap { $0 }.max()
            let activity = latestReport ?? profile.joinedAt ?? now
            if latestReport == nil && profile.joinedAt == nil { initialize.insert(profile.id) }
            if liveConnections.contains(profile.id) { continue }
            let age = now.timeIntervalSince(activity)
            if age >= InboxRetention.coldAge || (sessionLimits != nil && latestReport == nil && age >= SourceActivityPolicy.warmWindow) {
                removed.insert(profile.id)
            }
            else if age >= 7 * 24 * 60 * 60 { ended.insert(profile.id) }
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
            || snapshot.agents.contains(where: { ($0.sessionEnded == true) != ended.contains($0.id) }) else { return 0 }
        try update { state in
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
            if !removed.isEmpty {
                _ = InboxRetention.apply(InboxRetention.HotPlan(), to: &state, now: now, pinned: effectivePinned)
            }
        }
        return removed.count
    }
    private func recordRemovedProfiles(_ count: Int, now: Date, pinned: Set<AgentIdentity>) throws {
        guard count > 0 else { return }
        if database != nil {
            try onColdZone({ (database: InboxDatabase) -> InboxColdTrim? in
                try database.recordProfileTrim(removedProfiles: count, now: now, pinned: pinned)
            }) { [weak self] result in
                guard let self else { return }
                do {
                    if let trim = try result.get() {
                        self.coldTrim = trim
                        self.revision &+= 1
                    }
                } catch {
                    self.recordCleanupFailure(error)
                }
            }
        } else {
            let previous = coldTrim
            let inheritedReports = previous?.at == now ? previous?.removed ?? 0 : 0
            let inheritedProfiles = previous?.at == now ? previous?.removedProfiles ?? 0 : 0
            let earliest = snapshot.reports
                .filter { !InboxRetention.isProtected($0.agent, pinned: pinned) }
                .map(\.receivedAt)
                .min()
            coldTrim = InboxColdTrim(removed: inheritedReports, removedProfiles: inheritedProfiles + count, earliest: earliest, at: now)
            revision &+= 1
        }
    }
    public func historicalName(for identity: AgentIdentity) -> String {
        snapshot.reports.last(where: { $0.agent == identity && $0.speakerName != nil })?.speakerName
            ?? "#" + identity.stableAgentID.suffix(6)
    }
    public func enqueue(_ id: String) throws {
        guard let report = snapshot.reports.first(where: { $0.id == id }) else { throw InboxFailure.missingReport }
        try enqueue(report)
    }
    /// Replays `report`. A cold report (#138, shown by a history page beyond the
    /// hot zone) comes back into memory and stays there while its job is pending.
    public func enqueue(_ report: Report) throws {
        let id = report.id
        let hot = snapshot.reports.contains { $0.id == id }
        guard hot || database != nil else { throw InboxFailure.missingReport }
        // Cleaned-up sessions remain replayable without returning to the lineup.
        let profile = snapshot.agents.first(where: { $0.id == report.agent })
            ?? newProfile(id: report.agent, name: report.speakerName ?? historicalName(for: report.agent), availableVoices: [])
        if snapshot.queue.contains(where: { $0.reportID == id }) { return }
        guard snapshot.queue.count < 10 else { throw InboxFailure.queueFull }
        try update { state in
            if !hot { state.reports.append(report) }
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
    /// Marks one report read or unread. A report outside the hot zone (#138) is
    /// changed in place in the database; an ID stored nowhere throws
    /// `missingReport`, as on JSON. In the cooperative persist mode the cold-zone
    /// change runs on the writer queue and its outcome (nil, `missingReport` or a
    /// database error) goes to `completion` instead of being thrown; in every
    /// other case the function throws or returns and `completion` is not called.
    public func markRead(_ id: String, _ value: Bool,
                         completion: (@MainActor @Sendable (Error?) -> Void)? = nil) throws {
        guard snapshot.reports.contains(where: { $0.id == id }) else {
            guard database != nil else { throw InboxFailure.missingReport }
            let deferred = persistDelay > 0
            try onColdZone({ (database: InboxDatabase) -> Int in
                let result = try database.updateColdReports(id) { $0.isRead = value }
                // Nothing matched: the ID is not stored at all (a cold report that
                // already has this state still matches).
                guard result.matched > 0 else { throw InboxFailure.missingReport }
                return result.changed
            }) { [weak self] (result: Result<Int, Error>) in
                if case .success(let changed) = result, changed > 0 { self?.revision &+= 1 }
                if deferred, let completion {
                    if case .failure(let error) = result { completion(error) } else { completion(nil) }
                }
            }
            return
        }
        try update { state in
            guard let i = state.reports.firstIndex(where: { $0.id == id }) else { throw InboxFailure.missingReport }
            state.reports[i].isRead = value
        }
    }
    /// Marks every stored report, independent of history pagination and filters,
    /// including cold reports beyond the hot zone (#138).
    public func markAllRead(completion: (@MainActor @Sendable (Error?) -> Void)? = nil) throws {
        if snapshot.reports.contains(where: { !$0.isRead }) {
            try update { state in
                for i in state.reports.indices { state.reports[i].isRead = true }
            }
        }
        guard database != nil else { return }
        let deferred = persistDelay > 0
        try onColdZone({ (database: InboxDatabase) -> Int in try database.updateColdReports(nil, unreadOnly: true) { $0.isRead = true }.changed }) { [weak self] (result: Result<Int, Error>) in
            if case .success(let changed) = result, changed > 0 { self?.revision &+= 1 }
            if deferred {
                if case .failure(let error) = result { completion?(error) } else { completion?(nil) }
            }
        }
    }
    /// Await the cold-zone outcome instead of treating submission as success.
    public func markAllHistoryRead() async throws {
        guard database != nil, persistDelay > 0 else { try markAllRead(); return }
        try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Void, Error>) in
            do {
                try markAllRead { error in
                    if let error { continuation.resume(throwing: error) } else { continuation.resume() }
                }
            } catch { continuation.resume(throwing: error) }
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
