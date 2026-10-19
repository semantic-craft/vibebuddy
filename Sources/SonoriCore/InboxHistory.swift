import Foundation

/// Paged history across the hot zone (memory) and the cold zone (SQLite), the
/// menu bar's recent reports and the cold-zone trim (#138).
public struct InboxHistoryCounts: Equatable, Sendable {
    public var hot: Int
    public var cold: Int
    public var unread: Int
    public var total: Int { hot + cold }
    public init(hot: Int, cold: Int, unread: Int) { self.hot = hot; self.cold = cold; self.unread = unread }
}

extension InboxStore {
    /// Counts stored and pending history, including cold rows, without forcing a commit. Always asynchronous,
    /// even in synchronous persistence mode; errors never masquerade as zero.
    public func historyCounts() async throws -> InboxHistoryCounts {
        guard let database else {
            return InboxHistoryCounts(hot: snapshot.reports.count, cold: 0, unread: snapshot.reports.filter { !$0.isRead }.count)
        }
        return try await withCheckedThrowingContinuation { continuation in
            database.historyCounts { continuation.resume(with: $0) }
        }
    }

    /// Runs `body` on the SQLite writer after committing the staged generation, so
    /// the database agrees with memory about which rows are hot. Synchronous
    /// persist mode waits and rethrows; the cooperative mode returns at once and
    /// reports back on the main actor (the main thread never waits, #136).
    func onColdZone<T: Sendable>(_ body: @escaping @Sendable (InboxDatabase) throws -> T,
                                 then: @escaping @MainActor @Sendable (Result<T, Error>) -> Void) throws {
        guard let database else { return }
        if persistDelay == 0 {
            let result = Result { try database.performNow(draining: true, body) }
            then(result)
            _ = try result.get()
            return
        }
        database.perform(draining: true, body) { result in
            DispatchQueue.main.async { MainActor.assumeIsolated { then(result) } }
        }
    }

    /// Trims the cold zone (30 days, 200,000 rows or 512 MB; with session limits every
    /// unprotected row) and records the
    /// trim for the status panel. A no-op on JSON, which has no cold zone. In the
    /// cooperative mode a failure is left to the next minute's cleanup.
    func pruneColdZone(now: Date, pinned: Set<AgentIdentity>, sessionLimits: InboxRetention.SessionLimits?) throws {
        try onColdZone({ (database: InboxDatabase) -> InboxColdTrim? in try database.pruneCold(now: now, pinned: pinned, sessionLimits: sessionLimits) }) { [weak self] (result: Result<InboxColdTrim?, Error>) in
            guard let self, case .success(let trim?) = result else { return }
            coldTrim = trim
            revision &+= 1
        }
    }

    /// The menu bar's newest reports, read from the hot index.
    public func recentReports(_ count: Int) -> [Report] {
        hotIndex.reports(in: snapshot, prefix: count)
    }

    /// One history page after `cursor` (nil: the newest page), newest `receivedAt`
    /// first with ties by ID, filtered by `matching`. Hot reports come from memory
    /// (their latest state); older ones from the cold zone. The database is read
    /// on the writer queue without committing first, so the main thread never
    /// waits for a commit.
    public func historyPage(after cursor: InboxHistoryCursor?, limit: Int = 50,
                            matching: (Report) -> Bool = { _ in true }) async -> InboxHistoryPage {
        func isAfterCursor(_ report: Report) -> Bool { cursor.map { $0.precedes(InboxHistoryCursor(report)) } ?? true }
        let hotIDs = hotIndex.positions
        var hot: [Report] = []
        for report in hotIndex.reports(in: snapshot) where isAfterCursor(report) && matching(report) {
            hot.append(report)
            if hot.count > limit { break }
        }
        // Once memory alone fills the page, stored rows past its last entry cannot
        // make it onto the page, so the scan stops there.
        let boundary = hot.count > limit ? InboxHistoryCursor(hot[limit]) : nil
        var cold: [Report] = []
        var failure: String?
        var missingBodies: Set<String> = []
        // Rows up to `position` have been read; after a failed read only entries
        // up to there are known to be in order.
        var position = cursor
        var readStored = false
        if let database {
            let chunk = limit + 1
            scan: while true {
                let rows: InboxDatabase.HistoryRows
                do {
                    rows = try await storedRows(database, after: position, limit: chunk)
                } catch {
                    // A read failure is not the end of history (#138 review): the
                    // page says so and can be retried.
                    failure = "\(error)"
                    break
                }
                readStored = true
                for id in rows.missingBodies where hotIDs[id] == nil { missingBodies.insert(id) }
                for report in rows.reports {
                    if let boundary, !InboxHistoryCursor(report).precedes(boundary) { break scan }
                    guard hotIDs[report.id] == nil, matching(report) else { continue }
                    cold.append(report)
                    if cold.count > limit { break scan }
                }
                // Skipped rows count as read, so the scan continues past them.
                guard rows.scanned == chunk, let last = rows.last else { break }
                position = last
            }
        }
        var merged: [Report] = []
        var i = 0, j = 0
        while merged.count <= limit, i < hot.count || j < cold.count {
            if j >= cold.count || (i < hot.count && InboxHistoryCursor(hot[i]).precedes(InboxHistoryCursor(cold[j]))) {
                merged.append(hot[i]); i += 1
            } else {
                merged.append(cold[j]); j += 1
            }
        }
        if let failure {
            // After at least one successful stored read, keep entries up to
            // `position`. If the very first read failed, `position` is still the
            // starting cursor and would keep nothing, so return the hot reports
            // after the cursor instead of dropping what memory already holds.
            let known = readStored
                ? Array(merged.prefix { report in position.map { !$0.precedes(InboxHistoryCursor(report)) } ?? false })
                : hot
            return InboxHistoryPage(reports: Array(known.prefix(limit)), next: nil, failure: failure, missingBodies: missingBodies.count)
        }
        let page = Array(merged.prefix(limit))
        return InboxHistoryPage(reports: page, next: merged.count > limit ? page.last.map(InboxHistoryCursor.init) : nil,
                                missingBodies: missingBodies.count)
    }

    private func storedRows(_ database: SQLiteInboxWriter, after cursor: InboxHistoryCursor?, limit: Int) async throws -> InboxDatabase.HistoryRows {
        if persistDelay == 0 {
            return try database.performNow(draining: false) { try $0.historyRows(after: cursor, limit: limit) }
        }
        return try await withCheckedThrowingContinuation { continuation in
            database.perform(draining: false, { try $0.historyRows(after: cursor, limit: limit) }) { continuation.resume(with: $0) }
        }
    }
}
