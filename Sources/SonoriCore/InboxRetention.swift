import Foundation

/// Hot/cold retention rules (#138), as pure functions over values so the rules
/// are tested without a store, a clock or a database.
///
/// - Sessions (with `SessionLimits`, which the App sets): Sonori is for hearing
///   progress live, not for archiving it. Only the most recently active
///   unprotected sessions keep reports, each its newest few; the rest leave both
///   zones, except while a pending job still references one, so trimming never
///   cuts off speech. These few always fit the hot zone, so the cold zone then
///   keeps only pinned speakers' reports.
/// - Hot zone (memory, `InboxStore.snapshot`): the newest `hotLimit` unprotected
///   reports. Pinned speakers (session or platform pin) are exempt, and so is a
///   report while a pending job still references it (replay of an older report).
///   Reports beyond the limit are *evicted*: they leave memory but stay in SQLite.
/// - Expired reports (invalid dates, or received more than `coldAge` ago) leave
///   both zones; expiry also cancels a pending job (unchanged since LITE-1).
/// - Cold zone (SQLite): every report received within `coldAge`, capped at
///   `coldRowLimit` rows or `coldByteLimit` bytes, whichever is reached first;
///   the oldest unprotected rows go first.
public enum InboxRetention {
    public struct SessionLimits: Equatable, Sendable {
        public var sessions: Int
        public var reportsPerSession: Int
        public init(sessions: Int, reportsPerSession: Int) { self.sessions = sessions; self.reportsPerSession = reportsPerSession }
        /// The App's rule: 15 sessions, the newest 2 reports each.
        public static let live = SessionLimits(sessions: 15, reportsPerSession: 2)
    }
    public static let hotLimit = 2000
    public static let coldAge: TimeInterval = 30 * 86_400
    public static let coldRowLimit = 200_000
    public static let coldByteLimit = 512 * 1024 * 1024

    public static func isProtected(_ agent: AgentIdentity, pinned: Set<AgentIdentity>) -> Bool {
        pinned.contains(agent) || pinned.contains(agent.platformSpeakerID)
    }

    /// Unprotected reports with an unusable date or older than `cutoff` belong nowhere.
    static func isExpired(_ report: Report, cutoff: Date) -> Bool {
        !(report.sourceTimeUnknown == true || report.occurredAt.timeIntervalSince1970 > 0)
            || report.receivedAt.timeIntervalSince1970 <= 0 || report.receivedAt < cutoff
    }

    public struct HotPlan: Equatable, Sendable {
        /// Leave memory and the database.
        public var expired: Set<String> = []
        /// Leave memory only; the database keeps them as cold rows.
        public var evicted: Set<String> = []
        public var isEmpty: Bool { expired.isEmpty && evicted.isEmpty }
    }

    /// `ordered` is the hot zone in history order (newest `receivedAt` first, ties
    /// by ID ascending). `queued` holds the report IDs pending jobs reference.
    public static func hotPlan(_ ordered: [Report], now: Date, pinned: Set<AgentIdentity>, queued: Set<String>,
                               limit: Int = hotLimit, sessionLimits: SessionLimits? = nil) -> HotPlan {
        let cutoff = now.addingTimeInterval(-coldAge)
        var plan = HotPlan()
        var kept = 0
        var perSession: [AgentIdentity: Int] = [:]
        for report in ordered where !isProtected(report.agent, pinned: pinned) {
            if isExpired(report, cutoff: cutoff) { plan.expired.insert(report.id); continue }
            if let sessionLimits {
                let count = perSession[report.agent]
                guard count.map({ $0 < sessionLimits.reportsPerSession }) ?? (perSession.count < sessionLimits.sessions) else {
                    if !queued.contains(report.id) { plan.expired.insert(report.id) }
                    continue
                }
                perSession[report.agent, default: 0] += 1
            }
            if kept < limit { kept += 1; continue }
            if queued.contains(report.id) { continue }
            plan.evicted.insert(report.id)
        }
        return plan
    }

