import XCTest
import CSQLite
@testable import SonoriCore

/// Hot/cold retention and paged history (#138). Temporary folders and synthetic
/// fixtures only; never the real inbox, ~/.codex or ~/.cursor.
@MainActor final class TieredRetentionTests: XCTestCase {
    let now = Date(timeIntervalSince1970: 1_800_000_000)
    let day: TimeInterval = 86_400

    private func folder() throws -> URL {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriTiered-\(UUID())")
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        return url
    }
    private func open(_ root: URL) throws -> InboxStore {
        try InboxStore(url: root.appendingPathComponent("inbox-v1.json"), database: root.appendingPathComponent("inbox.sqlite"))
    }
    private func profile(_ name: String, source: String = "codex") -> AgentProfile {
        AgentProfile(id: .init(source: source, accountScope: "fixture", stableAgentID: name), name: name, voice: VoiceProfile(voiceID: "stub", language: "zh-CN"))
    }
    /// History order as the history page has always shown it: newest received first;
    /// equal times by ID.
    private func historyOrder(_ reports: [Report]) -> [String] {
        reports.sorted { $0.receivedAt != $1.receivedAt ? $0.receivedAt > $1.receivedAt : $0.id < $1.id }.map(\.id)
    }
    private func sql(_ root: URL, _ statements: String) {
        var db: OpaquePointer?
        XCTAssertEqual(sqlite3_open(root.appendingPathComponent("inbox.sqlite").path, &db), SQLITE_OK)
        defer { sqlite3_close(db) }
        XCTAssertEqual(sqlite3_exec(db, statements, nil, nil, nil), SQLITE_OK, String(cString: sqlite3_errmsg(db)))
    }
    private func allPages(_ store: InboxStore) async -> [String] {
        var ids: [String] = [], cursor: InboxHistoryCursor?
        repeat {
            let page = await store.historyPage(after: cursor)
            XCTAssertLessThanOrEqual(page.reports.count, 50)
            ids += page.reports.map(\.id)
            cursor = page.next
        } while cursor != nil
        return ids
    }

    /// Hot rule: the newest 2000 unprotected reports stay; beyond them reports are
    /// evicted (kept cold), while bad dates and age expire (deleted). Session and
    /// platform pins and zero-date pinned reports are untouched; a report a pending
    /// job references is not evicted, but expiry still removes it.
    func testHotPlanEvictsBeyondLimitExemptsPinsAndQueuedAndExpiresBadDates() {
        let ordinary = profile("ordinary"), pinned = profile("pinned"), platform = profile("platform-session", source: "cursor")
        var reports = (0..<2003).map { Report(nativeID: "\($0)", agent: ordinary.id, text: "r", occurredAt: now, receivedAt: now.addingTimeInterval(-Double($0))) }
        var unknownTime = Report(nativeID: "unknown-time", agent: ordinary.id, text: "r", occurredAt: Date(timeIntervalSince1970: 0), receivedAt: now.addingTimeInterval(-3000))
        unknownTime.sourceTimeUnknown = true
        reports += [unknownTime,
                    Report(nativeID: "old", agent: ordinary.id, text: "r", occurredAt: now.addingTimeInterval(-31 * day), receivedAt: now.addingTimeInterval(-31 * day)),
                    Report(nativeID: "zero", agent: ordinary.id, text: "r", occurredAt: Date(timeIntervalSince1970: 0), receivedAt: now),
                    Report(nativeID: "pinned-zero", agent: pinned.id, text: "r", occurredAt: Date(timeIntervalSince1970: 0), receivedAt: .distantPast),
                    Report(nativeID: "platform-old", agent: platform.id, text: "r", occurredAt: now.addingTimeInterval(-40 * day), receivedAt: now.addingTimeInterval(-40 * day))]
        let id = Dictionary(uniqueKeysWithValues: reports.map { ($0.nativeID, $0.id) })
        let ordered = historyOrder(reports).map { key in reports.first { $0.id == key }! }

        let plan = InboxRetention.hotPlan(ordered, now: now, pinned: [pinned.id, platform.id.platformSpeakerID],
                                          queued: [id["2002"]!, id["old"]!])

        XCTAssertEqual(plan.evicted, [id["2000"]!, id["2001"]!, id["unknown-time"]!])
        XCTAssertEqual(plan.expired, [id["old"]!, id["zero"]!])
    }

