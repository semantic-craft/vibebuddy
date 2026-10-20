import Foundation

/// What stays in memory: Sonori is for hearing progress live, not for archiving it.
/// Only the most recently active sessions keep reports, each its newest few; a report a
/// pending job still references is never trimmed, so trimming never cuts off speech; only
/// expiry (`maxAge`) removes a report regardless, cancelling its job. Pinned speakers (session,
/// project or platform pin) are exempt. Pure functions over values.
public enum LiveRetention {
    public struct Limits: Equatable, Sendable {
        public var sessions: Int
        public var reportsPerSession: Int
        public init(sessions: Int, reportsPerSession: Int) { self.sessions = sessions; self.reportsPerSession = reportsPerSession }
        /// The product rule: 15 sessions, the newest 2 reports each.
        public static let live = Limits(sessions: 15, reportsPerSession: 2)
        /// Tests that count every receipt; expiry still applies.
        public static let unlimited = Limits(sessions: .max, reportsPerSession: .max)
    }
    public static let sessions = Limits.live.sessions
    public static let reportsPerSession = Limits.live.reportsPerSession
    /// Reports older than this leave memory even in a long-running process.
    public static let maxAge: TimeInterval = 30 * 86_400

    public static func isProtected(_ agent: AgentIdentity, pinned: Set<AgentIdentity>) -> Bool {
        pinned.contains(agent) || pinned.contains(agent.platformSpeakerID)
    }

    /// History order: newest `receivedAt` first, ties by ID ascending.
    public static func ordered(_ reports: [Report]) -> [Report] {
        reports.sorted { $0.receivedAt != $1.receivedAt ? $0.receivedAt > $1.receivedAt : $0.id < $1.id }
    }

    /// IDs that leave memory.
    public static func dropped(_ reports: [Report], now: Date, pinned: Set<AgentIdentity>, queued: Set<String>, limits: Limits = .live) -> Set<String> {
        let cutoff = now.addingTimeInterval(-maxAge)
        var dropped = Set<String>()
        var perSession: [AgentIdentity: Int] = [:]
        for report in ordered(reports) where !isProtected(report.agent, pinned: pinned) {
            let expired = !(report.sourceTimeUnknown == true || report.occurredAt.timeIntervalSince1970 > 0)
                || report.receivedAt.timeIntervalSince1970 <= 0 || report.receivedAt < cutoff
            if expired { dropped.insert(report.id); continue }
            if queued.contains(report.id) { continue }
            let count = perSession[report.agent]
            guard count.map({ $0 < limits.reportsPerSession }) ?? (perSession.count < limits.sessions) else { dropped.insert(report.id); continue }
            perSession[report.agent, default: 0] += 1
        }
        return dropped
    }

    /// Applies the rule and the dependent cleanup: jobs whose report is gone, connections no
    /// profile or report has referred to for `maxAge` (a bot cache connection serves several
    /// agents, so an unreferenced connection is not an orphan yet), aliases to reports no
    /// longer in memory. Returns whether anything changed.
    @discardableResult
    static func apply(to state: inout InboxSnapshot, now: Date, pinned: Set<AgentIdentity>, limits: Limits = .live) -> Bool {
        let gone = dropped(state.reports, now: now, pinned: pinned, queued: Set(state.queue.map(\.reportID)), limits: limits)
        var changed = false
        if !gone.isEmpty { state.reports.removeAll { gone.contains($0.id) }; changed = true }
        let reportIDs = Set(state.reports.map(\.id))
        let queueCount = state.queue.count
        state.queue.removeAll { !reportIDs.contains($0.reportID) }
        let cutoff = now.addingTimeInterval(-maxAge)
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
}