    /// Applies `plan` and the dependent cleanup: jobs whose report is gone,
    /// unreferenced old connections and aliases to reports no longer in memory.
    /// Returns whether anything changed.
    @discardableResult
    static func apply(_ plan: HotPlan, to state: inout InboxSnapshot, now: Date, pinned: Set<AgentIdentity>) -> Bool {
        let cutoff = now.addingTimeInterval(-coldAge)
        var changed = false
        if !plan.isEmpty {
            let gone = plan.expired.union(plan.evicted)
            state.reports.removeAll { gone.contains($0.id) }
            changed = true
        }
        let reportIDs = Set(state.reports.map(\.id))
        let queueCount = state.queue.count
        state.queue.removeAll { !reportIDs.contains($0.reportID) }
        let referenced = Set(state.agents.map(\.id)).union(state.reports.map(\.agent)).union(pinned)
        let connectionCount = state.connections.count
        state.connections.removeAll {
            !referenced.contains($0.identityValue) && !isProtected($0.identityValue, pinned: pinned) && ($0.createdAt == nil || $0.createdAt! < cutoff)
        }
        let aliases = state.sourceReportAliases?.filter { reportIDs.contains($0.value) }
        let aliasesChanged = aliases?.count != state.sourceReportAliases?.count
        state.sourceReportAliases = aliases
        return changed || queueCount != state.queue.count || connectionCount != state.connections.count || aliasesChanged
    }

    /// One stored report as the cold-zone rule sees it.
    public struct ColdRow: Equatable, Sendable {
        public var id: String
        public var agent: AgentIdentity
        public var receivedAt: Date
        /// Stored bytes of the row: metadata plus body.
        public var bytes: Int
        public init(id: String, agent: AgentIdentity, receivedAt: Date, bytes: Int) {
            self.id = id; self.agent = agent; self.receivedAt = receivedAt; self.bytes = bytes
        }
    }

    /// IDs to delete from the cold zone. `oldestFirst` lists the deletable rows
    /// (cold rows; hot rows are owned by memory) oldest first: `receivedAt`
    /// ascending, ties by ID descending, the exact reverse of history order.
    /// `totalRows` and `totalBytes` describe the whole database, hot rows included.
    /// With `sessionLimits` every unprotected row goes: what a session keeps is in memory.
    public static func coldRemovals(_ oldestFirst: [ColdRow], totalRows: Int, totalBytes: Int, now: Date,
                                    pinned: Set<AgentIdentity>, sessionLimits: SessionLimits? = nil,
                                    rowLimit: Int = coldRowLimit, byteLimit: Int = coldByteLimit) -> [String] {
        let cutoff = now.addingTimeInterval(-coldAge)
        var rows = totalRows, bytes = totalBytes
        var removed: [String] = []
        for row in oldestFirst where !isProtected(row.agent, pinned: pinned) {
            let expired = row.receivedAt.timeIntervalSince1970 <= 0 || row.receivedAt < cutoff
                || sessionLimits != nil
            guard expired || rows > rowLimit || bytes > byteLimit else { continue }
            removed.append(row.id)
            rows -= 1
            bytes -= row.bytes
        }
        return removed
    }
}

/// The most recent cold-zone trim, persisted in the database `meta` table and
/// shown in the status panel ("已裁剪 N 条，最早保留到 某日").
public struct InboxColdTrim: Codable, Equatable, Sendable {
    public var removed: Int
    public var removedProfiles: Int = 0
    /// `receivedAt` of the oldest unprotected report still stored; nil when none is left.
    public var earliest: Date?
    public var at: Date
    public init(removed: Int, removedProfiles: Int = 0, earliest: Date?, at: Date) {
        self.removed = removed; self.removedProfiles = removedProfiles; self.earliest = earliest; self.at = at
    }
    enum CodingKeys: String, CodingKey { case removed, removedProfiles, earliest, at }
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        removed = try c.decode(Int.self, forKey: .removed)
        removedProfiles = try c.decodeIfPresent(Int.self, forKey: .removedProfiles) ?? 0
        earliest = try c.decodeIfPresent(Date.self, forKey: .earliest)
        at = try c.decode(Date.self, forKey: .at)
    }
}