    /// Cold rule: rows received more than 30 days ago go (day 30 stays, day 31
    /// goes, zero dates go); at the row or byte cap, whichever is reached first,
    /// the oldest unprotected rows go until both fit. Pins are exempt throughout.
    func testColdRemovalsTrimPast30DaysThenOldestFirstAtRowOrByteCap() {
        let ordinary = profile("ordinary"), pinned = profile("pinned"), platform = profile("platform-session", source: "cursor")
        func row(_ name: String, _ receivedAt: Date, _ agent: AgentIdentity? = nil) -> InboxRetention.ColdRow {
            .init(id: name, agent: agent ?? ordinary.id, receivedAt: receivedAt, bytes: 100)
        }
        let oldestFirst = [row("zero", Date(timeIntervalSince1970: 0)),
                           row("pinned", now.addingTimeInterval(-40 * day), pinned.id),
                           row("platform", now.addingTimeInterval(-40 * day), platform.id),
                           row("day31", now.addingTimeInterval(-30 * day - 1)),
                           row("day30", now.addingTimeInterval(-30 * day)),
                           row("a", now.addingTimeInterval(-10 * day)),
                           row("b", now.addingTimeInterval(-5 * day)),
                           row("c", now.addingTimeInterval(-1 * day))]
        let pins: Set<AgentIdentity> = [pinned.id, platform.id.platformSpeakerID]
        func removals(rows: Int = 1_000, bytes: Int = 1_000_000) -> [String] {
            InboxRetention.coldRemovals(oldestFirst, totalRows: 8, totalBytes: 800, now: now, pinned: pins, rowLimit: rows, byteLimit: bytes)
        }
        XCTAssertEqual(removals(), ["zero", "day31"])
        XCTAssertEqual(removals(rows: 5), ["zero", "day31", "day30"])
        XCTAssertEqual(removals(bytes: 450), ["zero", "day31", "day30", "a"])
        XCTAssertEqual(removals(rows: 5, bytes: 450), ["zero", "day31", "day30", "a"])
        XCTAssertEqual(InboxRetention.coldRemovals(oldestFirst, totalRows: 8, totalBytes: 800, now: now, pinned: [], rowLimit: 1_000, byteLimit: 1_000_000),
                       ["zero", "pinned", "platform", "day31"], "without pins the same rows are ordinary")
    }

    /// Live session limits: only the 15 most recently active sessions keep reports,
    /// each its newest 2. Anything else leaves (deleted, not kept cold) unless a
    /// pending job still references it; pinned sessions neither count nor go.
    func testLiveLimitsKeepNewestTwoOfLatestSessionsExceptQueuedAndPinned() {
        let pinned = profile("pinned")
        let sessions = (0..<17).map { profile("s\($0)") }
        var reports = sessions.enumerated().map { n, session in
            Report(nativeID: "r\(n)", agent: session.id, text: "r", occurredAt: now, receivedAt: now.addingTimeInterval(-Double(n) * 60))
        }
        let earlier = (1...3).map { n in
            Report(nativeID: "s0-\(n)", agent: sessions[0].id, text: "r", occurredAt: now, receivedAt: now.addingTimeInterval(-Double(n) * 3600))
        }
        reports += earlier
        reports += (0..<3).map { n in
            Report(nativeID: "pinned-\(n)", agent: pinned.id, text: "r", occurredAt: now, receivedAt: now.addingTimeInterval(-Double(n) * 3600))
        }
        let ordered = historyOrder(reports).map { key in reports.first { $0.id == key }! }
        let plan = InboxRetention.hotPlan(ordered, now: now, pinned: [pinned.id], queued: [reports[16].id, earlier[2].id],
                                          sessionLimits: .live)
        XCTAssertEqual(plan.expired, [reports[15].id, earlier[1].id])
        XCTAssertEqual(plan.evicted, [])
    }

