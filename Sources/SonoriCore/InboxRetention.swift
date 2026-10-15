import Foundation

extension InboxStore {
    /// Pinned speakers exempt their sessions too. Queue entries retain their own text;
    /// expiring a report cancels its pending job so no dangling report reference survives.
    static func pruneHistory(_ state: inout InboxSnapshot, now: Date, pinned: Set<AgentIdentity>) {
        let cutoff = now.addingTimeInterval(-30 * 86_400)
        func protected(_ report: Report) -> Bool { pinned.contains(report.agent) || pinned.contains(report.agent.speaker) }
        let eligible = state.reports.filter {
            !protected($0) && ($0.sourceTimeUnknown == true || $0.occurredAt.timeIntervalSince1970 > 0)
                && $0.receivedAt.timeIntervalSince1970 > 0 && $0.receivedAt >= cutoff
        }.sorted {
            $0.receivedAt == $1.receivedAt ? $0.id < $1.id : $0.receivedAt > $1.receivedAt
        }
        let retained = Set(eligible.prefix(2000).map(\.id))
        state.reports.removeAll { !protected($0) && !retained.contains($0.id) }
        let reportIDs = Set(state.reports.map(\.id))
        state.queue.removeAll { !reportIDs.contains($0.reportID) }
        let referenced = Set(state.agents.map(\.id)).union(state.reports.map(\.agent)).union(pinned)
        state.connections.removeAll {
            !referenced.contains($0.identityValue) && ($0.createdAt == nil || $0.createdAt! < cutoff)
        }
        state.sourceReportAliases = state.sourceReportAliases?.filter { reportIDs.contains($0.value) }
    }
    public func cleanUpHistory(now: Date = .now, pinned: Set<AgentIdentity> = []) throws {
        try update { Self.pruneHistory(&$0, now: now, pinned: pinned) }
    }
}