/// Position in history order: newest `receivedAt` first, ties by ID ascending.
public struct InboxHistoryCursor: Hashable, Sendable {
    public var receivedAt: Date
    public var id: String
    public init(receivedAt: Date, id: String) { self.receivedAt = receivedAt; self.id = id }
    public init(_ report: Report) { self.init(receivedAt: report.receivedAt, id: report.id) }
    /// True when `self` is listed before `other`.
    public func precedes(_ other: InboxHistoryCursor) -> Bool {
        receivedAt != other.receivedAt ? receivedAt > other.receivedAt : id < other.id
    }
}

/// One history page; `next` is the cursor of its last report when older reports exist.
/// A failed database read is not "no more history": `failure` is set, `next` is
/// nil and `reports` holds only what is known to be in order; the page can be
/// reloaded. If at least one stored read succeeded, `reports` keeps the entries
/// up to the last row read; if none did, it holds the hot (in-memory) reports
/// after the cursor, at most `limit`, so a failed read never empties a page
/// that memory can fill. Stored reports that would interleave with them are
/// missing until the reload succeeds. Stored rows skipped because their body is missing are counted in
/// `missingBodies` and do not stop the rows after them.
public struct InboxHistoryPage: Equatable, Sendable {
    public var reports: [Report]
    public var next: InboxHistoryCursor?
    public var failure: String?
    public var missingBodies: Int
    public init(reports: [Report] = [], next: InboxHistoryCursor? = nil, failure: String? = nil, missingBodies: Int = 0) {
        self.reports = reports; self.next = next; self.failure = failure; self.missingBodies = missingBodies
    }
}

/// History-ordered index of the hot zone, maintained from each update's change
/// set instead of sorting every report on every update.
struct HotIndex {
    private(set) var order: [InboxHistoryCursor] = []
    /// Report ID to its index in `snapshot.reports`.
    private(set) var positions: [String: Int] = [:]

    init() {}
    init(_ reports: [Report]) {
        positions = Self.positions(reports)
        order = reports.map(InboxHistoryCursor.init).sorted { $0.precedes($1) }
    }

    static func positions(_ reports: [Report]) -> [String: Int] {
        Dictionary(reports.enumerated().map { ($1.id, $0) }, uniquingKeysWith: { first, _ in first })
    }

    mutating func apply(old: InboxSnapshot, new: InboxSnapshot, change: InboxChangeSet) {
        guard !change.addedReports.isEmpty || !change.removedReports.isEmpty || !change.changedReports.isEmpty else { return }
        let newPositions = Self.positions(new.reports)
        var moved = change.removedReports
        var inserts: [InboxHistoryCursor] = []
        for id in change.changedReports {
            guard let i = newPositions[id], let o = positions[id], o < old.reports.count,
                  old.reports[o].receivedAt != new.reports[i].receivedAt else { continue }
            moved.insert(id)
            inserts.append(InboxHistoryCursor(new.reports[i]))
        }
        for id in change.addedReports {
            if let i = newPositions[id] { inserts.append(InboxHistoryCursor(new.reports[i])) }
        }
        if !moved.isEmpty { order.removeAll { moved.contains($0.id) } }
        for key in inserts {
            var low = 0, high = order.count
            while low < high {
                let mid = (low + high) / 2
                if order[mid].precedes(key) { low = mid + 1 } else { high = mid }
            }
            order.insert(key, at: low)
        }
        positions = newPositions
    }

    func reports(in snapshot: InboxSnapshot, prefix count: Int? = nil) -> [Report] {
        let keys = count.map { order.prefix($0) } ?? order[...]
        return keys.compactMap { key in positions[key.id].flatMap { $0 < snapshot.reports.count ? snapshot.reports[$0] : nil } }
    }
}

extension InboxStore {
    /// Hot-zone retention with an explicit clock and pins (the minute cleanup and
    /// tests), followed by the cold-zone trim on SQLite.
    public func cleanUpHistory(now: Date = .now, pinned: Set<AgentIdentity> = []) throws {
        try update(trimmingAt: now, pinned: pinned) { _ in }
        try pruneColdZone(now: now, pinned: pinned, sessionLimits: sessionLimits)
    }
}