    /// Live limits reach SQLite and the lineup: on upgrade from the 30-day history,
    /// cold rows go; a session's older reports and a session pushed out by 15 newer
    /// ones are gone after a restart, and the pushed-out session leaves the lineup.
    func testLiveLimitsTrimDatabaseAndLineup() async throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let received = Date()
        let store = try open(root)
        var old = profile("old"); old.joinedAt = received.addingTimeInterval(-7200); old.voice = store.defaultVoice
        let newer = (0..<15).map { profile("new\($0)") }
        store.isPinned = { _ in false }
        try store.save(old)
        for session in newer { try store.save(session) }
        // Before live limits, 2100 reports: 100 are evicted to the cold zone.
        let oldReports = (0..<2100).map { n in
            let at = received.addingTimeInterval(-3600 - Double(n))
            return Report(nativeID: "\(n)", agent: old.id, text: "旧 \(n)", occurredAt: at, receivedAt: at)
        }
        try store.update { $0.reports += oldReports }
        let beforeLimits = await allPages(store)
        XCTAssertEqual(beforeLimits.count, 2100)

        store.sessionLimits = .live
        let newReports = newer.enumerated().flatMap { n, session in
            (0..<3).map { k in
                Report(nativeID: "n\(n)-\(k)", agent: session.id, text: "新 \(n)", occurredAt: received,
                       receivedAt: received.addingTimeInterval(-Double(n * 3 + k)))
            }
        }
        try store.update { $0.reports += newReports }
        try store.cleanUpHistory(now: received, pinned: [])
        let kept = newReports.filter { !$0.nativeID.hasSuffix("-2") }
        XCTAssertEqual(Set(store.snapshot.reports.map(\.id)), Set(kept.map(\.id)))
        XCTAssertEqual(store.coldTrim?.removed, 100)
        try store.cleanUpSessions(now: received, pinned: [])
        XCTAssertFalse(store.snapshot.agents.contains { $0.id == old.id })
        XCTAssertEqual(store.snapshot.agents.filter { newer.map(\.id).contains($0.id) }.count, 15)
        let reopened = try open(root)
        let afterRestart = await allPages(reopened)
        XCTAssertEqual(afterRestart, historyOrder(kept))
    }

    /// Reports evicted from the 2000-report hot zone stay in SQLite: history pages
    /// (50 each, ties split across page boundaries) list all of them in history
    /// order, also after a restart that loads only the hot zone. A later cold trim
    /// removes what is now past 30 days and records count and earliest date, which
    /// survive another restart.
    func testEvictedReportsStayPagedAcrossRestartAndColdTrimIsRecorded() async throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let received = Date()
        let agent = profile("ordinary")
        let store = try open(root)
        store.isPinned = { _ in false }
        try store.save(agent)
        // Three reports per minute, so 50-report pages split equal-time ties.
        let reports = (0..<2100).map { n in
            let at = received.addingTimeInterval(-Double(n / 3) * 60)
            return Report(nativeID: "\(n)", agent: agent.id, text: "回报 \(n)", occurredAt: at, receivedAt: at)
        }
        try store.update { $0.reports += reports }
        let expected = historyOrder(reports)
        XCTAssertEqual(Set(store.snapshot.reports.map(\.id)), Set(expected.prefix(2000)))
        let firstPass = await allPages(store)
        XCTAssertEqual(firstPass, expected)

        let reopened = try open(root)
        XCTAssertEqual(Set(reopened.snapshot.reports.map(\.id)), Set(expected.prefix(2000)), "only the hot zone is loaded")
        let afterRestart = await allPages(reopened)
        XCTAssertEqual(afterRestart, expected)
        XCTAssertNil(reopened.coldTrim)

        // 30 days after the 680-minute-old reports arrived: older cold rows go.
        let boundary = received.addingTimeInterval(-680 * 60)
        try reopened.cleanUpHistory(now: boundary.addingTimeInterval(InboxRetention.coldAge), pinned: [])
        let kept = reports.filter { $0.receivedAt >= boundary }
        XCTAssertEqual(reopened.coldTrim?.removed, reports.count - kept.count)
        XCTAssertEqual(reopened.coldTrim?.earliest, boundary)
        let trimmed = try open(root)
        XCTAssertEqual(trimmed.coldTrim, reopened.coldTrim)
        let afterTrim = await allPages(trimmed)
        XCTAssertEqual(afterTrim, historyOrder(kept))
    }

    /// A report beyond the hot zone can be marked read and replayed from a history
    /// page: replay brings it back into memory without a second stored copy, and
    /// the read mark persists.
    func testColdReportReadAndReplayPersistWithoutDuplicates() async throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let received = Date()
        let agent = profile("ordinary")
        let store = try open(root)
        store.isPinned = { _ in false }
        try store.update { $0.automatic = false }
        try store.save(agent)
        let reports = (0..<2001).map { n in
            Report(nativeID: "\(n)", agent: agent.id, text: "回报 \(n)", occurredAt: received.addingTimeInterval(-Double(n)), receivedAt: received.addingTimeInterval(-Double(n)))
        }
        try store.update { $0.reports += reports }
        let oldest = try XCTUnwrap(reports.last)
        XCTAssertFalse(store.snapshot.reports.contains { $0.id == oldest.id })

        try store.markRead(oldest.id, true)
        var cold = await store.historyPage(after: InboxHistoryCursor(reports[1998]))
        XCTAssertEqual(cold.reports.map(\.id), [reports[1999].id, oldest.id])
        XCTAssertEqual(cold.reports.last?.isRead, true)

        try store.enqueue(try XCTUnwrap(cold.reports.last))
        XCTAssertEqual(store.snapshot.queue.map(\.reportID), [oldest.id])
        XCTAssertTrue(store.snapshot.reports.contains { $0.id == oldest.id })

        let reopened = try open(root)
        XCTAssertEqual(reopened.snapshot.queue.map(\.reportID), [oldest.id])
        let ids = await allPages(reopened)
        XCTAssertEqual(ids, historyOrder(reports), "replay does not store a second copy")
        cold = await reopened.historyPage(after: InboxHistoryCursor(reports[1999]))
        XCTAssertEqual(cold.reports.first?.isRead, true)
    }

    /// The menu bar's "最近 6 条" keeps the content of the old full sort across
    /// out-of-order receipts, a state change, an immediately expired report,
    /// hot-zone eviction and a restart.
    func testRecentReportsMatchTheNewestSixAcrossUpdates() throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let received = Date()
        let agent = profile("ordinary")
        let store = try open(root)
        store.isPinned = { _ in false }
        try store.save(agent)
        func report(_ n: Int, seconds: Double, zero: Bool = false) -> Report {
            Report(nativeID: "\(n)", agent: agent.id, text: "回报 \(n)", occurredAt: zero ? Date(timeIntervalSince1970: 0) : received,
                   receivedAt: received.addingTimeInterval(-seconds))
        }
        func assertMatchesFullSort(_ store: InboxStore, _ message: String, line: UInt = #line) {
            let old = Array(store.snapshot.reports.sorted { $0.receivedAt > $1.receivedAt }.prefix(6))
            XCTAssertEqual(store.recentReports(6), old, message, line: line)
        }
        // Arrival order differs from receivedAt order.
        try store.update { $0.reports += (0..<2003).map { report($0, seconds: Double(($0 * 7919) % 2003) + 10) }.shuffled() }
        assertMatchesFullSort(store, "after a shuffled burst with eviction")
        try store.markRead(store.recentReports(1)[0].id, true)
        assertMatchesFullSort(store, "after a state change")
        try store.update { $0.reports.append(report(9001, seconds: 0, zero: true)) }
        assertMatchesFullSort(store, "an expired newest report never shows")
        try store.update { $0.reports.append(report(9002, seconds: 12.5)) }
        assertMatchesFullSort(store, "a report landing inside the top six")
        assertMatchesFullSort(try open(root), "after a restart")
    }

    /// A cold row whose body is missing does not end the history: the page skips
    /// that row and keeps reading, so the older rows after it are still listed
    /// and `next` still points further back.
    func testColdRowMissingBodyDoesNotHideOlderHistory() async throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let received = Date()
        let agent = profile("ordinary")
        let store = try open(root)
        store.isPinned = { _ in false }
        try store.save(agent)
        let reports = (0..<2005).map { n in
            Report(nativeID: "\(n)", agent: agent.id, text: "回报 \(n)", occurredAt: received.addingTimeInterval(-Double(n)), receivedAt: received.addingTimeInterval(-Double(n)))
        }
        try store.update { $0.reports += reports }
        let damaged = reports[2000]
        XCTAssertFalse(store.snapshot.reports.contains { $0.id == damaged.id }, "the damaged report is a cold row")
        sql(root, "DELETE FROM report_bodies WHERE seq = (SELECT seq FROM reports WHERE id = '\(damaged.id.replacingOccurrences(of: "'", with: "''"))');")

        let page = await store.historyPage(after: InboxHistoryCursor(reports[1999]), limit: 2)
        XCTAssertEqual(page.reports.map(\.id), [reports[2001].id, reports[2002].id], "rows after the damaged one are still listed")
        XCTAssertNotNil(page.next, "older history remains reachable")
    }

    /// If the first stored read fails, the page still lists the hot reports memory
    /// holds, marked as failed and without `next`, instead of an empty page.
    func testFailedFirstColdReadStillListsHotReports() async throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let received = Date()
        let agent = profile("ordinary")
        let store = try open(root)
        store.isPinned = { _ in false }
        try store.save(agent)
        let reports = (0..<2005).map { n in
            Report(nativeID: "\(n)", agent: agent.id, text: "回报 \(n)", occurredAt: received.addingTimeInterval(-Double(n)), receivedAt: received.addingTimeInterval(-Double(n)))
        }
        try store.update { $0.reports += reports }
        sql(root, "DROP TABLE report_bodies;")

        let page = await store.historyPage(after: nil, limit: 3)
        XCTAssertEqual(page.reports.map(\.id), Array(historyOrder(reports).prefix(3)), "the newest hot reports, not an empty page")
        XCTAssertNotNil(page.failure)
        XCTAssertNil(page.next)
    }

    /// Marking an ID that is stored nowhere fails on SQLite as it does on JSON.
    func testMarkReadOfUnknownIDThrowsMissingReportOnSQLite() throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let store = try open(root)
        try store.save(profile("ordinary"))
        XCTAssertThrowsError(try store.markRead("no-such-report", true)) { error in
            XCTAssertEqual(error as? InboxFailure, .missingReport)
        }
    }

    /// Within one coalescing window, a report evicted from the hot zone, replayed
    /// back into memory and then expired is deleted; the earlier eviction must not
    /// write it as a cold row.
    func testReplayedEvictionThatExpiresInTheSameWindowIsNotStoredCold() async throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let received = Date()
        let agent = profile("ordinary")
        let store = try open(root)
        store.isPinned = { _ in false }
        try store.update { $0.automatic = false }
        try store.save(agent)
        store.persistDelay = 3600
        let oldAt = received.addingTimeInterval(-29.5 * day)
        let old = Report(nativeID: "old", agent: agent.id, text: "旧回报", occurredAt: oldAt, receivedAt: oldAt)
        let recent = (0..<2000).map { n in
            Report(nativeID: "\(n)", agent: agent.id, text: "回报 \(n)", occurredAt: received.addingTimeInterval(-Double(n)), receivedAt: received.addingTimeInterval(-Double(n)))
        }
        try store.update { $0.reports += recent + [old] }
        XCTAssertFalse(store.snapshot.reports.contains { $0.id == old.id }, "evicted beyond the hot zone")
        try store.enqueue(old)
        XCTAssertTrue(store.snapshot.reports.contains { $0.id == old.id }, "replay brings it back into memory")
        try store.update(trimmingAt: received.addingTimeInterval(day), pinned: []) { _ in }
        XCTAssertFalse(store.snapshot.reports.contains { $0.id == old.id }, "past 30 days it expires")
        store.flush()
        XCTAssertNil(store.persistFailure)

        let reopened = try open(root)
        let ids = await allPages(reopened)
        XCTAssertFalse(ids.contains(old.id), "an expired report is deleted, not stored as a cold row")
        XCTAssertEqual(ids, historyOrder(recent))
    }
}
